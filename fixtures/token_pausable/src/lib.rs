//! Pausable Token contract with metadata and role-based access control.
//!
//! Combines four standard interfaces on one storage struct: the Token
//! token core, the metadata extension, the pausable extension, and
//! role-based access control gating who may pause, plus InterfaceDiscovery interface
//! detection read off the interface table those impls leave behind.

#![cfg_attr(not(feature = "dev"), no_std)]

thruput_sdk::declare_mock_contract!();

// The traits describing the contract interface
mod interface {
    pub use thruput_access_control_if::*;
    pub use thruput_interface_discovery_if::*;
    pub use thruput_token_if::*;
    pub use thruput_token_metadata_if::*;
    pub use thruput_token_pausable_if::*;
}

// Client stubs that provide the interfaces via cross-contract calls
pub use interface::{
    AccessControlClient, InterfaceDiscoveryClient, TokenClient,
    TokenMetadataClient, TokenPausableClient,
};

// An implementation of the contract interfaces
mod implementation;

// The actual implementation, exposed for use in tests
pub use implementation::{PAUSER_ROLE, PausableTokenContract};

// Re-export the traits so tests can name them
pub use interface::{
    AccessControl, InterfaceDiscovery, Token, TokenMetadata, TokenPausable,
};

pub use implementation::{MetadataInit, MetadataInitClient};
