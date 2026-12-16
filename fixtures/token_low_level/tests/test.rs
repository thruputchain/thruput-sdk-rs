#[test]
fn run_test() {
    let env = thruput_sdk::TestEnvironment::no_cost();
    let test_contract = token_low_level::register_mock_contract(&env);
    let test_contract_hash = *test_contract.as_hash();

    thruput_token_native_test::test_token_contract(env, &test_contract_hash);
}
