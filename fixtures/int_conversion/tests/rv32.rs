//! The rv32 artifact, where `usize` is 32 bits and the release profile
//! decides whether arithmetic overflow faults.
//!
//! Requires the lowered `int_conversion` artifact:
//! `cargo gnaw build int_conversion` writes it.

mod common;
use common::*;
use int_conversion::IntConversionClient;
use thruput_sdk::*;

// Test working directory is the example contract directory.
const RV32_PATH: &str = "../../target/thruput/int_conversion.rv32a";

static NONCE: DeployNonce =
    DeployNonce::new(sha256_static!("INT_CONVERSION_NONCE"));

#[test]
fn rv32_conversions() {
    let contract = load_rv32_contract(RV32_PATH);
    let env = TestEnvironment::no_cost();
    let code = ContractHash::<IntConversionClient>::new(
        env.setup_create_contract(&contract),
    );
    env.transact(|tx| {
        tx.call(&ContractAddress::named("test")).run(move || {
            check(&code.deploy(&NONCE).client(), true);
        })
    })
    .assert_success();
}
