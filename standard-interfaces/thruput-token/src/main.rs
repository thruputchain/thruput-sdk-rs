//! Build with `-F entrypoints` on RV32 to export the Token interface specs.
#![no_std]
#![no_main]

extern crate thruput_token_if;

// Anchor the Token interface so its candidate spec survives shaking.
thruput_sdk::export_interface_spec!(thruput_token_if::Token);
thruput_sdk::export_interface_spec!(thruput_token_if::TokenAllowanceExpiry);
thruput_sdk::export_interface_spec!(thruput_token_if::TokenBalanceCleanup);
thruput_sdk::export_interface_spec!(thruput_token_if::TokenMint);
thruput_sdk::export_interface_spec!(thruput_token_metadata_if::TokenMetadata);
thruput_sdk::export_interface_spec!(
    thruput_interface_discovery_if::InterfaceDiscovery
);
