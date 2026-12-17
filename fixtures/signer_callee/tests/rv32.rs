//! Requires `cargo gnaw build signer_callee`.

use signer_callee::SignerCalleeClient;
use thruput_sdk::*;

static NONCE: DeployNonce = DeployNonce::new(sha256_static!("SIGNER_CALLEE"));

#[test]
fn tuple_memo_survives_mint_and_consume() {
    let contract =
        load_rv32_contract("../../target/thruput/signer_callee.rv32a");
    let env = TestEnvironment::no_cost();
    let code = ContractHash::<SignerCalleeClient>::new(
        env.setup_create_contract(&contract),
    );

    env.transact(|tx| {
        tx.call(&ContractAddress::named("test")).run(move || {
            let address = code.deploy(&NONCE);
            let client = address.client();
            let token = client.mint_and_return(&address, 100);
            let (name, label) = client.consume_memo(token);
            assert_eq!(name, "transfer");
            assert_eq!(label.as_slice(), "café".as_bytes());
        })
    })
    .assert_success();
}
