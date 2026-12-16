//! Runs the [`thruput_token_test`] conformance suite in the native test
//! environment. [`test_token_contract`] checks a deployed contract's results
//! and emitted events.

pub use thruput_token_test::*;

use thruput_sdk::{
    ContractAddress, ContractHash, Named, SHA256Hash, TestEnvironmentHandle,
};

pub fn test_token_contract(
    env: TestEnvironmentHandle,
    test_contract_hash: &SHA256Hash,
) {
    let target = ContractHash::new(*test_contract_hash);

    let result = env.transact(|tx| {
        tx.call(&ContractAddress::named("token_test")).run(move || {
            let deployed_addr = token_test_setup(&target);
            let model = token_test(&deployed_addr);
            // The model itself isn't XDR-able; its expected event log is,
            // and it's all the post-commit check needs.
            model.events
        })
    });
    result.assert_success();

    print_events(&result);

    // Check that the event log matches the model
    let expected: Vec<thruput_token_if::StdTokenEvent> =
        result.assert_return_as();
    check_events(&expected, result.events());
}

// Print out a transaction's event log
fn print_events(result: &thruput_sdk::TransactResult) {
    use thruput_sdk::EmittedEvent;
    use thruput_token_if::*;

    for (i, event) in result.events().iter().enumerate() {
        let event: EmittedEvent = event.into();
        match TokenEvent::try_from(event) {
            Ok(event) => eprintln!("\tevent {:?}: {}", i, event),
            Err(_) => eprintln!("\tevent {:?}: <non-Token event>", i),
        }
    }
}
