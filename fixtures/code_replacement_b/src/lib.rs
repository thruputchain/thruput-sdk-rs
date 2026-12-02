//! Variant 2 of `code_replacement`: the same implementation with a distinct
//! code hash.
#![cfg_attr(not(feature = "dev"), no_std)]

thruput_sdk::declare_mock_contract!();

/// Reported by `variant()`.
pub const VARIANT: u32 = 2;

#[path = "../../code_replacement/src/implementation.rs"]
mod implementation;
pub use implementation::*;
