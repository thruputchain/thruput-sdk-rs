//! Token fixture with raw storage syscalls and trait implementations.

#![cfg_attr(not(feature = "dev"), no_std)]

thruput_sdk::declare_mock_contract!();

use thruput_token_if as interface;

// A client stub that provides the interface via cross-contract calls
pub use interface::TokenClient;

// An implementation of the contract interface
mod implementation;

// The actual implementation, exposed for use in tests
pub use implementation::RawToken;

// Re-export the Token trait so tests can write `dyn token_raw_storage::Token`
pub use interface::Token;

pub use implementation::{FixtureInit, FixtureInitClient};
