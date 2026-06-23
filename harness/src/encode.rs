//! Operand parsing and per-target `input.bin` encoding.
//!
//! Every ziskemu input file is `[u64 LE payload-length][payload][zero pad]`,
//! where the whole file is padded to a multiple of 8 bytes (a ziskemu
//! requirement). ziskemu prepends 8 bytes of its own metadata in memory, so the
//! guest sees the payload at `INPUT_ADDR + 16` (8 metadata + 8 length); the
//! Rust guests get the same payload back from `ziskos::io::read_slice()`.
//!
//! Payloads differ only by target:
//!   * Rust guests (reth/ethrex): `[iters u32 LE][a u256 LE][b u256 LE]`
//!   * evm-asm `evm_div_v5_from_input`: `[a u256 LE][b u256 LE]` (no loop count)

use num_bigint::BigUint;
use num_traits::Zero;

/// Parse a decimal (default) or `0x`-prefixed hex unsigned integer.
pub fn parse_uint(s: &str) -> BigUint {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        BigUint::parse_bytes(hex.as_bytes(), 16)
            .unwrap_or_else(|| panic!("invalid hex operand: {s}"))
    } else {
        s.parse::<BigUint>()
            .unwrap_or_else(|_| panic!("invalid decimal operand: {s}"))
    }
}

/// 32-byte little-endian encoding of a u256 (panics if it exceeds 256 bits).
pub fn le32(x: &BigUint) -> [u8; 32] {
    let bytes = x.to_bytes_le();
    assert!(bytes.len() <= 32, "operand exceeds 256 bits: {x}");
    let mut out = [0u8; 32];
    out[..bytes.len()].copy_from_slice(&bytes);
    out
}

/// Wrap a payload as `[u64 LE len][payload][pad to multiple of 8]`.
fn framed(payload: &[u8]) -> Vec<u8> {
    let mut p = payload.to_vec();
    while p.len() % 8 != 0 {
        p.push(0);
    }
    let mut file = (p.len() as u64).to_le_bytes().to_vec();
    file.extend_from_slice(&p);
    file
}

/// Input file for the Rust (reth/ethrex) guests.
pub fn rust_input(iters: u32, a: &BigUint, b: &BigUint) -> Vec<u8> {
    let mut payload = iters.to_le_bytes().to_vec();
    payload.extend_from_slice(&le32(a));
    payload.extend_from_slice(&le32(b));
    framed(&payload)
}

/// Input file for the evm-asm `*_from_input` programs.
pub fn evmasm_input(a: &BigUint, b: &BigUint) -> Vec<u8> {
    let mut payload = le32(a).to_vec();
    payload.extend_from_slice(&le32(b));
    framed(&payload)
}

/// EVM DIV semantics: `a / b`, with `x / 0 = 0`.
pub fn expected_quotient(a: &BigUint, b: &BigUint) -> BigUint {
    if b.is_zero() {
        BigUint::zero()
    } else {
        a / b
    }
}
