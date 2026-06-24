//! div-perf benchmark harness.
//!
//! Measures the per-division RISC-V step / cost of unsigned u256 ÷ u256 division
//! for three implementations (evm-asm v6, reth/ruint, ethrex/uint) under the
//! ZisK emulator, isolating the division from fixed runtime overhead:
//!
//!   * Rust guests (reth/ethrex): two-point differential over a loop count.
//!     `marginal/iter = (STEPS(N2) − STEPS(N1)) / (N2 − N1)` cancels all
//!     startup; subtracting the identical `baseline` build's marginal (loop +
//!     black_box, no division) leaves the pure division cost.
//!   * evm-asm: bare-metal single shot. `pure = STEPS(evm_div_v6_from_input) −
//!     STEPS(evm_add_from_input)`, the latter being an input-copy program with
//!     the same prologue/epilogue, so the subtraction removes the fixed cost.
//!
//! Every measurement is gated on correctness: the guest's committed quotient
//! must equal `num-bigint`'s `a / b` (0 on divide-by-zero).

mod encode;
mod vectors;
mod ziskemu;

use anyhow::{Context, Result};
use encode::{evmasm_input, expected_quotient, le32, parse_uint, rust_input};
use num_bigint::BigUint;
use std::path::{Path, PathBuf};
use ziskemu::{run, top_function};

const N1: u32 = 1_000;
const N2: u32 = 11_000;

fn delta() -> i64 {
    (N2 - N1) as i64
}

/// A single (implementation × vector) measurement.
struct Cell {
    /// Headline comparable number: steps attributable to one division.
    pure_steps: i64,
    pure_cost: i64,
    /// Rust: marginal steps per loop iteration. evm-asm: total program steps.
    raw_steps: i64,
    /// Rust: baseline marginal per iteration. evm-asm: add-program total.
    overhead_steps: i64,
    /// Did the committed quotient match the reference?
    ok: bool,
    /// Top per-function ROI entry (steps/call, name) from the `-S -D` run.
    roi: Option<(u64, String)>,
}

fn outputs_match(output: &[u8], expected: &BigUint) -> bool {
    let exp = le32(expected);
    output.get(..32) == Some(&exp[..])
}

/// Two-point differential measurement for a Rust guest.
fn rust_cell(
    div_elf: &Path,
    base_elf: &Path,
    a: &BigUint,
    b: &BigUint,
    expected: &BigUint,
    tag: &str,
) -> Result<Cell> {
    let i1 = rust_input(N1, a, b);
    let i2 = rust_input(N2, a, b);

    let r1 = run(div_elf, &i1, true, &format!("{tag}_d1"))?;
    let r2 = run(div_elf, &i2, false, &format!("{tag}_d2"))?;
    let b1 = run(base_elf, &i1, false, &format!("{tag}_b1"))?;
    let b2 = run(base_elf, &i2, false, &format!("{tag}_b2"))?;

    let marg_s = (r2.steps as i64 - r1.steps as i64) / delta();
    let marg_c = (r2.cost as i64 - r1.cost as i64) / delta();
    let base_s = (b2.steps as i64 - b1.steps as i64) / delta();
    let base_c = (b2.cost as i64 - b1.cost as i64) / delta();

    Ok(Cell {
        pure_steps: marg_s - base_s,
        pure_cost: marg_c - base_c,
        raw_steps: marg_s,
        overhead_steps: base_s,
        ok: outputs_match(&r1.output, expected),
        roi: top_function(&r1.stdout),
    })
}

/// Single-shot measurement for evm-asm, minus the input-copy baseline.
fn evmasm_cell(
    div_elf: &Path,
    add_elf: &Path,
    a: &BigUint,
    b: &BigUint,
    expected: &BigUint,
    tag: &str,
) -> Result<Cell> {
    let input = evmasm_input(a, b);
    let rd = run(div_elf, &input, true, &format!("{tag}_ed"))?;
    let ra = run(add_elf, &input, false, &format!("{tag}_ea"))?;

    Ok(Cell {
        pure_steps: rd.steps as i64 - ra.steps as i64,
        pure_cost: rd.cost as i64 - ra.cost as i64,
        raw_steps: rd.steps as i64,
        overhead_steps: ra.steps as i64,
        ok: outputs_match(&rd.output, expected),
        roi: top_function(&rd.stdout),
    })
}

