#![cfg_attr(not(feature = "dev"), no_std)]
#![allow(clippy::result_large_err)]
//! Nft non-fungible tokens for Thruput: the token interface, its
//! optional metadata, and the receiver hook behind safe transfers.
//!
//! The shapes follow [EIP-721] and OpenZeppelin's `IERC721` so that a
//! contract ported from Solidity keeps its vocabulary: `owner_of`,
//! `transfer_from`, `approve` and `set_approval_for_all` mean what they
//! mean there. A token id is a [`SHA256Hash`] rather than a `uint256`: 32
//! opaque bytes, the same shape as an address or a role, so a collection
//! may number its tokens, hash their content, or mint under any other
//! scheme. Minting and burning are their own events rather than transfers
//! from or to the zero address. Metadata may live at a URI, as `tokenURI`
//! has it, or on chain as [`TokenMetadata`] spells out. The
//! zero address is an ordinary destination; its one role is standing for
//! "no approval" in [`Nft::get_approved`] and [`Nft::approve`], as
//! `address(0)` does in Solidity.
//!
//! # Safe transfers
//!
//! Thruput has no externally owned accounts: every address is a contract
//! or nothing. A token sent to an address with no contract, or to one with
//! no way to move it on, is stuck. [`Nft::safe_transfer_from`] guards
//! against that the way Ethereum does, by calling
//! [`NftReceiver::on_nft_received`] on the destination after the
//! transfer and throwing [`NftError::InvalidReceiver`] when the call
//! cannot be made. Where Solidity's hook returns a magic selector to say
//! "yes", here the callee simply returns; throwing rejects the transfer and
//! the exception propagates to the caller unchanged, so a receiver can
//! state its reason.
//!
//! The runtime rejects reentrancy, so a receiver that calls back into the
//! token inside the hook (to forward the token, say) faults instead. Record
//! what arrived and act on it in a later call.
//!
//! [EIP-721]: https://eips.ethereum.org/EIPS/eip-721

mod error;
pub use error::*;

mod events;
pub use events::*;

use thruput_sdk::{ContractAddress, SHA256Hash, contract};

/// Identifies one token within a contract: 32 opaque bytes, where
/// Ethereum uses a `uint256`. How a collection assigns them is its own
/// business.
pub type TokenId = SHA256Hash;

/// Upper bound on [`TransferData`], in bytes.
pub const TRANSFER_DATA_MAX: usize = 256;

/// Opaque bytes a safe transfer hands to the receiver hook.
///
/// Bounded so that a receiver decodes it with no allocator; Solidity's
/// `bytes data` is bounded only by gas. A caller with more to say makes a
/// separate call to the receiver.
pub type TransferData = heapless::Vec<u8, TRANSFER_DATA_MAX>;

/// A collection's name.
pub type Name = heapless::String<100>;
/// A collection's ticker symbol.
pub type Symbol = heapless::String<10>;
/// A token's metadata URI.
pub type TokenUri = heapless::String<256>;

/// A token's display name, when its metadata is on chain.
pub type MetadataName = heapless::String<100>;
/// A token's description, when its metadata is on chain.
pub type MetadataDescription = heapless::String<1024>;
/// A token's image, when its metadata is on chain: a URI, `data:` URIs
/// included.
pub type MetadataImage = heapless::String<512>;

/// Token metadata stored on chain: the fields of the Nft metadata JSON
/// schema, as values rather than a document at a URI.
#[thruput_sdk::contract_type]
#[cfg_attr(feature = "dev", derive(Debug, PartialEq, Eq))]
pub struct OnchainMetadata {
    pub name: MetadataName,
    pub description: MetadataDescription,
    pub image: MetadataImage,
}

/// Where a token's metadata lives.
///
/// Ethereum keeps metadata off chain behind `tokenURI` because storage is
/// scarce there. Thruput's is not, so a collection may store the fields
/// themselves. [`NftMetadata::token_metadata`] returns either form;
/// [`NftMetadata::token_uri`] keeps the Nft shape for the off-chain
/// one.
#[thruput_sdk::contract_type]
#[cfg_attr(feature = "dev", derive(Debug, PartialEq, Eq))]
// A contract type is XDR-encoded and `no_std`, so the on-chain variant
// cannot be boxed; the enum is built, encoded, and dropped within one call.
#[allow(clippy::large_enum_variant)]
pub enum TokenMetadata {
    /// A document at this URI, as Nft's `tokenURI` has it.
    Uri(TokenUri) = 1,
    /// The fields themselves, in the contract's storage.
    Onchain(OnchainMetadata) = 2,
}

/// The address [`Nft::get_approved`] returns for a token with no
/// approval, and that [`Nft::approve`] takes to clear one. It is an
/// ordinary address everywhere else.
pub const CONTRACT_ADDR_ZERO: &ContractAddress =
    &ContractAddress::new([0; 32]);

