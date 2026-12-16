#[test]
fn run_test() {
    let env = thruput_sdk::TestEnvironment::no_cost();
    let test_contract = token_raw_storage::register_mock_contract(&env);

    thruput_token_native_test::test_token_contract(
        env,
        test_contract.as_hash(),
    );
}
