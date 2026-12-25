//! A contract whose methods convert and negate integers the caller chooses,
//! each with one of the spellings contracts use.
//!
//! The tests run the same calls natively and against the rv32 artifact, and
//! show where the two disagree: an `as` cast to `usize` truncates only on
//! the 32-bit guest, and an overflow is a fault in both only while the
//! release profile keeps overflow checks on.

#![cfg_attr(not(feature = "dev"), no_std)]

thruput_sdk::declare_mock_contract!();

mod implementation;

pub use implementation::*;
