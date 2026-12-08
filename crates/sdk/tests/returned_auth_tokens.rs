//! Auth tokens a child returns join the caller under consecutive new ids,
//! which `GetReturnedBuffer` reports as a `(start, count)` range.

#![allow(unexpected_cfgs)]

use thruput_sdk::contract::ContractEntrypointID;
use thruput_sdk::mintable::AuthTokenPreimage;
use thruput_sdk::signer::{AnyOf, Opaque, Signed};
use thruput_sdk::{ContractAddress, TestEnvironment, contract_type};

/// A call result that carries the tokens the call minted. `Opaque` and
/// `AnyOf` have no value encoding, so the type cannot be mintable, but it is
/// still a contract type: it encodes, and carries its tokens' handles.
#[contract_type(mint = false)]
pub struct Receipt {
    pub amount: u64,
    pub grant: Signed<Opaque>,
    pub outcome: Outcome,
}

/// The enum counterpart: a variant field holds a `Signed<AnyOf<..>>`.
#[contract_type(mint = false)]
pub enum Outcome {
    Declined = 0,
    Granted(Signed<AnyOf<(u64, u32)>>) = 1,
}

/// A child returns two distinct tokens. The caller already holds a token, so
/// the returned range starts above 0, and decoding from it must hand each
/// `Signed` return the token the child put in that position.
#[test]
fn returned_auth_tokens_arrive_as_a_range_in_child_order() {
    const CHILD_ADDR: ContractAddress = ContractAddress::new([0x71; 32]);
    const PARENT_ADDR: ContractAddress = ContractAddress::new([0x72; 32]);
    let entrypoint = ContractEntrypointID::from_u64(0x0CA1_1DA7_A000_0003);

    let mint = |consumer: ContractAddress, data: u64| {
        thruput_sdk::signer::mint_auth_token::<u64>(
            thruput_sdk::block::get_block_height(),
            AuthTokenPreimage { consumer, data },
        )
    };

    let env = TestEnvironment::no_cost();
    let mock = env.register_mock(|c| {
        c.register_method(entrypoint, move || {
            let returned = (mint(PARENT_ADDR, 11), mint(PARENT_ADDR, 22));
            thruput_sdk::internal::contract_return_encoded(&returned)
        });
    });
    mock.deploy_contract_to(&CHILD_ADDR);

    env.transact(|tx| {
        tx.call(&PARENT_ADDR).run(move || {
            // Takes the caller's id 0, so the returned tokens take 1 and 2.
            let held = mint(PARENT_ADDR, 7);

            let (first, second): (Signed<u64>, Signed<u64>) =
                thruput_sdk::call::try_call_raw_with(
                    &CHILD_ADDR,
                    entrypoint,
                    u64::MAX,
                    &(),
                    0,
                    |exn| panic!("child aborted: {exn:?}"),
                )
                .expect("call returning two tokens must succeed");
            assert_eq!((first.handle(), second.handle()), (1, 2));
            assert_eq!(first.consume(), (11, CHILD_ADDR));
            assert_eq!(second.consume(), (22, CHILD_ADDR));
            assert_eq!(held.consume(), (7, PARENT_ADDR));
        })
    })
    .assert_success();
}

/// A child returns a contract type whose fields hold a `Signed<Opaque>` and,
/// in an enum variant, a `Signed<AnyOf<..>>`. The caller receives both tokens
/// through the receipt's fields, and can spend each one.
#[test]
fn returned_tokens_arrive_in_an_unmintable_contract_type() {
    const CHILD_ADDR: ContractAddress = ContractAddress::new([0x73; 32]);
    const PARENT_ADDR: ContractAddress = ContractAddress::new([0x74; 32]);
    let entrypoint = ContractEntrypointID::from_u64(0x0CA1_1DA7_A000_0004);

    let mint = |data: u64| {
        thruput_sdk::signer::mint_auth_token::<u64>(
            thruput_sdk::block::get_block_height(),
            AuthTokenPreimage {
                consumer: PARENT_ADDR,
                data,
            },
        )
    };

    let env = TestEnvironment::no_cost();
    let mock = env.register_mock(|c| {
        c.register_method(entrypoint, move || {
            let receipt = Receipt {
                amount: 5,
                grant: mint(11).into_opaque(),
                outcome: Outcome::Granted(mint(22).into_any_of()),
            };
            thruput_sdk::internal::contract_return_encoded(&receipt)
        });
    });
    mock.deploy_contract_to(&CHILD_ADDR);

    env.transact(|tx| {
        tx.call(&PARENT_ADDR).run(move || {
            let receipt: Receipt = thruput_sdk::call::try_call_raw_with(
                &CHILD_ADDR,
                entrypoint,
                u64::MAX,
                &(),
                0,
                |exn| panic!("child aborted: {exn:?}"),
            )
            .expect("call returning a receipt must succeed");
            assert_eq!(receipt.amount, 5);
            let Outcome::Granted(either) = receipt.outcome else {
                panic!("the child granted");
            };
            assert_eq!((receipt.grant.handle(), either.handle()), (0, 1));
            let grant: Signed<u64> = receipt.grant.assume();
            assert_eq!(grant.consume(), (11, CHILD_ADDR));
            assert_eq!(either.narrow::<u64, _>().consume(), (22, CHILD_ADDR));
        })
    })
    .assert_success();
}