struct Impl {
    label: &'static str,
    short: &'static str,
}

const IMPLS: [Impl; 3] = [
    Impl {
        label: "evm-asm v6 (verified RV64)",
        short: "evm-asm",
    },
    Impl {
        label: "reth (ruint)",
        short: "reth",
    },
    Impl {
        label: "ethrex (uint)",
        short: "ethrex",
    },
];

fn env_path(key: &str, default: &str) -> PathBuf {
    PathBuf::from(std::env::var(key).unwrap_or_else(|_| default.to_string()))
}

fn main() -> Result<()> {
    let build = env_path("DIVPERF_BUILD", "build");
    let genout = env_path("DIVPERF_EVMASM", "submodules/evm-asm/gen-out");
    let vectors_path = env_path("DIVPERF_VECTORS", "vectors/vectors.toml");
    let out_dir = env_path("DIVPERF_OUT", "results");

    let reth_div = build.join("reth-div.elf");
    let reth_base = build.join("reth-base.elf");
    let ethrex_div = build.join("ethrex-div.elf");
    let ethrex_base = build.join("ethrex-base.elf");
    let evm_div = genout.join("evm_div_v6_from_input.elf");
    let evm_add = genout.join("evm_add_from_input.elf");

    for p in [&reth_div, &reth_base, &ethrex_div, &ethrex_base, &evm_div, &evm_add] {
        if !p.exists() {
            anyhow::bail!("missing ELF {} — run `make build` first", p.display());
        }
    }

    let vectors = vectors::load(&vectors_path)?;
    println!(
        "Benchmarking {} vectors × {} implementations (N1={N1}, N2={N2})\n",
        vectors.len(),
        IMPLS.len()
    );

    // rows[vector_idx][impl_idx]
    let mut rows: Vec<(vectors::Vector, BigUint, [Cell; 3])> = Vec::new();
    let mut all_ok = true;

    for v in &vectors {
        let a = parse_uint(&v.a);
        let b = parse_uint(&v.b);
        let q = expected_quotient(&a, &b);

        let evm = evmasm_cell(&evm_div, &evm_add, &a, &b, &q, &v.name)
            .with_context(|| format!("evm-asm on vector {}", v.name))?;
        let reth = rust_cell(&reth_div, &reth_base, &a, &b, &q, &format!("{}_reth", v.name))
            .with_context(|| format!("reth on vector {}", v.name))?;
        let ethrex = rust_cell(&ethrex_div, &ethrex_base, &a, &b, &q, &format!("{}_ethrex", v.name))
            .with_context(|| format!("ethrex on vector {}", v.name))?;

        let cells = [evm, reth, ethrex];
        for c in &cells {
            all_ok &= c.ok;
        }
        let mark = |c: &Cell| if c.ok { "ok" } else { "FAIL" };
        println!(
            "  {:<22} evm-asm={:>5} [{}]  reth={:>5} [{}]  ethrex={:>5} [{}]",
            v.name,
            cells[0].pure_steps,
            mark(&cells[0]),
            cells[1].pure_steps,
            mark(&cells[1]),
            cells[2].pure_steps,
            mark(&cells[2]),
        );
        rows.push((v.clone(), q, cells));
    }

    std::fs::create_dir_all(&out_dir)?;
    write_csv(&out_dir.join("results.csv"), &rows)?;
    write_report(&out_dir.join("REPORT.md"), &rows)?;
    println!(
        "\nWrote {} and {}",
        out_dir.join("results.csv").display(),
        out_dir.join("REPORT.md").display()
    );

    if !all_ok {
        anyhow::bail!("one or more vectors produced an incorrect quotient — results invalid");
    }
    Ok(())
}

