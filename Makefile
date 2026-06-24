# div-perf — reproducible ziskemu benchmark of u256/u256 unsigned division.
#
# Prerequisites (see README.md): ZisK toolchain (cargo-zisk + ziskemu, install
# via `ziskup`), the Lean toolchain (elan/lake) and a riscv64 elf binutils
# (`brew install riscv64-elf-binutils`) for the evm-asm submodule, and the
# submodules checked out (`git submodule update --init --recursive`).

ZISK_TARGET := riscv64ima-zisk-zkvm-elf
BUILD       := build
EVMASM      := submodules/evm-asm
GENOUT      := $(EVMASM)/gen-out

# release ELF emitted by cargo-zisk for a guest named <crate>
guest_elf = guests/$(1)/target/elf/$(ZISK_TARGET)/release/$(1)-guest

.PHONY: all build build-guests build-evmasm bench verify report clean

all: build bench

build: build-guests build-evmasm

# --- Rust guests: each built twice (division + identity baseline) -----------
build-guests:
	@mkdir -p $(BUILD)
	cd guests/reth-div   && cargo-zisk build --release
	cp $(call guest_elf,reth-div)   $(BUILD)/reth-div.elf
	cd guests/reth-div   && cargo-zisk build --release --features baseline
	cp $(call guest_elf,reth-div)   $(BUILD)/reth-base.elf
	cd guests/ethrex-div && cargo-zisk build --release
	cp $(call guest_elf,ethrex-div) $(BUILD)/ethrex-div.elf
	cd guests/ethrex-div && cargo-zisk build --release --features baseline
	cp $(call guest_elf,ethrex-div) $(BUILD)/ethrex-base.elf

# --- evm-asm: build the verified codegen, emit the two ELFs we measure ------
build-evmasm:
	cd $(EVMASM) && lake build codegen
	cd $(EVMASM) && lake exe codegen --program evm_div_v6_from_input --halt linux93 -o gen-out/evm_div_v6_from_input
	cd $(EVMASM) && lake exe codegen --program evm_add_from_input   --halt linux93 -o gen-out/evm_add_from_input

# --- run the benchmark (also gates correctness and writes results/) ---------
bench:
	cargo run --release --manifest-path harness/Cargo.toml

# verify and report are the same orchestrator (it always checks + writes).
verify: bench
report: bench

clean:
	rm -rf $(BUILD) results
	rm -rf guests/*/target
	rm -rf $(GENOUT)
