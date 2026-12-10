//! SEP-41 as client code over the issuer token's native interfaces.
use erc20_issuer::*;
use erc721::ERC165Client;
use thruput_sdk::*;
use thruput_sep41::{SEP41Error, SEP41View};

const TOKEN: ContractAddress = ContractAddress::new([0x20; 32]);
const ADMIN: ContractAddress = ContractAddress::new([0x21; 32]);
const ALICE: ContractAddress = ContractAddress::new([0x22; 32]);
const BOB: ContractAddress = ContractAddress::new([0x23; 32]);
const SPENDER: ContractAddress = ContractAddress::new([0x24; 32]);
fn view() -> SEP41View<'static> {
    SEP41View::new(&TOKEN)
}
fn call(
    env: &TestEnvironmentHandle,
    who: &ContractAddress,
    f: impl FnOnce() + std::panic::UnwindSafe,
) -> TransactResult {
    env.transact(|tx| tx.call(who).run(f))
}
fn setup() -> TestEnvironmentHandle {
    let env = TestEnvironment::no_cost();
    let contract =
        if let Some(path) = std::env::var_os("ISSUER_TOKEN_RV32_ARTIFACT") {
            thruput_sdk::types::Contract::kRv32 {
                rv32_contract: thruput_sdk::types::contract::ContractBlob {
                    data: thruput_sdk::xdr::BytesM(
                        std::fs::read(path).expect("read RV32 artifact"),
                    ),
                },
            }
        } else {
            erc20_issuer::register_mock_contract(&env).as_contract()
        };
    env.setup_create_contract(&contract);
    env.setup_create_deployment(&TOKEN, &contract);
    call(&env, &ADMIN, || {
        ERC20AdminClient::new(&TOKEN).initialize(
            &ADMIN,
            "Reference Token".try_into().unwrap(),
            "ABCDEFGHIJKL".try_into().unwrap(),
            7,
            Policy {
                auth_required: false,
                auth_revocable: false,
                clawback_enabled: false,
            },
        );
        ERC20Client::new(&TOKEN).mint(&ALICE, 100);
    })
    .assert_success();
    env.advance_block();
    env
}
/// The current height, read from inside a frame.
fn current_ledger(env: &TestEnvironmentHandle) -> i64 {
    let result = env.transact(|tx| tx.call(&BOB).run(get_block_height));
    result.assert_success();
    result.assert_return_as::<BlockHeight>().as_blocks()
}
fn approve(env: &TestEnvironmentHandle, amount: i128, live_until: i64) {
    call(env, &ALICE, move || {
        view().approve(
            &SPENDER,
            amount,
            Some(BlockHeight::from_blocks(live_until)),
        )
    })
    .assert_success();
    env.advance_block();
}
fn assert_allowance(env: &TestEnvironmentHandle, expected: i128) {
    call(env, &BOB, move || {
        assert_eq!(view().allowance(&ALICE, &SPENDER), expected)
    })
    .assert_success();
}

#[test]
fn operations_map_onto_the_native_interfaces() {
    let env = setup();
    let ledger = current_ledger(&env);
    call(&env, &ALICE, move || {
        view().transfer(&BOB, 10);
        view().approve(
            &SPENDER,
            30,
            Some(BlockHeight::from_blocks(ledger + 10)),
        );
        view().burn(10);
    })
    .assert_success();
    env.advance_block();
    call(&env, &SPENDER, || {
        view().transfer_from(&ALICE, &BOB, 5);
        view().burn_from(&ALICE, 5);
    })
    .assert_success();
    env.advance_block();
    call(&env, &BOB, || {
        assert_eq!(view().balance(&ALICE), 70);
        assert_eq!(view().balance(&BOB), 15);
        assert_eq!(view().allowance(&ALICE, &SPENDER), 20);
        assert_eq!(view().decimals(), 7);
        assert_eq!(view().name().as_str(), "Reference Token");
        assert_eq!(view().symbol().as_str(), "ABCDEFGHIJKL");
        assert_eq!(ERC20Client::new(&TOKEN).total_supply(), 85);
    })
    .assert_success();
}

#[test]
fn approve_replaces_the_allowance_and_zero_revokes_whatever_the_expiry() {
    let env = setup();
    let ledger = current_ledger(&env);
    approve(&env, 30, ledger + 10);
    approve(&env, 10, ledger + 10);
    assert_allowance(&env, 10);
    approve(&env, 0, 0);
    assert_allowance(&env, 0);
}

