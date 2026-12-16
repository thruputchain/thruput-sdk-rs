//! The standard Token interface for Thruput contracts: the [`Token`] trait,
//! its errors and events, and the optional [`TokenMint`],
//! [`TokenBalanceCleanup`] and [`TokenAllowanceExpiry`] extensions.
//!
//! Further extensions live in their own crates: `thruput-token-metadata-if`,
//! `thruput-token-pausable-if`, `thruput-token-permit-if` and
//! `thruput-token-controls-if`. `thruput-token-test` checks an
//! implementation against this interface.

#![cfg_attr(not(feature = "dev"), no_std)]
#![allow(clippy::result_large_err)]

mod error;
pub use error::*;

mod events;
pub use events::*;

use thruput_sdk::{BlockHeight, ContractAddress, contract};

/// A token amount: a balance, allowance, supply or transfer. Always in
/// `0..=i128::MAX`, the range of the storage cells that hold it; operations
/// reject a negative amount with [`TokenError::NegativeAmount`].
pub type Amount = i128;
/// A signed change to an [`Amount`], as in `adjust_allowance`.
pub type Difference = i128;

/// The all-zero address.
///
/// Nothing in this interface treats it specially any more: mints and burns
/// are [`MintEvent`] and [`BurnEvent`], not transfers from or to it. It
/// stays exported for consumers that render or model those events, and
/// as a conventional "nothing is here" address.
pub const CONTRACT_ADDR_ZERO: &ContractAddress =
    &ContractAddress::new([0; 32]);

/// The standard Token interface.
///
/// # Error contract
///
/// These operations use the following [`TokenError`]s. Optional policy
/// extensions may reject an operation with additional errors, as with
/// `TokenPausable` and `TokenAuthorization`. Clients expose those through
/// their unknown-error path.
///
/// The basic reference uses one administrator for mint. Issuer extensions may
/// delegate mint authority. Destruction lives in extensions: holder burns in
/// `TokenBurn`, forced destruction in `TokenClawback`.
///
/// - [`TokenError::TooLarge`] — an operation would drive a balance or
///   allowance below zero (overdraft) or above `i128::MAX`.
/// - [`TokenError::NegativeAmount`] — a transfer amount is negative.
#[contract(
    interface = "ThruputToken",
    client = TokenClient,
    throws = TokenError,
    emits(
        TransferEvent,
        AllowanceChangeEvent,
        AllowanceDeleteEvent
    )
)]
pub trait Token {
    /// Transfer from caller to `receiver` address.
    /// Throws [`TokenError::TooLarge`] if the caller's balance is
    /// insufficient.
    #[contract(effect = "stateChanging")]
    fn transfer(&mut self, receiver: &ContractAddress, amount: Amount);

    /// Transfer from `owner` to `receiver` address, using allowance.
    /// Throws [`TokenError::TooLarge`] if the caller's allowance or the
    /// owner's balance is insufficient.
    #[contract(effect = "stateChanging")]
    fn transfer_from(
        &mut self,
        owner: &ContractAddress,
        receiver: &ContractAddress,
        amount: Amount,
    );

    /// Add `difference` to the caller's allowance for `spender` and emit
    /// [`AllowanceChangeEvent`]. Negative differences reduce the allowance.
    /// A result outside `0..=i128::MAX` throws [`TokenError::TooLarge`].
    ///
    /// Adjustments may merge with concurrent spending and adjustments within
    /// the allowance bounds. To set an absolute allowance, call
    /// `delete_allowance` first in the same transaction: its exclusive lock
    /// covers this write too.
    #[contract(effect = "stateChanging")]
    fn adjust_allowance(
        &mut self,
        spender: &ContractAddress,
        difference: Difference,
    );

