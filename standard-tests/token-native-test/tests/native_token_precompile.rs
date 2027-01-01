use thruput_sdk::types::genesis_addresses::{
    ADDRESS_GENESIS_ROOT, ADDRESS_NATIVE_TOKEN,
};
use thruput_sdk::{ContractAddress, MatchExn, Named, TestEnvironment};
use thruput_token_if::{
    MintEvent, StdTokenEvent, TokenError, TokenEvent, TokenMintClient,
};
use thruput_token_native_test::{
    check_events, test_delegated_transfer, token_funded_test,
};

#[test]
fn native_token_passes_funded_conformance() {
    let env = TestEnvironment::no_cost();
    let owner = ContractAddress::named("token_test");
    let token = &ADDRESS_NATIVE_TOKEN;
    const SUPPLY: i128 = 101;

    let funding = env.transact(|tx| {
        tx.call(&ADDRESS_GENESIS_ROOT).run(move || {
            TokenMintClient::new(token).mint(&owner, SUPPLY);
        })
    });
    funding.assert_success();
    let mint = TokenEvent::Mint(MintEvent::new(&owner, SUPPLY));
    check_events(&[(&mint).into()], funding.events());
    env.advance_block();

    let result = env.transact(|tx| {
        tx.call(&owner).run(move || {
            let error =
                TokenMintClient::new(token).try_mint(&owner, 1).unwrap_err();
            assert_eq!(error.try_as(), Some(TokenError::MustBeContractOwner));
            token_funded_test(token, SUPPLY, SUPPLY).events
        })
    });
    result.assert_success();
    let expected: Vec<StdTokenEvent> = result.assert_return_as();
    check_events(&expected, result.events());
    test_delegated_transfer(&env, ADDRESS_NATIVE_TOKEN);
}
