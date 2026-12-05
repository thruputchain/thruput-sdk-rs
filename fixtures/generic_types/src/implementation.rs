//! Generic `#[contract_type]` types in a contract's signatures.
//!
//! The spec has one definition of each generic type, with its parameters,
//! and each use passes its arguments. `Envelope<Opaque>` is the form a
//! forwarder uses: its body is bytes whose type it does not know.

extern crate alloc;

use alloc::vec::Vec;
use thruput_sdk::*;

#[contract_type]
pub struct Request {
    pub amount: u64,
}

/// A body that a forwarder can pass on without knowing its type.
#[contract_type]
pub struct Envelope<T> {
    pub nonce: u64,
    pub body: Encoded<T>,
}

#[contract_type]
pub enum Page<T> {
    Empty = 0,
    Items(Vec<T>) = 1,
}

#[derive(Default)]
pub struct GenericTypesContract;

#[contract(version = "0.1.0")]
impl GenericTypesContract {
    /// The request's amount, or zero if the body is not a `Request`.
    pub fn open(envelope: Envelope<Request>) -> u64 {
        envelope.body.decode().map_or(0, |request| request.amount)
    }

    /// Forwards without decoding: only the nonce is read.
    pub fn forward(envelope: Envelope<Opaque>) -> u64 {
        envelope.nonce
    }

    pub fn count(page: Page<Request>) -> u32 {
        match page {
            Page::Empty => 0,
            Page::Items(items) => items.len() as u32,
        }
    }

    /// A generic type as another's argument.
    pub fn count_envelopes(page: Page<Envelope<Request>>) -> u32 {
        match page {
            Page::Empty => 0,
            Page::Items(items) => items.len() as u32,
        }
    }
}
