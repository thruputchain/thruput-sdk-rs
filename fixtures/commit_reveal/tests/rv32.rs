//! The same scenarios with the contract as an rv32 guest, so the guest's
//! hashing and storage are held to what the native tests pin.
//!
//! Requires the lowered `commit_reveal` artifact:
//! `cargo gnaw build commit_reveal` writes it.

mod common;

// The test's working directory is the fixture's own.
const RV32_PATH: &str = "../../target/thruput/commit_reveal.rv32a";

scenario_tests!(common::Harness::rv32(RV32_PATH));