    /// Revoke the caller's allowance for `spender` and delete its storage entry,
    /// including any expiry from [`TokenAllowanceExpiry`]. Missing entries are
    /// allowed. Deletion conflicts with concurrent writes, including grants and
    /// spending, and the lock holds for later writes in this transaction. Emit
    /// [`AllowanceDeleteEvent`] with the stored amount removed, even if the
    /// allowance had expired (zero for a missing entry).
    /// Implementations SHOULD refund the released storage cost to the caller.
    #[contract(effect = "stateChanging")]
    fn delete_allowance(&mut self, spender: &ContractAddress);

    /// Get `spender`'s allowance of `owner`'s tokens
    #[contract(effect = "readOnly")]
    fn allowance(
        &self,
        owner: &ContractAddress,
        spender: &ContractAddress,
    ) -> Amount;

    /// Get balance for given address
    #[contract(effect = "readOnly")]
    fn get_balance_of(&self, addr: &ContractAddress) -> Amount;

    /// Get balance for caller
    #[contract(effect = "readOnly")]
    fn get_balance(&self) -> Amount;

    /// Get total supply of outstanding tokens
    #[contract(effect = "readOnly")]
    fn total_supply(&self) -> Amount;
}

/// Optional allowance expiry: an allowance that stops being spendable after a
/// given block.
///
/// A token implementing this enforces expiry across [`Token`] and any burn
/// extension: once an allowance's `until` block has passed, `allowance`
/// reads zero and spending a nonzero amount throws [`TokenError::TooLarge`].
/// Zero-amount spends still succeed. The stored amount remains until the
/// next reset or `delete_allowance`, and `adjust_allowance` does not make it
/// spendable again. Allowances never reset carry no expiry.
#[contract(
    interface = "ThruputTokenAllowanceExpiry",
    client = TokenAllowanceExpiryClient,
    throws = TokenError,
    emits(AllowanceResetEvent)
)]
pub trait TokenAllowanceExpiry {
    /// Set the caller's allowance for `spender` to zero, spendable through
    /// block `until` inclusive once `adjust_allowance` refills it, and emit
    /// [`AllowanceResetEvent`] with the stored amount removed. Locks like
    /// `delete_allowance`, so a following `adjust_allowance` sets an absolute,
    /// expiring allowance.
    #[contract(effect = "stateChanging")]
    fn reset_allowance(
        &mut self,
        spender: &ContractAddress,
        until: BlockHeight,
    );
}

/// Optional storage cleanup. Native balances back storage accounting, so the
/// native token does not implement this interface.
#[contract(
    interface = "ThruputTokenBalanceCleanup",
    client = TokenBalanceCleanupClient,
    throws = TokenError
)]
pub trait TokenBalanceCleanup {
    /// Delete the caller's empty balance entry, leaving supply unchanged.
    ///
    /// Throw [`TokenError::BalanceNotZero`] for a nonzero balance. Missing
    /// entries are allowed. Deletion conflicts with concurrent balance writes.
    /// Do not delete holder authorization or emit a token movement event.
    /// Implementations SHOULD refund the released storage cost to the caller.
    #[contract(effect = "stateChanging")]
    fn delete_balance(&mut self);
}

/// Optional supply creation. Each implementation sets its mint authority.
#[contract(
    interface = "ThruputTokenMint",
    client = TokenMintClient,
    throws = TokenError,
    emits(MintEvent),
)]
pub trait TokenMint {
    /// Credit the receiver, increase total supply and emit a mint event.
    /// Reject negative amounts with [`TokenError::NegativeAmount`]. The
    /// owner-only implementation throws [`TokenError::MustBeContractOwner`]
    /// if the caller is not the owner.
    #[contract(effect = "stateChanging")]
    fn mint(&mut self, receiver: &ContractAddress, amount: Amount);
}

pub use ThruputTokenAllowanceExpiryEntrypoints as TokenAllowanceExpiryEntrypoints;
pub use ThruputTokenBalanceCleanupEntrypoints as TokenBalanceCleanupEntrypoints;
pub use ThruputTokenEntrypoints as TokenEntrypoints;
pub use ThruputTokenMintEntrypoints as TokenMintEntrypoints;
