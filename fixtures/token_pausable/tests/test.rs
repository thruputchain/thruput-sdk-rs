//! Host-side tests for the pausable Token example: metadata, pause
//! gating, and role-based access control across multiple callers.

use thruput_access_control_if::{
    AccessControlClient, AccessControlError, DEFAULT_ADMIN_ROLE, Role,
    RoleGrantedEvent, RoleRevokedEvent,
};
use thruput_interface_discovery_if::{
    InterfaceDiscoveryClient, InterfaceIds, InterfaceSupport,
};
use thruput_sdk::call::CallError;
use thruput_sdk::*;
use thruput_token_if::{TokenClient, TokenError};
use thruput_token_metadata_if::TokenMetadataClient;
use thruput_token_pausable_if::{
    PausedEvent, TokenPausableClient, TokenPausableError, UnpausedEvent,
};
use token_pausable::PAUSER_ROLE;

hash_ident! { static TEST_NONCE: DeployNonce; }
hash_ident! { static ADMIN: ContractAddress; }
hash_ident! { static OTHER: ContractAddress; }

const TOKEN_NAME: &str = "Pausable Token";
const TOKEN_SYMBOL: &str = "PAUSE";
const TOKEN_DECIMALS: u32 = 6;

/// Deploy the contract and initialize it (with metadata) as `ADMIN`.
fn deploy_and_init(env: &TestEnvironmentHandle) -> ContractAddress {
    let contract = token_pausable::register_mock_contract(env);
    let code = ContractHash::<TokenMetadataClient>::of_mock(&contract);

    let result = env.transact(|tx| {
        tx.call(&ADMIN).run(move || {
            let addr = code.deploy(&TEST_NONCE);
            token_pausable::MetadataInitClient::new(&addr).initialize(
                &ADMIN,
                TOKEN_NAME.try_into().unwrap(),
                TOKEN_SYMBOL.try_into().unwrap(),
                TOKEN_DECIMALS,
            );
            *addr
        })
    });
    result.assert_success();
    env.advance_block();
    result.assert_return_as()
}

fn granted_events(
    result: &TransactResult,
) -> Vec<(Role, ContractAddress, ContractAddress)> {
    result
        .events()
        .iter()
        .filter_map(|e| RoleGrantedEvent::try_from(EmittedEvent::from(e)).ok())
        .map(|e| (*e.role, *e.account, e.sender))
        .collect()
}

fn revoked_events(
    result: &TransactResult,
) -> Vec<(Role, ContractAddress, ContractAddress)> {
    result
        .events()
        .iter()
        .filter_map(|e| RoleRevokedEvent::try_from(EmittedEvent::from(e)).ok())
        .map(|e| (*e.role, *e.account, e.sender))
        .collect()
}

#[test]
fn initialize_sets_metadata_and_roles() {
    let env = TestEnvironment::no_cost();
    let contract = token_pausable::register_mock_contract(&env);
    let code = ContractHash::<(
        TokenMetadataClient,
        TokenClient,
        AccessControlClient,
        TokenPausableClient,
    )>::of_mock(&contract);

    let result = env.transact(|tx| {
        tx.call(&ADMIN).run(move || {
            let addr = code.deploy(&TEST_NONCE);

            let meta = TokenMetadataClient::at(&addr);
            token_pausable::MetadataInitClient::new(&addr).initialize(
                &ADMIN,
                TOKEN_NAME.try_into().unwrap(),
                TOKEN_SYMBOL.try_into().unwrap(),
                TOKEN_DECIMALS,
            );
            assert_eq!(TOKEN_NAME, meta.name().as_str());
            assert_eq!(TOKEN_SYMBOL, meta.symbol().as_str());
            assert_eq!(TOKEN_DECIMALS, meta.decimals());
            assert_eq!(TokenClient::at(&addr).get_balance_of(&ADMIN), 0);

            // A second initialize is rejected.
            assert_eq!(
                token_pausable::MetadataInitClient::new(&addr)
                    .try_initialize(
                        &ADMIN,
                        meta.name(),
                        meta.symbol(),
                        meta.decimals()
                    )
                    .unwrap_err()
                    .try_as(),
                Some(TokenError::AlreadyInitialized),
            );

            // The administrator starts with both roles; nobody else has any.
            let access = AccessControlClient::at(&addr);
            assert!(access.has_role(DEFAULT_ADMIN_ROLE, &ADMIN));
            assert!(access.has_role(&PAUSER_ROLE, &ADMIN));
            assert!(!access.has_role(DEFAULT_ADMIN_ROLE, &OTHER));
            assert!(!access.has_role(&PAUSER_ROLE, &OTHER));
            assert_eq!(
                access.get_role_admin(&PAUSER_ROLE),
                *DEFAULT_ADMIN_ROLE
            );

            // The token starts unpaused.
            assert!(!TokenPausableClient::at(&addr).paused());
        })
    });
    result.assert_success();

    // Initialization granted exactly the two administrator roles.
    assert_eq!(
        granted_events(&result),
        vec![
            (*DEFAULT_ADMIN_ROLE, ADMIN, ADMIN),
            (PAUSER_ROLE, ADMIN, ADMIN),
        ]
    );
}

