//! A Token conformance suite. Run [`token_funded_test`] after funding the
//! caller. SDK fixtures can use [`token_test_setup`] and [`token_test`] to
//! test deployment and minting too. Both paths use the same [`Model`]. Its
//! expected event log is then compared with what the contract emitted, using
//! [`check_events`].
//!
//! The suite runs inside a contract frame. `thruput-token-native-test` runs it
//! in the native test environment.

#![no_std]

extern crate alloc;

mod contract_test;
mod model;

pub use contract_test::*;
pub use model::*;
