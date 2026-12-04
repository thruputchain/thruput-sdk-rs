//! RV32 binary wrapper for the `generic_types` contract.
//!
//! `thruput build` derives `--bin generic_types` from the package name,
//! so this target is what produces the deployable ELF.
//!
//! The `extern crate` line force-links this package's own rlib, so the
//! entrypoint records land in the binary. The runtime (`_start`,
//! `#[panic_handler]`, `#[global_allocator]`, linker script) arrives
//! transitively: `thruput-sdk` force-links `thruput-rv32-runtime` on rv32
//! targets.

#![no_std]
#![no_main]

extern crate generic_types;
