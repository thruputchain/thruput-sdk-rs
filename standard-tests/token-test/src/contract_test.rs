use crate::model::Model;
use thruput_sdk::*;
use thruput_token_if::*;

#[cfg(feature = "metadata")]
mod metadata {
    pub use thruput_token_metadata_if::*;

    pub const TOKEN_NAME: &str = "Test Token";
    pub const TOKEN_SYMBOL: &str = "TEST-TOK";
    pub const TOKEN_DECIMALS: u32 = 18;
}
#[cfg(feature = "metadata")]
use metadata::*;

// Deployment hooks for the SDK fixtures only. Other implementations
// can run token_funded_test after their own setup.
#[cfg(not(feature = "metadata"))]
#[contract(version = "0.1.0", throws = TokenError)]
pub trait FixtureInit {
    fn initialize(&mut self, administrator: &ContractAddress);
}
#[cfg(feature = "metadata")]
#[contract(version = "0.1.0", throws = TokenError)]
pub trait MetadataInit {
    fn initialize(
        &mut self,
        administrator: &ContractAddress,
        name: Name,
        symbol: Symbol,
        decimals: u32,
    );
}
hash_ident! { static TEST_NONCE: DeployNonce; }
hash_ident! { pub static TEST_RECIPIENT: ContractAddress; }

pub fn token_test_setup(
    target: &ContractHash<TokenClient>,
) -> Address<TokenClient> {
    // Deploy the target contract
    target.deploy(&TEST_NONCE)
}

/// Initialize and mint on an SDK fixture, then run the common token checks.
pub fn token_test(deployed_addr: &ContractAddress) -> Model {
    let owner = get_current_address();

    let mut m = Model::default();
    m.initialize(&owner);

    let client = TokenClient::new(deployed_addr);

    #[cfg(feature = "metadata")]
    {
        let client_meta = TokenMetadataClient::new(deployed_addr);
        MetadataInitClient::new(deployed_addr).initialize(
            &owner,
            TOKEN_NAME.try_into().unwrap(),
            TOKEN_SYMBOL.try_into().unwrap(),
            TOKEN_DECIMALS,
        );

        let name = client_meta.name();
        let symbol = client_meta.symbol();

        assert_eq!(TOKEN_NAME, name.as_str());
        assert_eq!(TOKEN_SYMBOL, symbol.as_str());
        assert_eq!(TOKEN_DECIMALS, client_meta.decimals());
    }

    #[cfg(not(feature = "metadata"))]
    FixtureInitClient::new(deployed_addr).initialize(&owner);

    // Mint (an amount != 100, so a hardcoded event amount can't hide)
    let amt = 101;
    TokenMintClient::new(deployed_addr).mint(&owner, amt);
    m.mint(&owner, amt);

    #[cfg(not(feature = "no_check_aborts"))]
    assert_eq!(
        TokenMintClient::new(deployed_addr)
            .try_mint(&owner, -1)
            .unwrap_err()
            .try_as(),
        Some(TokenError::NegativeAmount),
    );

    check_funded_token(&client, &mut m);
    m
}

/// Run the common token checks after implementation-specific setup.
///
/// The caller must hold at least 25 units. The test recipient must start
/// with no balance or allowance. The returned log excludes setup events.
/// In the native harness, run `test_delegated_transfer` after commit to
/// check spending from the recipient in a separate caller frame.
pub fn token_funded_test(
    deployed_addr: &ContractAddress,
    balance: Amount,
    total_supply: Amount,
) -> Model {
    let owner = get_current_address();
    let mut m = Model::default();
    m.initialize(&owner);
    m.total_supply = total_supply;
    m.balances.insert(owner, balance);
    check_funded_token(&TokenClient::new(deployed_addr), &mut m);
    m
}

fn check_funded_token(client: &TokenClient, m: &mut Model) {
    let other = &TEST_RECIPIENT;
    let owner = get_current_address();
    let balance = m.balances[&owner];
    assert!(balance >= 25);
    assert_eq!(client.get_balance(), balance);
    m.check(client);
    client.transfer(other, 25);
    m.transfer(other, 25);

    #[cfg(not(feature = "no_check_aborts"))]
    {
        // Transfer too much
        assert_eq!(
            client.try_transfer(other, balance).unwrap_err().try_as(),
            Some(TokenError::TooLarge),
        );
        // Negative amounts
        assert_eq!(
            client.try_transfer(other, -1).unwrap_err().try_as(),
            Some(TokenError::NegativeAmount),
        );
        assert_eq!(
            client
                .try_transfer_from(&owner, other, -1)
                .unwrap_err()
                .try_as(),
            Some(TokenError::NegativeAmount),
        );
    }

    // Exercise positive, negative, and zero changes at the amount boundary.
    for difference in [i128::MAX, -(i128::MAX - 7), 10, -4, 0] {
        client.adjust_allowance(other, difference);
        m.adjust_allowance(other, difference);
        m.check_allowances(client);
    }
    #[cfg(not(feature = "no_check_aborts"))]
    {
        assert_eq!(
            client
                .try_adjust_allowance(other, -14)
                .unwrap_err()
                .try_as(),
            Some(TokenError::TooLarge),
        );
        assert_eq!(
            client
                .try_adjust_allowance(other, i128::MAX)
                .unwrap_err()
                .try_as(),
            Some(TokenError::TooLarge),
        );
    }
    for _ in 0..2 {
        client.delete_allowance(other);
        m.delete_allowance(other);
        m.check_allowances(client);
    }

    m.check(client);
    assert_eq!(client.get_balance(), balance - 25);
}
