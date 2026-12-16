use thruput_sdk::ContractAddress;

fn initialize_token(address: &ContractAddress, admin: &ContractAddress) {
    token_permit::FixtureInitClient::new(address).initialize(admin);
}

#[path = "shared/mod.rs"]
mod shared;

#[test]
fn token_does_not_require_metadata() {
    use thruput_interface_discovery_if::InterfaceDiscoveryClient;
    use thruput_sdk::*;
    use thruput_token_if::TokenClient;
    use thruput_token_metadata_if::TokenMetadataClient;
    let env = TestEnvironment::no_cost();
    let token = token_permit::register_mock_contract(&env);
    let address = ContractAddress::new([9; 32]);
    env.setup_create_deployment(&address, &token.as_contract());
    env.transact(|tx| {
        tx.call(&ContractAddress::new([8; 32])).run(|| {
            assert_eq!(
                InterfaceDiscoveryClient::new(&address)
                    .supports::<(TokenClient, TokenMetadataClient)>(),
                [true, false]
            );
        })
    })
    .assert_success();
}
