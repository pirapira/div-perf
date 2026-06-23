# div-perf results: u256 / u256 unsigned division

Pure per-division **steps** under `ziskemu` (lower is better). "Steps" are RISC-V instruction steps, a deterministic proxy for ZisK proving cost. See the repository README for the full methodology and how these numbers are isolated from runtime overhead.

Measurement: Rust guests use a two-point differential (N1=1000, N2=11000 loop iterations) minus an identity-loop baseline; evm-asm uses the single-shot `evm_div_v5_from_input` ELF minus the `evm_add_from_input` input-copy baseline.

## Pure division steps

| Vector | Note | evm-asm v5 | reth (ruint) | ethrex (uint) |
|---|---|--:|--:|--:|
| `full_256_by_256` | both operands full 4-limb width (n=4 path) | 209 | 343 | 563 |
| `by_192` | 256-bit / ~192-bit divisor (3 significant limbs) | 351 | 408 | 970 |
| `by_128` | 256-bit / ~128-bit divisor (2 significant limbs) | 531 | 327 | 1355 |
| `by_64` | 256-bit / ~64-bit divisor (1 significant limb) | 634 | 248 | 946 |
| `div_by_one` | quotient = dividend | 701 | 270 | 559 |
| `div_by_zero` | EVM semantics: x / 0 = 0 | 16 | 13 | 9 |
| `a_lt_b` | dividend < divisor, quotient = 0 | 274 | 96 | 105 |
| `a_eq_b` | dividend == divisor, quotient = 1 | 209 | 360 | 566 |
| `pow2_by_pow2` | 2^200 / 2^50 = 2^150 | 695 | 267 | 510 |
| `n2_carry` | 2^64 / 2 = 2^63 (carry across limbs) | 700 | 225 | 545 |
| `max_div_three` | max / 3, many quotient-digit iterations | 700 | 270 | 559 |
| `knuth_correction_1` | Knuth-D trial-quotient correction (v1 overshoot counterexample) | 304 | 390 | 781 |
| `knuth_correction_2` | Knuth-D trial-quotient correction (v1 overshoot counterexample) | 259 | 378 | 774 |
| `n4_dense` | dense 4-limb / 4-limb, repeated D6 corrections | 275 | 378 | 771 |
| `denorm_path` | high divisor bit clear, exercises normalize/denormalize shift | 268 | 377 | 673 |

## Pure division cost

| Vector | evm-asm v5 | reth (ruint) | ethrex (uint) |
|---|--:|--:|--:|
| `full_256_by_256` | 19949 | 32745 | 51793 |
| `by_192` | 34589 | 39076 | 92310 |
| `by_128` | 51977 | 33826 | 130307 |
| `by_64` | 62052 | 25526 | 96831 |
| `div_by_one` | 68522 | 26850 | 51497 |
| `div_by_zero` | 1625 | 1174 | 700 |
| `a_lt_b` | 22945 | 8554 | 9669 |
| `a_eq_b` | 19790 | 33755 | 52260 |
| `pow2_by_pow2` | 59028 | 26658 | 49446 |
| `n2_carry` | 59255 | 21592 | 48056 |
| `max_div_three` | 68454 | 27065 | 51737 |
| `knuth_correction_1` | 28119 | 37501 | 73104 |
| `knuth_correction_2` | 24044 | 35455 | 71582 |
| `n4_dense` | 27015 | 37068 | 73294 |
| `denorm_path` | 24460 | 36472 | 61271 |

## Division routine (ROI, top function by steps)

From the `ziskemu -X -S -D` per-function table on the first vector — confirms which routine dominates and its steps/call.

| Implementation | Top function | steps/call |
|---|---|--:|
| reth (ruint) | `<ruint::Uint<256, 4>>::div_rem_by_ref` | 325 |
| ethrex (uint) | `__udivti3` | 148 |

## Fixed-overhead constants subtracted (first vector)

| Implementation | raw (per-div / total) | overhead subtracted |
|---|--:|--:|
| evm-asm v5 (verified RV64) | 581 | 372 |
| reth (ruint) | 373 | 30 |
| ethrex (uint) | 593 | 30 |
