//! Standard Token with optional issuer controls, holder burns and signed spending.
#![cfg_attr(not(feature = "dev"), no_std)]
thruput_sdk::declare_mock_contract!();
pub use thruput_token_controls_if::*;
pub use thruput_token_if::*;
pub use thruput_token_metadata_if::*;
pub use thruput_token_permit_if::*;
mod implementation;
pub use implementation::TokenContract;

pub use implementation::{IssuerInit, IssuerInitClient};