fn write_csv(path: &Path, rows: &[(vectors::Vector, BigUint, [Cell; 3])]) -> Result<()> {
    let mut s = String::from(
        "vector,impl,pure_steps,pure_cost,raw_per_div_steps,overhead_steps,correct,roi_steps_per_call,roi_fn\n",
    );
    for (v, _q, cells) in rows {
        for (i, c) in cells.iter().enumerate() {
            let (roi_spc, roi_fn) = match &c.roi {
                Some((spc, name)) => (spc.to_string(), name.replace(',', " ")),
                None => (String::new(), String::new()),
            };
            s.push_str(&format!(
                "{},{},{},{},{},{},{},{},{}\n",
                v.name,
                IMPLS[i].short,
                c.pure_steps,
                c.pure_cost,
                c.raw_steps,
                c.overhead_steps,
                c.ok,
                roi_spc,
                roi_fn,
            ));
        }
    }
    std::fs::write(path, s).context("writing results.csv")?;
    Ok(())
}

fn write_report(path: &Path, rows: &[(vectors::Vector, BigUint, [Cell; 3])]) -> Result<()> {
    let mut s = String::new();
    s.push_str("# div-perf results: u256 / u256 unsigned division\n\n");
    s.push_str(
        "Pure per-division **steps** under `ziskemu` (lower is better). \"Steps\" are RISC-V \
         instruction steps, a deterministic proxy for ZisK proving cost. See the repository \
         README for the full methodology and how these numbers are isolated from runtime \
         overhead.\n\n",
    );
    s.push_str(&format!(
        "Measurement: Rust guests use a two-point differential (N1={N1}, N2={N2} loop \
         iterations) minus an identity-loop baseline; evm-asm uses the single-shot \
         `evm_div_v6_from_input` ELF minus the `evm_add_from_input` input-copy baseline.\n\n",
    ));

    // Headline steps table.
    s.push_str("## Pure division steps\n\n");
    s.push_str("| Vector | Note | evm-asm v6 | reth (ruint) | ethrex (uint) |\n");
    s.push_str("|---|---|--:|--:|--:|\n");
    for (v, _q, cells) in rows {
        let fmt = |c: &Cell| {
            if c.ok {
                c.pure_steps.to_string()
            } else {
                format!("{} ⚠FAIL", c.pure_steps)
            }
        };
        s.push_str(&format!(
            "| `{}` | {} | {} | {} | {} |\n",
            v.name,
            v.note,
            fmt(&cells[0]),
            fmt(&cells[1]),
            fmt(&cells[2]),
        ));
    }

    // Cost table.
    s.push_str("\n## Pure division cost\n\n");
    s.push_str("| Vector | evm-asm v6 | reth (ruint) | ethrex (uint) |\n");
    s.push_str("|---|--:|--:|--:|\n");
    for (v, _q, cells) in rows {
        s.push_str(&format!(
            "| `{}` | {} | {} | {} |\n",
            v.name, cells[0].pure_cost, cells[1].pure_cost, cells[2].pure_cost,
        ));
    }

    // ROI / how the division shows up per implementation (from one vector).
    s.push_str("\n## Division routine (ROI, top function by steps)\n\n");
    s.push_str(
        "From the `ziskemu -X -S -D` per-function table on the first vector — confirms which \
         routine dominates and its steps/call.\n\n",
    );
    s.push_str("| Implementation | Top function | steps/call |\n|---|---|--:|\n");
    if let Some((_, _q, cells)) = rows.first() {
        for (i, c) in cells.iter().enumerate() {
            if let Some((spc, name)) = &c.roi {
                s.push_str(&format!("| {} | `{}` | {} |\n", IMPLS[i].label, name, spc));
            }
        }
    }

    // Overhead constants for transparency.
    s.push_str("\n## Fixed-overhead constants subtracted (first vector)\n\n");
    s.push_str("| Implementation | raw (per-div / total) | overhead subtracted |\n|---|--:|--:|\n");
    if let Some((_, _q, cells)) = rows.first() {
        for (i, c) in cells.iter().enumerate() {
            s.push_str(&format!(
                "| {} | {} | {} |\n",
                IMPLS[i].label, c.raw_steps, c.overhead_steps
            ));
        }
    }

    std::fs::write(path, s).context("writing REPORT.md")?;
    Ok(())
}
