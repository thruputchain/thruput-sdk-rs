//! Requires the lowered `exceptions` artifact: `cargo gnaw build exceptions`
//! writes it.

// test working directory is example contract directory
const RV32_PATH: &str = "../../target/thruput/exceptions.rv32a";

mod common;
use common::*;
use thruput_sdk::*;

#[test]
fn rv32_ok() {
    let contract = thruput_sdk::load_rv32_contract(RV32_PATH);
    let env = TestEnvironment::default();
    let _ = env.setup_create_contract(&contract);

    env.transact(|tx| {
        tx.call(&ContractAddress::named("test")).run(|| {
            // Do nothing
        })
    })
    .assert_success();
}

#[test]
fn rv32_deploy() {
    let contract = thruput_sdk::load_rv32_contract(RV32_PATH);
    let env = thruput_sdk::TestEnvironment::no_cost();
    let code = ContractHash::<exceptions::Client>::new(
        env.setup_create_contract(&contract),
    );

    env.transact(|tx| {
        tx.call(&ContractAddress::named("test")).run(move || {
            let _addr = code.deploy(&TEST_NONCE);
        })
    })
    .assert_success();
}

#[test]
fn rv32_exceptions() {
    let contract = thruput_sdk::load_rv32_contract(RV32_PATH);
    let env = thruput_sdk::TestEnvironment::no_cost();
    let code = ContractHash::new(env.setup_create_contract(&contract));

    env.transact(|tx| {
        tx.call(&ContractAddress::named("test"))
            .run(move || exceptions_test(&code))
    })
    .assert_success();
}

#[test]
fn rv32_panic() {
    let contract = thruput_sdk::load_rv32_contract(RV32_PATH);
    let env = thruput_sdk::TestEnvironment::no_cost();
    let code = ContractHash::new(env.setup_create_contract(&contract));

    env.transact(|tx| {
        tx.call(&ContractAddress::named("test"))
            .run(move || panic_test(&code))
    })
    .assert_success();
}

/// `test_rv32` runs its body as the root of a signed transaction, which no
/// other test here does, so CI catches a transaction the host would refuse.
#[derive(Clone)]
struct ExceptionsTest;

impl ContractTest for ExceptionsTest {
    type Client = exceptions::Client;

    fn run(
        &self,
        code: &ContractHash<exceptions::Client>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        exceptions_test(code);
        Ok(())
    }
}

#[test]
fn rv32_test_rv32() {
    thruput_sdk::test_rv32(RV32_PATH, ExceptionsTest);
}