#[test]
fn pause_blocks_balance_changes() {
    let env = TestEnvironment::no_cost();
    let addr = deploy_and_init(&env);

    // Fund both parties while unpaused.
    let result = env.transact(|tx| {
        tx.call(&ADMIN).run(move || {
            let token = TokenClient::new(&addr);
            thruput_token_if::TokenMintClient::new(&addr).mint(&ADMIN, 100);
            token.transfer(&OTHER, 30);
        })
    });
    result.assert_success();
    env.advance_block();

    // A non-pauser cannot pause, but can still transfer.
    let result = env.transact(|tx| {
        tx.call(&OTHER).run(move || {
            assert_eq!(
                TokenPausableClient::new(&addr)
                    .try_pause()
                    .unwrap_err()
                    .try_as(),
                Some(TokenPausableError::MustBePauser),
            );
            TokenClient::new(&addr).transfer(&ADMIN, 5);
        })
    });
    result.assert_success();
    env.advance_block();

    // Pause, then verify every balance-changing operation is rejected
    // while reads and allowance adjustments stay available.
    let result = env.transact(|tx| {
        tx.call(&ADMIN).run(move || {
            let pausable = TokenPausableClient::new(&addr);
            pausable.pause();
            assert!(pausable.paused());

            let token = TokenClient::new(&addr);
            // `EnforcedPause` is deliberately absent from Token's `throws`
            // contract, yet it is reached here exactly like a declared
            // error: the selector identifies the type, not the interface.
            let enforced_pause = |r: Result<(), CallError>| {
                assert_eq!(
                    r.unwrap_err().try_as(),
                    Some(TokenPausableError::EnforcedPause),
                );
            };
            enforced_pause(token.try_transfer(&OTHER, 1));
            enforced_pause(token.try_transfer_from(&OTHER, &ADMIN, 1));
            enforced_pause(
                thruput_token_if::TokenMintClient::new(&addr)
                    .try_mint(&ADMIN, 1),
            );

            // Reads and allowance adjustments are not paused.
            assert_eq!(token.get_balance(), 75);
            assert_eq!(token.get_balance_of(&OTHER), 25);
            assert_eq!(token.total_supply(), 100);
            token.adjust_allowance(&OTHER, 10);
            assert_eq!(token.allowance(&ADMIN, &OTHER), 10);

            // Pausing an already-paused token is rejected.
            assert_eq!(
                pausable.try_pause().unwrap_err().try_as(),
                Some(TokenPausableError::EnforcedPause),
            );
        })
    });
    result.assert_success();
    let paused: Vec<PausedEvent> = result
        .events()
        .iter()
        .filter_map(|e| PausedEvent::try_from(EmittedEvent::from(e)).ok())
        .collect();
    assert_eq!(paused, vec![PausedEvent::new(ADMIN)]);
    env.advance_block();

    // Unpause restores transfers; unpausing twice is rejected.
    let result = env.transact(|tx| {
        tx.call(&ADMIN).run(move || {
            let pausable = TokenPausableClient::new(&addr);
            pausable.unpause();
            assert!(!pausable.paused());
            assert_eq!(
                pausable.try_unpause().unwrap_err().try_as(),
                Some(TokenPausableError::ExpectedPause),
            );

            let token = TokenClient::new(&addr);
            token.transfer(&OTHER, 5);
            assert_eq!(token.get_balance(), 70);
        })
    });
    result.assert_success();
    let unpaused: Vec<UnpausedEvent> = result
        .events()
        .iter()
        .filter_map(|e| UnpausedEvent::try_from(EmittedEvent::from(e)).ok())
        .collect();
    assert_eq!(unpaused, vec![UnpausedEvent::new(ADMIN)]);
}

