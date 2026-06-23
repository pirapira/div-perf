//! ZisK guest: unsigned u256 / u256 division as performed by reth (via `ruint`).
//!
//! Input  (raw bytes returned by `read_input_slice`, no bincode framing):
//!   [0..4]   iters : u32 little-endian   (loop count, set by the harness)
//!   [4..36]  a     : u256 little-endian  (dividend)
//!   [36..68] b     : u256 little-endian  (divisor)
//!
//! Output (committed): the quotient of the final iteration, 32 bytes little-endian.
//!
//! The division is run `iters` times so the harness can take a two-point
//! differential and cancel the fixed ziskos runtime/startup cost. `black_box`
//! on both operands every iteration prevents the optimizer from hoisting the
//! division out of the loop or eliminating it as dead code.

#![no_main]
ziskos::entrypoint!(main);

use ruint::aliases::U256;

fn main() {
    let inp = ziskos::io::read_slice();
    assert!(inp.len() >= 68, "input must be at least 68 bytes");

    let iters = u32::from_le_bytes([inp[0], inp[1], inp[2], inp[3]]);
    let a = U256::from_le_slice(&inp[4..36]);
    let b = U256::from_le_slice(&inp[36..68]);

    let mut sink = U256::ZERO;
    let mut last = U256::ZERO;
    for _ in 0..iters {
        let aa = core::hint::black_box(a);
        let bb = core::hint::black_box(b);

        #[cfg(not(feature = "baseline"))]
        // EVM DIV semantics: division by zero yields zero.
        let q = aa.checked_div(bb).unwrap_or(U256::ZERO);

        #[cfg(feature = "baseline")]
        // Identity: same operand load + black_box + accumulate, no division.
        let q = {
            let _ = bb;
            aa
        };

        sink ^= q;
        last = q;
    }
    // Force the loop (and thus every division) to be evaluated.
    core::hint::black_box(sink);

    ziskos::io::commit_slice(&last.to_le_bytes::<32>());
}
