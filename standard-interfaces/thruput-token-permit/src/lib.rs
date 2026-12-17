#![cfg_attr(not(feature = "dev"), no_std)]
#![allow(clippy::result_large_err)]

//! The owner's wallet authorizes a single-use grant for one token contract.
//! [`TokenPermit`] consumes it in the same transaction to transfer tokens
//! or change a standing allowance.

mod error;
pub use error::*;

use thruput_sdk::signer::Signed;
use thruput_sdk::{ContractAddress, contract};
use thruput_token_if::{Amount, TokenError};

/// The wallet uses the signed `token` field to name the only contract
/// that can consume the [`PermitGrant`]. Sign the wallet's exact request
/// type: its `TYPE_DEF` covers field names and order.
#[thruput_sdk::contract_type]
pub struct PermitRequest {
    /// The token contract the approval is for.
    pub token: ContractAddress,
    /// Who may spend.
    pub spender: ContractAddress,
    /// The most they may spend.
    pub amount: Amount,
}

/// The auth token a wallet mints from a validated [`PermitRequest`], consumed
/// by [`TokenPermit::transfer_from_signed`] or
/// [`TokenPermit::increase_allowance_signed`].
///
/// [`Signed::consume`] returns the minter as the owner. Only the token
/// contract named as the consumer can use the grant.
#[thruput_sdk::contract_type]
pub struct PermitGrant {
    pub spender: ContractAddress,
    /// The most the grant authorizes; see each consuming method for how it is
    /// spent.
    pub amount: Amount,
}

/// A signed request to revoke a spender's allowance on `token`. The wallet
/// mints a [`DeleteAllowanceGrant`]. A separate request type prevents a
/// signature for an increase from authorizing a deletion or vice versa.
#[thruput_sdk::contract_type]
pub struct DeleteAllowanceRequest {
    /// The token contract whose allowance is deleted.
    pub token: ContractAddress,
    /// Whose allowance is deleted.
    pub spender: ContractAddress,
}

/// The auth token a wallet mints from a validated [`DeleteAllowanceRequest`],
/// consumed by [`TokenPermit::delete_allowance_signed`]. Like [`PermitGrant`],
/// it carries neither the owner nor the token.
#[thruput_sdk::contract_type]
pub struct DeleteAllowanceGrant {
    pub spender: ContractAddress,
}

/// Each method consumes a grant in the transaction that minted it and
/// treats the minter as the owner. The wallet decides how to authorize it.
///
/// # Error contract
///
/// These operations use the following errors. Optional issuer policies may
/// reject an operation with additional errors, exposed through the client's
/// unknown-error path.
///
/// - [`TokenPermitError::NotSpender`]: `transfer_from_signed` called by
///   anyone other than the grant's `spender`.
/// - [`TokenPermitError::ExceedsGrant`]: `transfer_from_signed` asked to move
///   more than the grant's `amount`.
/// - [`TokenError::TooLarge`]: the owner's balance cannot cover the transfer,
///   or an allowance would leave the representable range.
///
/// A grant minted for another token never reaches the implementation: the
/// runtime refuses to consume a token at any contract but its named consumer.
#[contract(
    interface = "ThruputTokenPermit",
    client = TokenPermitClient,
    throws(TokenPermitError, TokenError)
)]
pub trait TokenPermit {
    /// Consume `grant` and transfer `amount` from its minter to `receiver`,
    /// writing no allowance.
    ///
    /// The caller must be the grant's `spender`, and `amount` may not exceed
    /// the grant's: the same authority `transfer_from` gives a spender under
    /// an allowance of `grant.amount`, including the choice of `receiver`.
    /// The grant is spent whatever `amount` is; an unused remainder is not
    /// carried anywhere.
    fn transfer_from_signed(
        &mut self,
        grant: Signed<PermitGrant>,
        receiver: &ContractAddress,
        amount: Amount,
    );

    /// Consume `grant` and increase its minter's allowance for the grant's
    /// `spender` by `grant.amount`, to be spent later through `transfer_from`.
    ///
    /// Adds to the allowance rather than setting it, exactly as a positive
    /// [`Token::adjust_allowance`](thruput_token_if::Token::adjust_allowance)
    /// by the owner would, and emits the same allowance-change event. Unlike
    /// ERC-2612's `permit`, which overwrites, two grants for the same spender
    /// sum.
    fn increase_allowance_signed(&mut self, grant: Signed<PermitGrant>);

    /// Consume `grant` and delete its minter's allowance for the grant's
    /// `spender`, emitting the delete event for the stored amount removed.
    ///
    /// The entry is deleted rather than zeroed, freeing its storage, and
    /// deleted under an exclusive lock: another transaction in the same block
    /// that writes the same allowance conflicts at commit, so no concurrent
    /// grant or spend can land beside the delete. A write later in the same
    /// transaction still applies after it.
    fn delete_allowance_signed(&mut self, grant: Signed<DeleteAllowanceGrant>);
}

pub use ThruputTokenPermitEntrypoints as TokenPermitEntrypoints;
