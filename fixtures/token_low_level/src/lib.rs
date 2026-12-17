//! Token fixture with raw storage syscalls and free-function entrypoints.

#![cfg_attr(not(feature = "dev"), no_std)]

thruput_sdk::declare_mock_contract!();

use thruput_token_if as interface;

// A client stub that provides the interface via cross-contract calls
pub use interface::TokenClient;

// An implementation of the contract interface
mod implementation;

// Entrypoints
pub use implementation::*;
