//! Nft non-fungible token: the standard interface, its metadata
//! extension, and InterfaceDiscovery interface detection on one storage struct, plus
//! an administrator-only mint and an owner-side burn.

#![cfg_attr(not(feature = "dev"), no_std)]

thruput_sdk::declare_mock_contract!();

// The traits describing the contract interface
mod interface {
    pub use thruput_interface_discovery_if::*;
    pub use thruput_nft_if::*;
}

// Client stubs that provide the interfaces via cross-contract calls
pub use interface::{InterfaceDiscoveryClient, NftClient, NftMetadataClient};

// An implementation of the contract interfaces
mod implementation;

// The actual implementation, exposed for use in tests
pub use implementation::{NftAdminClient, NftAdminError, NftContract};

// Re-export the traits so tests can name `<NftContract as Nft>`
pub use interface::{Nft, NftMetadata};
