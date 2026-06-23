//! ZisK guest: unsigned u256 / u256 division as performed by ethrex
//! (via `primitive-types` / the Parity `uint` crate).
//!
//! Input/output layout is identical to the reth guest (see reth-div/src/main.rs):
//!   [0..4] iters u32 LE, [4..36] a u256 LE, [36..68] b u256 LE;
//!   commits the final quotient as 32 bytes little-endian.

#![no_main]
ziskos::entrypoint!(main);

use primitive_types::U256;

fn main() {
    let inp = ziskos::io::read_slice();
    assert!(inp.len() >= 68, "input must be at least 68 bytes");

    let iters = u32::from_le_bytes([inp[0], inp[1], inp[2], inp[3]]);
    let a = U256::from_little_endian(&inp[4..36]);
    let b = U256::from_little_endian(&inp[36..68]);

    let mut sink = U256::zero();
    let mut last = U256::zero();
    for _ in 0..iters {
        let aa = core::hint::black_box(a);
        let bb = core::hint::black_box(b);

        #[cfg(not(feature = "baseline"))]
        // EVM DIV semantics: division by zero yields zero.
        let q = aa.checked_div(bb).unwrap_or_else(U256::zero);

        #[cfg(feature = "baseline")]
        let q = {
            let _ = bb;
            aa
        };

        sink ^= q;
        last = q;
    }
    core::hint::black_box(sink);

    let mut out = [0u8; 32];
    last.to_little_endian(&mut out);
    ziskos::io::commit_slice(&out);
}