#[test]
fn approval_after_expiry_discards_the_stored_remainder() {
    let env = setup();
    let ledger = current_ledger(&env);
    approve(&env, 20, ledger + 1);
    call(&env, &SPENDER, || view().transfer_from(&ALICE, &BOB, 5))
        .assert_success();
    env.advance_block();
    assert_allowance(&env, 0);

    let until = current_ledger(&env) + 10;
    let result = call(&env, &ALICE, move || {
        view().approve(&SPENDER, 9, Some(BlockHeight::from_blocks(until)));
    });
    result.assert_success();
    result.assert_event_count(2);
    result.assert_raw_event(0, |raw| {
        let event =
            AllowanceResetEvent::try_from(EmittedEvent::from(raw.raw()))
                .unwrap();
        assert_eq!((event.removed, event.until.as_blocks()), (15, until));
    });
    result.assert_raw_event(1, |raw| {
        let event =
            AllowanceChangeEvent::try_from(EmittedEvent::from(raw.raw()))
                .unwrap();
        assert_eq!(event.difference, 9);
    });
    env.advance_block();
    assert_allowance(&env, 9);
    call(&env, &SPENDER, || view().transfer_from(&ALICE, &BOB, 9))
        .assert_success();
    env.advance_block();
    assert_allowance(&env, 0);
    let exhausted =
        call(&env, &SPENDER, || view().transfer_from(&ALICE, &BOB, 1));
    assert_eq!(
        exhausted.assert_abort_as::<ERC20Error>(),
        ERC20Error::TooLarge
    );
    exhausted.assert_no_events();
}

#[test]
fn zero_approval_deletes_an_expired_grants_stored_remainder() {
    let env = setup();
    let ledger = current_ledger(&env);
    approve(&env, 20, ledger);
    assert_allowance(&env, 0);

    for removed in [20, 0] {
        let result = call(&env, &ALICE, || {
            view().approve(&SPENDER, 0, Some(BlockHeight::ZERO));
        });
        result.assert_success();
        result.assert_event_count(1);
        result.assert_raw_event(0, |raw| {
            let event =
                AllowanceDeleteEvent::try_from(EmittedEvent::from(raw.raw()))
                    .unwrap();
            assert_eq!(event.removed, removed);
        });
        env.advance_block();
        assert_allowance(&env, 0);
    }
}

#[test]
fn approval_is_spendable_through_live_until_ledger_inclusive() {
    let env = setup();
    let ledger = current_ledger(&env);
    approve(&env, 20, ledger + 1);
    call(&env, &SPENDER, || view().transfer_from(&ALICE, &BOB, 5))
        .assert_success();
    env.advance_block();
    assert_allowance(&env, 0);
    call(&env, &SPENDER, || {
        assert_eq!(
            ERC20Client::new(&TOKEN)
                .try_transfer_from(&ALICE, &BOB, 1)
                .unwrap_err()
                .try_as(),
            Some(ERC20Error::TooLarge)
        );
    })
    .assert_success();
}

#[test]
fn approve_rejects_negative_amounts_and_expired_approvals() {
    let env = setup();
    let ledger = current_ledger(&env);
    assert!(ledger > 0);
    let negative = call(&env, &ALICE, move || {
        view().approve(&SPENDER, -1, Some(BlockHeight::from_blocks(ledger)))
    });
    assert_eq!(
        negative.assert_abort_as::<ERC20Error>(),
        ERC20Error::NegativeAmount
    );
    negative.assert_no_events();
    let expired = call(&env, &ALICE, move || {
        view().approve(&SPENDER, 1, Some(BlockHeight::from_blocks(ledger - 1)))
    });
    assert_eq!(
        expired.assert_abort_as::<SEP41Error>(),
        SEP41Error::InvalidExpiration
    );
    expired.assert_no_events();
}

#[test]
fn approve_conflicts_with_a_same_block_spend_in_both_orders() {
    for approve_first in [false, true] {
        let env = setup();
        let ledger = current_ledger(&env);
        approve(&env, 50, ledger + 10);
        let replace = || {
            call(&env, &ALICE, move || {
                view().approve(
                    &SPENDER,
                    5,
                    Some(BlockHeight::from_blocks(ledger + 10)),
                )
            })
        };
        let spend =
            || call(&env, &SPENDER, || view().transfer_from(&ALICE, &BOB, 10));
        let (first, second) = if approve_first {
            (replace(), spend())
        } else {
            (spend(), replace())
        };
        first.assert_success();
        second.assert_commit_failed_nondeterministically();
        env.advance_block();
        assert_allowance(&env, if approve_first { 5 } else { 40 });
    }
}

#[test]
fn is_supported_reads_the_tokens_erc165_claims() {
    const NFT: ContractAddress = ContractAddress::new([0x25; 32]);
    const BARE: ContractAddress = ContractAddress::new([0x26; 32]);
    // No contract is deployed here.
    const EMPTY: ContractAddress = ContractAddress::new([0x27; 32]);
    let env = setup();
    for (addr, contract) in [
        (NFT, erc721::register_mock_contract(&env).as_contract()),
        (BARE, counter::register_mock_contract(&env).as_contract()),
    ] {
        env.setup_create_contract(&contract);
        env.setup_create_deployment(&addr, &contract);
    }
    call(&env, &BOB, || {
        assert_eq!(view().is_supported(), Some(true));
        assert_eq!(SEP41View::new(&NFT).is_supported(), Some(false));
        assert_eq!(SEP41View::new(&BARE).is_supported(), None);
        assert_eq!(view().supports_expiry(), Some(true));
        assert_eq!(SEP41View::new(&NFT).supports_expiry(), Some(false));
        assert_eq!(SEP41View::new(&BARE).supports_expiry(), None);
        assert_eq!(SEP41View::new(&EMPTY).is_supported(), None);
        assert_eq!(SEP41View::new(&EMPTY).supports_expiry(), None);
    })
    .assert_success();
}

