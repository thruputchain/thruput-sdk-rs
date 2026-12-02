//! A probe for `replace_current_contract`, `get_contract_hash` and
//! `get_current_contract_hash`. Each entrypoint performs one pattern whose
//! effect the tests check within its transaction and across block
//! boundaries.
//!
//! `code_replacement_b` and `code_replacement_c` compile the same
//! implementation with another [`VARIANT`], giving replacement targets with
//! distinct code hashes that report which code is running.
#![cfg_attr(not(feature = "dev"), no_std)]

thruput_sdk::declare_mock_contract!();

/// Reported by `variant()`.
pub const VARIANT: u32 = 1;

mod implementation;
pub use implementation::*;
