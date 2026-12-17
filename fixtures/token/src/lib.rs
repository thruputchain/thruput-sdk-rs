//! Token fixture with typed storage and trait implementations.

#![cfg_attr(not(feature = "dev"), no_std)]

thruput_sdk::declare_mock_contract!();

// A trait describing the contract interface
mod interface {
    pub use thruput_token_if::*;

    #[cfg(not(feature = "fixed-supply"))]
    pub use thruput_token_metadata_if::*;
}

// A client stub that provides the interface via cross-contract calls
pub use interface::TokenClient;

#[cfg(not(feature = "fixed-supply"))]
pub use interface::TokenMetadataClient;

// An implementation of the contract interface
mod implementation;

// The actual implementation, exposed for use in tests
pub use implementation::TokenContract;

// Re-export the Token trait so tests can write `dyn token::Token`
pub use interface::Token;

#[cfg(feature = "fixed-supply")]
pub use implementation::{FixedSupplyInit, FixedSupplyInitClient};

#[cfg(not(feature = "fixed-supply"))]
pub use implementation::{MetadataInit, MetadataInitClient};
