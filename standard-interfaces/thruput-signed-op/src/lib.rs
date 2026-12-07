#![cfg_attr(not(feature = "dev"), no_std)]
#![allow(clippy::result_large_err)]

//! Signed operations: off-chain authorization for Thruput contracts.
//!
//! A transaction signature authorizes a submission and is checked by the
//! validator. A *signed operation* authorizes an action and is checked by a
//! contract, so the signer need not be the submitter: the pattern behind
//! permits, session keys and delegated wallet actions.
//!
//! This is Thruput's equivalent of ERC-1271 — a contract validates a
//! signature under its own policy and hands back what it authorizes — with
//! the message format built in rather than left to each wallet. The message
//! is typed and domain-separated in the spirit of EIP-712: the signed bytes
//! bind the network, the verifying contract, the payload type's definition,
//! a [`Uniquifier`] and the payload itself, so a signature cannot be moved to
//! another network, another contract, another shape of message, or replayed.
//! See `thruput_domain_separator::SignedOp` for the exact layout.
//!
//! Replay protection is the chain's own model. An operation carries a
//! [`Uniquifier`] — a signer-chosen nonce and an expiry height — and a
//! verifying contract consumes the `(nonce, block_expiry_height)` pair
//! exactly once, the way the transaction replay cache consumes a
//! transaction's uniquifier at its invoked address. Nonces are unordered, so
//! nothing on-chain has to be read before signing and operations need not be
//! submitted in the order they were signed. The consuming side lives in the
//! `thruput-signed-op` component crate.
//!
//! Which key must have signed is the verifying contract's decision, made
//! from its own state: [`Operation`] carries no key, so a submitter cannot
//! name the key a signature is checked against, and a contract cannot check
//! against a wire-supplied key and forget to compare it with its own.
//!
//! This crate is the interface half: the [`Operation`] wire type, the
//! [`SignedOp`] contract trait, and [`SignedOpError`]. It pulls in nothing
//! beyond the SDK, so a caller that only needs to *invoke* a signed-op
//! contract through `SignedOpClient` depends on this crate alone.
//!
//! Each implementation chooses two types, and its contract spec records
//! them: [`SignedOp::Request`], what the owner signs, carried as the body of
//! an [`Operation<Request>`](Operation); and [`SignedOp::Grant`], the payload
//! of the token a valid operation mints. A client reads both from the
//! verifying contract's spec, so it signs a typed body and types the returned
//! token without being told either.
//!
//! [`SignedOp::execute_signed_op`] returns one auth token: a validated
//! operation mints an auth-token tree whose root it hands back, so one
//! signature can authorize a whole scoped call graph, each downstream
//! contract consuming only its own node. One token rather than a `Vec` keeps
//! this crate — and every caller — free of `alloc`.
//!
//! A caller that knows no implementation, such as a relayer, uses
//! `SignedOpClient`: it sees an `Operation<Opaque>`, whose body is bytes it
//! passes on unread, and a `Signed<Opaque>` token.

mod error;
pub use error::*;

use thruput_sdk::signer::{Opaque, Signed};
use thruput_sdk::types::Ed25519Signature;
use thruput_sdk::types::transaction::Uniquifier;
use thruput_sdk::{BlockHeight, Encoded, contract};

/// The wire form of a signed operation.
///
/// The network hash and the verifying contract are covered by the signature
/// but deliberately absent here: the verifier supplies them from what it knows
/// (`thruput_sdk::block::get_network_hash`,
/// `thruput_sdk::get_current_address`). Taking them off the wire would let a
/// submitter name the network and contract the signature was meant for. The
/// signing key is absent for the same reason: the verifying contract checks
/// the signature against the key it holds, so nothing on the wire says who
/// signed.
///
/// `block_expiry_height` and `nonce` are a [`Uniquifier`], declared in its
/// field order so their encoding is byte-for-byte the chain's;
/// [`uniquifier`](Self::uniquifier) reassembles it.
///
/// `T` is the body's type: the verifying contract's
/// [`Request`](SignedOp::Request), or `Opaque` for a caller that only passes
/// the operation on. The wire bytes are the same either way.
#[thruput_sdk::contract_type]
pub struct Operation<T> {
    /// Last block height (inclusive) at which this operation may execute.
    pub block_expiry_height: BlockHeight,
    /// Chosen by the signer: any value, as long as the pair
    /// `(nonce, block_expiry_height)` has not been consumed at the verifying
    /// contract. There is no ordering. The consumed pairs are the contract's,
    /// not the key's — as the chain's replay cache is per address — so where
    /// several keys sign for one contract, draw nonces at random rather than
    /// counting; a lone key may do either.
    pub nonce: u64,
    /// The application payload. A verifier decodes it before checking the
    /// signature, which binds the body's type, so a non-canonical encoding
    /// re-encodes to what was signed or fails.
    pub body: Encoded<T>,
}

impl<T> Operation<T> {
    /// The same operation, with a body whose type the holder does not know:
    /// what `SignedOpClient` takes, for a caller that only passes it on.
    pub fn into_opaque(self) -> Operation<Opaque> {
        Operation {
            block_expiry_height: self.block_expiry_height,
            nonce: self.nonce,
            body: self.body.into_opaque(),
        }
    }

    /// The `(nonce, block_expiry_height)` pair a verifier consumes.
    pub fn uniquifier(&self) -> Uniquifier {
        Uniquifier {
            block_expiry_height: self.block_expiry_height,
            nonce: self.nonce,
        }
    }
}

/// A contract that accepts operations authorized by an off-chain signature.
#[contract(client = SignedOpClient, throws = SignedOpError, version = "0.2.0")]
pub trait SignedOp {
    /// What the owner signs: the body of each [`Operation`].
    type Request;

    /// The payload of the token a valid operation mints. Use `AnyOf<(A, B)>`
    /// for a contract that mints one of several payload types.
    type Grant;

    /// Verify `op` under `signature`, consume its uniquifier, and mint the
    /// auth token it authorizes.
    ///
    /// Which key the signature must verify under is the implementor's to
    /// decide from its own state; `op` names none.
    ///
    /// Always exactly one token on success: the root of whatever tree the
    /// operation authorizes, with anything for downstream contracts as its
    /// child nodes. Throws a [`SignedOpError`] if any check fails; refusal is
    /// never expressed through the token. A refusal is a throw, so it
    /// consumes nothing: a refused operation stays submittable until it
    /// expires.
    fn execute_signed_op(
        &mut self,
        op: Operation<Self::Request>,
        signature: &Ed25519Signature,
    ) -> Signed<Self::Grant>;
}
