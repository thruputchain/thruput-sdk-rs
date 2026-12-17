//! Build with `-F entrypoints` on RV32 to export the Nft interface specs.
#![no_std]
#![no_main]

extern crate thruput_nft_if;

// Anchor each interface so its candidate spec survives shaking.
thruput_sdk::export_interface_spec!(thruput_nft_if::Nft);
thruput_sdk::export_interface_spec!(thruput_nft_if::NftMetadata);
thruput_sdk::export_interface_spec!(thruput_nft_if::NftReceiver);
