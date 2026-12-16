//! The pausable extension to Token: [`TokenPausable`] lets a pauser stop
//! every balance-changing operation, with its errors and events.

#![cfg_attr(not(feature = "dev"), no_std)]
#![allow(clippy::result_large_err)]

mod error;
pub use error::*;

mod events;
pub use events::*;

use thruput_sdk::contract;

/// The pausable extension to the standard Token interface.
///
/// A paused token rejects every balance-changing Token operation
/// (`transfer`, `transfer_from`, `mint`, and any burn an extension adds) with
/// [`TokenPausableError::EnforcedPause`]; allowance adjustments and reads
/// stay available. Who counts as a pauser is implementation-defined (a
/// stored administrator, an access-control role, ...), but unauthorized
/// callers must be rejected with [`TokenPausableError::MustBePauser`].
///
/// # Error contract
///
/// Implementations must throw exactly these [`TokenPausableError`]s:
///
/// - [`TokenPausableError::MustBePauser`] — `pause`/`unpause` called by
///   anyone the implementation does not recognize as a pauser.
/// - [`TokenPausableError::EnforcedPause`] — a balance-changing Token
///   operation (or `pause` itself) while the token is already paused.
/// - [`TokenPausableError::ExpectedPause`] — `unpause` while the token is
///   not paused.
///
/// # Catching pause rejections through `TokenClient`
///
/// [`TokenPausableError::EnforcedPause`] deliberately stays out of the
/// core Token `throws` contract, mirroring OpenZeppelin (`IERC20` does
/// not declare `EnforcedPause` either): plain Token callers, and tokens
/// without this extension, are not coupled to it. Thruput exceptions
/// carry a selector that identifies their type independent of any
/// interface's `throws` list, so a typed Token caller catches a pause
/// rejection as the client's `Unknown(raw)` variant and decodes it with
/// `raw.try_as::<TokenPausableError>()` — a one-line typed decode, the
/// same mechanism a Solidity `try`/`catch` uses to match a custom error
/// selector from outside the called interface's ABI. Non-`try_` calls
/// re-throw it to the caller unchanged, so composed contracts propagate
/// pause rejections with no handling at all.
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