#[test]
fn roles_gate_pausing_and_are_administered() {
    let env = TestEnvironment::no_cost();
    let addr = deploy_and_init(&env);

    // The admin grants OTHER the pauser role; regranting is a no-op.
    let result = env.transact(|tx| {
        tx.call(&ADMIN).run(move || {
            let access = AccessControlClient::new(&addr);
            access.grant_role(&PAUSER_ROLE, &OTHER);
            assert!(access.has_role(&PAUSER_ROLE, &OTHER));
            access.grant_role(&PAUSER_ROLE, &OTHER);
        })
    });
    result.assert_success();
    assert_eq!(granted_events(&result), vec![(PAUSER_ROLE, OTHER, ADMIN)]);
    env.advance_block();

    // OTHER can now pause and unpause, but still cannot administer
    // roles, and can renounce its own.
    let result = env.transact(|tx| {
        tx.call(&OTHER).run(move || {
            let pausable = TokenPausableClient::new(&addr);
            pausable.pause();
            pausable.unpause();

            let access = AccessControlClient::new(&addr);
            assert_eq!(
                access
                    .try_grant_role(&PAUSER_ROLE, &OTHER)
                    .unwrap_err()
                    .try_as(),
                Some(AccessControlError::MissingRole),
            );
            assert_eq!(
                access
                    .try_revoke_role(&PAUSER_ROLE, &ADMIN)
                    .unwrap_err()
                    .try_as(),
                Some(AccessControlError::MissingRole),
            );

            access.renounce_role(&PAUSER_ROLE);
            assert!(!access.has_role(&PAUSER_ROLE, &OTHER));
            assert_eq!(
                pausable.try_pause().unwrap_err().try_as(),
                Some(TokenPausableError::MustBePauser),
            );

            // Renouncing a role that isn't held is a no-op.
            access.renounce_role(&PAUSER_ROLE);
        })
    });
    result.assert_success();
    assert_eq!(revoked_events(&result), vec![(PAUSER_ROLE, OTHER, OTHER)]);
    env.advance_block();

    // The admin revokes a re-granted role; revoking an unheld role is a
    // no-op.
    let result = env.transact(|tx| {
        tx.call(&ADMIN).run(move || {
            let access = AccessControlClient::new(&addr);
            access.grant_role(&PAUSER_ROLE, &OTHER);
            access.revoke_role(&PAUSER_ROLE, &OTHER);
            assert!(!access.has_role(&PAUSER_ROLE, &OTHER));
            access.revoke_role(&PAUSER_ROLE, &OTHER);
        })
    });
    result.assert_success();
    assert_eq!(revoked_events(&result), vec![(PAUSER_ROLE, OTHER, ADMIN)]);
}

