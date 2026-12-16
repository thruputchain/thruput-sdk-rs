//! rv32 spec-carrier binary for the Nft standard interfaces.
//!
//! A trait's interface spec is a *candidate*: post-processing keeps it only if
//! something anchors it. `export_interface_spec!` emits that anchor; the
//! interface/method fragments come from the linked `thruput-nft-if` lib
//! (retained via `#[used]` on rv32). Building this crate for rv32 yields the
//! full spec of all three interfaces. `_start`/panic handler/allocator come
//! via thruput-sdk → thruput-rv32-runtime.
//!
//! Gated behind the `entrypoints` feature (see Cargo.toml) — built with
//! `-F entrypoints` like every other contract's spec build — so a plain
//! `cargo build`/`test` skips this rv32-only, entry-point-less binary.
#![no_std]
#![no_main]

extern crate thruput_nft_if;

// Anchor each interface so its candidate spec survives shaking.
thruput_sdk::export_interface_spec!(thruput_nft_if::Nft);
thruput_sdk::export_interface_spec!(thruput_nft_if::NftMetadata);
thruput_sdk::export_interface_spec!(thruput_nft_if::NftReceiver);