/// The standard Nft interface.
///
/// # Error contract
///
/// Implementations must throw exactly these [`NftError`]s:
///
/// - [`NftError::NonexistentToken`] — any query or transfer naming a
///   token id that has no owner.
/// - [`NftError::IncorrectOwner`] — a transfer whose `from` is not the
///   token's owner.
/// - [`NftError::InsufficientApproval`] — a transfer by a caller who is
///   neither the owner, the approved address, nor an approved operator.
/// - [`NftError::InvalidApprover`] — `approve` by a caller who is
///   neither the owner nor an approved operator.
/// - [`NftError::InvalidReceiver`] — a safe transfer to an address
///   without an `on_nft_received` entrypoint.
///
/// A receiver hook that throws propagates its own exception through
/// `safe_transfer_from`, outside this list.
#[contract(
    interface = "ThruputNft",
    client = NftClient,
    throws = NftError,
    emits(
        TransferEvent,
        ApprovalEvent,
        ApprovalForAllEvent,
        MintEvent,
        BurnEvent
    )
)]
pub trait Nft {
    /// Number of tokens `owner` holds.
    fn balance_of(&self, owner: &ContractAddress) -> u64;

    /// Owner of `token_id`. Throws [`NftError::NonexistentToken`].
    fn owner_of(&self, token_id: &TokenId) -> ContractAddress;

    /// Move `token_id` from `from` to `to`, then call
    /// [`NftReceiver::on_nft_received`] on `to` with `data`.
    ///
    /// Same authorization and errors as [`transfer_from`](Self::transfer_from),
    /// plus [`NftError::InvalidReceiver`] when `to` has no contract or
    /// no receiver hook. A hook that throws rejects the transfer with its
    /// own exception.
    fn safe_transfer_from(
        &mut self,
        from: &ContractAddress,
        to: &ContractAddress,
        token_id: &TokenId,
        data: TransferData,
    );

    /// Move `token_id` from `from` to `to`, clearing its approval, and emit
    /// [`TransferEvent`].
    ///
    /// The caller must be the owner, the token's approved address, or an
    /// operator approved by the owner. Throws
    /// [`NftError::NonexistentToken`], [`NftError::IncorrectOwner`]
    /// when `from` does not own the token,
    /// [`NftError::InsufficientApproval`] otherwise.
    fn transfer_from(
        &mut self,
        from: &ContractAddress,
        to: &ContractAddress,
        token_id: &TokenId,
    );

    /// Let `to` transfer `token_id`, replacing any previous approval, and
    /// emit [`ApprovalEvent`]. [`CONTRACT_ADDR_ZERO`] clears it.
    ///
    /// The caller must be the owner or an approved operator. Throws
    /// [`NftError::NonexistentToken`] and [`NftError::InvalidApprover`].
    fn approve(&mut self, to: &ContractAddress, token_id: &TokenId);

    /// Grant or revoke `operator` over every token the caller owns, now and
    /// later, and emit [`ApprovalForAllEvent`].
    fn set_approval_for_all(
        &mut self,
        operator: &ContractAddress,
        approved: bool,
    );

    /// The address approved for `token_id`, or [`CONTRACT_ADDR_ZERO`].
    /// Throws [`NftError::NonexistentToken`].
    fn get_approved(&self, token_id: &TokenId) -> ContractAddress;

    /// True when `operator` is approved for all of `owner`'s tokens.
    fn is_approved_for_all(
        &self,
        owner: &ContractAddress,
        operator: &ContractAddress,
    ) -> bool;
}

/// The optional metadata extension: a name and symbol for the collection
/// and, per token, metadata at a URI or on chain.
///
/// # Error contract
///
/// - [`NftError::NonexistentToken`] — a query naming a token id that has
///   no owner.
/// - [`NftError::NoTokenUri`] — [`token_uri`](Self::token_uri) for a
///   token whose metadata is on chain.
#[contract(
    interface = "ThruputNftMetadata",
    client = NftMetadataClient,
    throws = NftError,
)]
pub trait NftMetadata {
    /// The collection's name.
    fn name(&self) -> Name;

    /// The collection's symbol.
    fn symbol(&self) -> Symbol;

    /// The metadata URI for `token_id`, for a token whose metadata is off
    /// chain. Throws [`NftError::NonexistentToken`], and
    /// [`NftError::NoTokenUri`] when the metadata is on chain;
    /// [`token_metadata`](Self::token_metadata) answers for either.
    fn token_uri(&self, token_id: &TokenId) -> TokenUri;

    /// The metadata for `token_id`, wherever it lives. Throws
    /// [`NftError::NonexistentToken`].
    fn token_metadata(&self, token_id: &TokenId) -> TokenMetadata;
}

/// The hook a contract implements to take custody of tokens through
/// [`Nft::safe_transfer_from`].
///
/// Returning accepts the token; throwing rejects the transfer, and the
/// exception reaches the transfer's caller unchanged. The token has already
/// moved when the hook runs, and the runtime rejects reentrancy, so the
/// hook cannot call back into the token contract; record the arrival and
/// act on it in a later call.
#[contract(interface = "ThruputNftReceiver", client = NftReceiverClient)]
pub trait NftReceiver {
    /// Called by the token contract after `operator` moved `token_id` from
    /// `from` to this contract. `data` is whatever the transfer's caller
    /// attached.
    fn on_nft_received(
        &mut self,
        operator: &ContractAddress,
        from: &ContractAddress,
        token_id: &TokenId,
        data: TransferData,
    );
}

pub use ThruputNftEntrypoints as NftEntrypoints;
pub use ThruputNftMetadataEntrypoints as NftMetadataEntrypoints;
pub use ThruputNftReceiverEntrypoints as NftReceiverEntrypoints;
