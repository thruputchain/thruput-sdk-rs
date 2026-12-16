#![cfg_attr(not(feature = "dev"), no_std)]
#![allow(clippy::result_large_err)]

//! Optional controls for the standard Thruput Token interface.
//! These extensions support Stellar issuer policy without introducing a second
//! transfer or allowance interface. Authorization follows Thruput's caller
//! model, not Soroban's authorization tree.

mod error;
mod events;
pub use error::*;
pub use events::*;
use thruput_sdk::{ContractAddress, contract, contract_type};
use thruput_token_if::{Amount, TokenError};
pub use thruput_token_metadata_if::{Name, Symbol};

/// Policy fixed at initialization. `clawback_enabled` requires
/// `auth_revocable`. SAC trustline history and cross-chain policy
/// synchronization are the bridge's responsibility.
#[contract_type]
pub struct Policy {
    /// Holders start unauthorized when true, authorized when false.
    pub auth_required: bool,
    /// The admin may revoke a holder's authorization.
    pub auth_revocable: bool,
    /// The admin may destroy tokens without the holder's consent.
    pub clawback_enabled: bool,
}

/// Configuration of the issuer reference. Deploy and initialize atomically.
/// The caller becomes admin and may replace the minter, including with itself.
/// Role changes reach other transactions in the next block.
#[contract(
    interface = "ThruputTokenAdmin",
    client = TokenAdminClient,
    throws(TokenControlsError, TokenError),
    emits(SetAdminEvent, SetMinterEvent),
)]
pub trait TokenAdmin {
    fn admin(&self) -> ContractAddress;
    fn set_admin(&mut self, new_admin: &ContractAddress);
    fn minter(&self) -> ContractAddress;
    fn set_minter(&mut self, new_minter: &ContractAddress);
    fn policy(&self) -> Policy;
}

/// Optional holder authorization. Frozen holders cannot send, receive or burn.
/// Setting or revoking allowances remains available to frozen holders.
/// A committed `set_authorized` change is visible to other transactions in
/// the next block.
#[contract(
    interface = "ThruputTokenAuthorization",
    client = TokenAuthorizationClient,
    throws = TokenControlsError,
    emits(SetAuthorizedEvent),
)]
pub trait TokenAuthorization {
    fn authorized(&self, id: &ContractAddress) -> bool;
    /// Admin only. Setting `authorize` to false requires `auth_revocable`.
    fn set_authorized(&mut self, id: &ContractAddress, authorize: bool);
}

/// Optional forced destruction. Both this operation and Token's administrator
/// `burn` must honor the same immutable clawback policy. Frozen balances may
/// be clawed back. Emit one BurnEvent and one contextual ClawbackEvent.
#[contract(
    interface = "ThruputTokenClawback",
    client = TokenClawbackClient,
    throws(TokenControlsError, TokenError),
    emits(BurnEvent, ClawbackEvent),
)]
pub trait TokenClawback {
    fn clawback(&mut self, from: &ContractAddress, amount: Amount);
}

/// Optional holder-authorized destruction. Neither operation creates a bridge
/// withdrawal claim; the bridge must authenticate and record that separately.
#[contract(
    interface = "ThruputTokenBurn",
    client = TokenBurnClient,
    throws(TokenControlsError, TokenError),
    emits(BurnEvent),
)]
pub trait TokenBurn {
    fn burn(&mut self, amount: Amount);
    /// Burn `amount` from `owner` and decrease the caller's allowance by it.
    fn burn_from(&mut self, owner: &ContractAddress, amount: Amount);
}

pub use ThruputTokenAdminEntrypoints as TokenAdminEntrypoints;
pub use ThruputTokenAuthorizationEntrypoints as TokenAuthorizationEntrypoints;
pub use ThruputTokenBurnEntrypoints as TokenBurnEntrypoints;
pub use ThruputTokenClawbackEntrypoints as TokenClawbackEntrypoints;
