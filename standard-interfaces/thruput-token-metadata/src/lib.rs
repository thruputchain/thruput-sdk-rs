//! The Token metadata extension: [`TokenMetadata`] reports a token's
//! name, symbol and decimals.

#![no_std]

#[cfg(feature = "alloc")]
extern crate alloc;

pub type Name = heapless::String<100>;
/// Includes the 12-character codes of classic Stellar assets.
pub type Symbol = heapless::String<12>;

#[thruput_sdk::contract(
    interface = "ThruputTokenMetadata",
    client = TokenMetadataClient,
)]
pub trait TokenMetadata {
    /// The token's name
    fn name(&self) -> Name;

    /// The token's symbol
    fn symbol(&self) -> Symbol;

    /// The token's number of decimal places.
    ///
    /// This is for presentation only; it does not affect how token amounts
    /// are represented in the Token contract.
    fn decimals(&self) -> u32;
}

pub use ThruputTokenMetadataEntrypoints as TokenMetadataEntrypoints;
