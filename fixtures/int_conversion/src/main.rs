//! RV32 binary wrapper for the `int_conversion` contract.
//!
//! `thruput build` derives `--bin int_conversion` from the package name, so
//! this target is what produces the deployable ELF.
//!
//! The `extern crate` line force-links this package's own rlib, so the
//! entrypoint records land in the binary.

#![no_std]
#![no_main]

extern crate int_conversion;
