//! Thin wrapper around the `ziskemu` emulator: run an ELF on an input and parse
//! the `-X` statistics block.

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct RunResult {
    /// Total RISC-V steps executed (the `STEPS` line).
    pub steps: u64,
    /// Total cost (the `TOTAL` line of the COST DISTRIBUTION block).
    pub cost: u64,
    /// Raw bytes of the `-o` output file (committed public output).
    pub output: Vec<u8>,
    /// Full captured stdout (used to extract the per-function ROI table).
    pub stdout: String,
}

/// Resolve the ziskemu binary: `$ZISKEMU`, then `~/.zisk/bin/ziskemu`, then PATH.
fn ziskemu_bin() -> String {
    if let Ok(v) = std::env::var("ZISKEMU") {
        return v;
    }
    if let Ok(home) = std::env::var("HOME") {
        let cand = format!("{home}/.zisk/bin/ziskemu");
        if Path::new(&cand).exists() {
            return cand;
        }
    }
    "ziskemu".to_string()
}

/// Run `ziskemu -X [-S -D] -e <elf> -i <input> -o <out>` and parse the result.
/// `symbols` adds `-S -D` so the ROI / per-function table is produced.
pub fn run(elf: &Path, input: &[u8], symbols: bool, tag: &str) -> Result<RunResult> {
    let tmp = std::env::temp_dir();
    let in_path: PathBuf = tmp.join(format!("divperf_{tag}_in.bin"));
    let out_path: PathBuf = tmp.join(format!("divperf_{tag}_out.bin"));
    std::fs::write(&in_path, input).context("writing ziskemu input")?;
    let _ = std::fs::remove_file(&out_path);

    let mut cmd = Command::new(ziskemu_bin());
    cmd.arg("-X");
    if symbols {
        cmd.args(["-S", "-D"]);
    }
    cmd.args([
        "-e",
        elf.to_str().unwrap(),
        "-i",
        in_path.to_str().unwrap(),
        "-o",
        out_path.to_str().unwrap(),
    ]);

    let out = cmd
        .output()
        .with_context(|| format!("spawning ziskemu for {}", elf.display()))?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() {
        bail!(
            "ziskemu failed on {} ({}):\n{}\n{}",
            elf.display(),
            out.status,
            stdout,
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let steps = parse_labeled(&stdout, "STEPS")
        .with_context(|| format!("could not parse STEPS for {}", elf.display()))?;
    let cost = parse_labeled(&stdout, "TOTAL").unwrap_or(0);
    let output = std::fs::read(&out_path).unwrap_or_default();

    Ok(RunResult {
        steps,
        cost,
        output,
        stdout,
    })
}

/// Parse the first whitespace-delimited token of `s` as a number, stripping
/// thousands separators. Stops at the first token so a trailing `100.00%` on a
/// `TOTAL  318,542,091 100.00%` line is ignored.
fn first_number(s: &str) -> Option<u64> {
    let tok = s.split_whitespace().next()?;
    let cleaned: String = tok.chars().filter(|c| c.is_ascii_digit()).collect();
    cleaned.parse().ok()
}

/// First line that starts with `label` followed by a number, e.g.
/// `STEPS                            264,823` or `TOTAL  318,542,091 100.00%`.
fn parse_labeled(s: &str, label: &str) -> Option<u64> {
    for line in s.lines() {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix(label) {
            let rest = rest.trim_start();
            if rest.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                return first_number(rest);
            }
        }
    }
    None
}

/// The top entry of the `TOP STEP FUNCTIONS` table, returned as
/// `(steps_per_call, function_name)`. Used purely for the report.
pub fn top_function(stdout: &str) -> Option<(u64, String)> {
    let mut lines = stdout.lines();
    for line in lines.by_ref() {
        if line.contains("TOP STEP FUNCTIONS") {
            break;
        }
    }
    // skip the dashed separator
    lines.next();
    let row = lines.next()?.trim();
    // columns: STEPS  %STEPS  CALLS  STEPS/CALL  FUNCTION
    let parts: Vec<&str> = row.split_whitespace().collect();
    if parts.len() < 5 {
        return None;
    }
    let steps_per_call = first_number(parts[3]).unwrap_or(0);
    let name = parts[4..].join(" ");
    Some((steps_per_call, name))
}