/// InterfaceDiscovery: `supports_interface` answers for exactly the interfaces this
/// contract implements (InterfaceDiscovery itself included), and `supports` reads a
/// target without the entrypoint, or no contract at all, as `false`.
#[test]
fn supports_interface_reports_derived_claims() {
    use token_pausable::{
        AccessControl, PausableTokenContract, Token, TokenMetadata,
        TokenPausable,
    };

    hash_ident! { static BARE_NONCE: DeployNonce; }

    let env = TestEnvironment::no_cost();
    let addr = deploy_and_init(&env);
    // A real contract that does not implement InterfaceDiscovery.
    let bare_code = ContractHash::<counter::CounterClient>::of_mock(
        &counter::register_mock_contract(&env),
    );

    let result = env.transact(|tx| {
        tx.call(&OTHER).run(move || {
            let bare_addr = *bare_code.deploy(&BARE_NONCE);
            let interface_discovery = InterfaceDiscoveryClient::new(&addr);

            // Every implemented interface, named through the trait...
            for id in [
                thruput_interface_discovery_if::InterfaceDiscoveryEntrypoints::INTERFACE_ID,
                <PausableTokenContract as Token>::INTERFACE_ID,
                <PausableTokenContract as TokenMetadata>::INTERFACE_ID,
                <PausableTokenContract as TokenPausable>::INTERFACE_ID,
                <PausableTokenContract as AccessControl>::INTERFACE_ID,
            ] {
                assert!(interface_discovery.supports_interface(id));
            }
            // ...and the interface crates agree on those IDs without
            // naming the implementing type.
            assert!(interface_discovery.supports_interface(
                thruput_token_if::TokenEntrypoints::INTERFACE_ID
            ));
            // `supports` names the interfaces by their clients.
            assert_eq!(
                interface_discovery
                    .supports::<(thruput_token_if::TokenClient, InterfaceDiscoveryClient)>(
                    ),
                [true, true]
            );

            // An interface it does not implement, and an arbitrary ID.
            assert!(!interface_discovery.supports_interface(
                thruput_signed_op_if::SignedOpEntrypoints::INTERFACE_ID
            ));
            assert!(!interface_discovery.supports_interface([0xff; 8]));

            // A target without InterfaceDiscovery, and no contract at all, are "no".
            assert_eq!(
                InterfaceDiscoveryClient::new(&bare_addr)
                    .supports::<(thruput_token_if::TokenClient,)>(),
                [false]
            );
            const EMPTY_ADDR: ContractAddress =
                ContractAddress::new([0x78; 32]);
            assert_eq!(
                InterfaceDiscoveryClient::new(&EMPTY_ADDR)
                    .supports::<(thruput_token_if::TokenClient,)>(),
                [false]
            );
        })
    });
    result.assert_success();
}

/// InterfaceDiscovery as a list: `supports_interfaces` answers every queried id in
/// query order (duplicates and unknown ids included) and agrees with
/// `supports_interface` id by id.
#[test]
fn supports_interfaces_answers_each_queried_id_in_order() {
    use token_pausable::{
        AccessControl, PausableTokenContract, Token, TokenMetadata,
        TokenPausable,
    };

    let env = TestEnvironment::no_cost();
    let addr = deploy_and_init(&env);

    let result = env.transact(|tx| {
        tx.call(&OTHER).run(move || {
            let interface_discovery = InterfaceDiscoveryClient::new(&addr);

            let query = InterfaceIds::from_slice(&[
                <PausableTokenContract as Token>::INTERFACE_ID,
                thruput_signed_op_if::SignedOpEntrypoints::INTERFACE_ID,
                <PausableTokenContract as TokenMetadata>::INTERFACE_ID,
                [0xff; 8],
                <PausableTokenContract as TokenPausable>::INTERFACE_ID,
                <PausableTokenContract as AccessControl>::INTERFACE_ID,
                thruput_interface_discovery_if::InterfaceDiscoveryEntrypoints::INTERFACE_ID,
                // A repeated id is answered again.
                <PausableTokenContract as Token>::INTERFACE_ID,
            ])
            .unwrap();
            let expected = InterfaceSupport::from_slice(&[
                true, false, true, false, true, true, true, true,
            ])
            .unwrap();

            // The list answer is the single answers, in query order.
            assert_eq!(interface_discovery.supports_interfaces(&query), expected);
            for (id, supported) in query.iter().zip(&expected) {
                assert_eq!(interface_discovery.supports_interface(*id), *supported);
            }

            // An empty query gets an empty answer.
            assert_eq!(
                interface_discovery.supports_interfaces(&InterfaceIds::new()),
                InterfaceSupport::new()
            );
        })
    });
    result.assert_success();
}
