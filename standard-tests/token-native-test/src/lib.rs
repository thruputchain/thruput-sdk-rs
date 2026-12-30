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
            (deployed_addr.into_address(), model.events)
        })
    });
    result.assert_success();

    print_events(&result);

    // Check that the event log matches the model
    let (token, expected): (
        ContractAddress,
        Vec<thruput_token_if::StdTokenEvent>,
    ) = result.assert_return_as();
    check_events(&expected, result.events());
    test_delegated_transfer(&env, token);
}

/// Complete the funded suite with a second caller. The first phase sent
/// 25 units to `TEST_RECIPIENT`, which now authorizes a distinct spender.
pub fn test_delegated_transfer(
    env: &TestEnvironmentHandle,
    token: ContractAddress,
) {
    use thruput_token_if::{
        AllowanceChangeEvent, TokenClient, TokenEvent, TransferEvent,
    };

    let spender = ContractAddress::named("spender");
    let receiver = ContractAddress::named("receiver");
    env.advance_block();
    let grant = env.transact(|tx| {
        tx.call(&TEST_RECIPIENT).run(move || {
            let client = TokenClient::new(&token);
            assert_eq!(client.get_balance(), 25);
            client.adjust_allowance(&spender, 13);
        })
    });
    grant.assert_success();
    let change = TokenEvent::AllowanceChange(AllowanceChangeEvent::new(
        &TEST_RECIPIENT,
        &spender,
        13,
    ));
    check_events(&[(&change).into()], grant.events());

    env.advance_block();
    let spend = env.transact(|tx| {
        tx.call(&spender).run(move || {
            let client = TokenClient::new(&token);
            let before = client.get_balance_of(&receiver);
            #[cfg(not(feature = "no_check_aborts"))]
            {
                use thruput_sdk::MatchExn;
                use thruput_token_if::TokenError;

                let error = client
                    .try_transfer_from(&TEST_RECIPIENT, &receiver, 14)
                    .unwrap_err();
                assert_eq!(error.try_as(), Some(TokenError::TooLarge));
            }
            client.transfer_from(&TEST_RECIPIENT, &receiver, 7);
            assert_eq!(client.get_balance_of(&TEST_RECIPIENT), 18);
            assert_eq!(
                client.get_balance_of(&receiver),
                before.checked_add(7).unwrap()
            );
            assert_eq!(client.allowance(&TEST_RECIPIENT, &spender), 6);
        })
    });
    spend.assert_success();
    let transfer = TokenEvent::Transfer(TransferEvent::new(
        &TEST_RECIPIENT,
        &receiver,
        7,
    ));
    check_events(&[(&transfer).into()], spend.events());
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