/// The interfaces the SEP-41 operations call, as an address type.
type Sep41Token = Address<(ERC20Client, ERC20BurnClient, ERC20MetadataClient)>;

#[test]
fn view_from_a_typed_address() {
    let env = setup();
    call(&env, &ALICE, || {
        let token = Sep41Token::new(TOKEN);
        let view = SEP41View::at(&token);
        assert_eq!(view.balance(&ALICE), 100);
        assert_eq!(view.decimals(), 7);
        view.transfer(&BOB, 40);
        view.burn(10);
        assert_eq!(view.balance(&ALICE), 50);
        assert_eq!(SEP41View::new(&token).balance(&BOB), 40);

        // The order of the list, and what else is in it, do not matter.
        let wider = Address::<(
            ERC165Client,
            ERC20MetadataClient,
            ERC20BurnClient,
            ERC20Client,
        )>::new(TOKEN);
        assert_eq!(SEP41View::at(&wider).balance(&BOB), 40);
    })
    .assert_success();
}

#[test]
fn typed_address_drives_the_interface_probe() {
    const NFT: ContractAddress = ContractAddress::new([0x25; 32]);
    const BARE: ContractAddress = ContractAddress::new([0x26; 32]);
    const EMPTY: ContractAddress = ContractAddress::new([0x27; 32]);
    let env = setup();
    for (addr, contract) in [
        (NFT, erc721::register_mock_contract(&env).as_contract()),
        (BARE, counter::register_mock_contract(&env).as_contract()),
    ] {
        env.setup_create_contract(&contract);
        env.setup_create_deployment(&addr, &contract);
    }
    call(&env, &BOB, || {
        assert!(ERC165Client::supports_address(&Sep41Token::new(TOKEN)));
        assert!(ERC165Client::supports_address(
            &Address::<ERC20Client>::new(TOKEN)
        ));
        // One unimplemented interface fails the whole address.
        assert!(!ERC165Client::supports_address(&Address::<(
            ERC20Client,
            erc721::ERC721Client
        )>::new(TOKEN)));
        // Implements ERC-165, but none of these; no ERC-165; no contract.
        assert!(!ERC165Client::supports_address(&Sep41Token::new(NFT)));
        assert!(!ERC165Client::supports_address(&Sep41Token::new(BARE)));
        assert!(!ERC165Client::supports_address(&Sep41Token::new(EMPTY)));
    })
    .assert_success();
}

#[test]
fn approval_without_a_deadline_never_expires() {
    let env = setup();
    call(&env, &ALICE, || view().approve(&SPENDER, 30, None)).assert_success();
    for _ in 0..3 {
        env.advance_block();
    }
    call(&env, &SPENDER, || {
        view().transfer_from(&ALICE, &BOB, 10);
        assert_eq!(view().allowance(&ALICE, &SPENDER), 20);
    })
    .assert_success();
}

#[test]
fn zero_amount_burn_from_succeeds_after_expiry() {
    let env = setup();
    let ledger = current_ledger(&env);
    approve(&env, 20, ledger);
    assert_allowance(&env, 0);
    call(&env, &SPENDER, || {
        view().burn_from(&ALICE, 0);
        view().transfer_from(&ALICE, &BOB, 0);
    })
    .assert_success();
}

/// The event shapes a SEP-41 postprocessor rebuilds `approve` from: a reset or
/// delete zeroes the allowance, and the change after it is the new amount.
#[test]
fn approve_emits_a_zeroing_event_then_the_amount() {
    let env = setup();
    let ledger = current_ledger(&env);
    let result = call(&env, &ALICE, move || {
        view().approve(
            &SPENDER,
            30,
            Some(BlockHeight::from_blocks(ledger + 10)),
        );
        view().approve(&SPENDER, 20, None);
    });
    result.assert_success();
    result.assert_event_count(4);
    result.assert_raw_event(0, |raw| {
        let event =
            AllowanceResetEvent::try_from(EmittedEvent::from(raw.raw()))
                .unwrap();
        assert_eq!((event.removed, event.until.as_blocks()), (0, ledger + 10));
    });
    result.assert_raw_event(2, |raw| {
        let event =
            AllowanceDeleteEvent::try_from(EmittedEvent::from(raw.raw()))
                .unwrap();
        assert_eq!(event.removed, 30);
    });
    for (index, amount) in [(1, 30), (3, 20)] {
        result.assert_raw_event(index, |raw| {
            let event =
                AllowanceChangeEvent::try_from(EmittedEvent::from(raw.raw()))
                    .unwrap();
            assert_eq!(event.difference, amount);
        });
    }
}
