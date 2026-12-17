//! The pausable extension to Token: [`TokenPausable`] lets a pauser stop
//! every balance-changing operation, with its errors and events.

#![cfg_attr(not(feature = "dev"), no_std)]
#![allow(clippy::result_large_err)]

mod error;
pub use error::*;

mod events;
pub use events::*;

use thruput_sdk::contract;

/// Pause transfers, minting and burning. Reads and allowance adjustments
/// remain available. Each implementation defines who can pause the token.
///
/// A balance change while paused throws [`TokenPausableError::EnforcedPause`].
/// `TokenClient` reports this extension error as `Unknown(raw)` on `try_`
/// calls. Decode it with `raw.try_as::<TokenPausableError>()`. Other calls
/// propagate the error unchanged.
#[contract(
    interface = "ThruputTokenPausable",
    client = TokenPausableClient,
    throws = TokenPausableError,
    emits(PausedEvent, UnpausedEvent)
)]
pub trait TokenPausable {
    /// Pause the token and emit [`PausedEvent`].
    /// Throws [`TokenPausableError::MustBePauser`] unless the caller is a
    /// pauser, and [`TokenPausableError::EnforcedPause`] if the token is
    /// already paused.
    fn pause(&mut self);

    /// Unpause the token and emit [`UnpausedEvent`].
    /// Throws [`TokenPausableError::MustBePauser`] unless the caller is a
    /// pauser, and [`TokenPausableError::ExpectedPause`] if the token is
    /// not paused.
    fn unpause(&mut self);

    /// True while the token is paused.
    fn paused(&self) -> bool;
}

pub use ThruputTokenPausableEntrypoints as TokenPausableEntrypoints;
