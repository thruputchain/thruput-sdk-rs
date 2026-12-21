//! Tests of in-place code replacement and code-hash lookup, against the
//! behaviour documented on `replace_current_contract`, `get_contract_hash`
//! and `get_current_contract_hash`. `native.rs` and `rv32.rs` run each one.
#![allow(dead_code)]

use code_replacement::*;
use std::panic::UnwindSafe;
use thruput_erc20_if::ERC20Client;
use thruput_sdk::sys::SyscallErrorCode;
use thruput_sdk::types::genesis_addresses::{
    ADDRESS_GENESIS_ROOT, ADDRESS_NATIVE_TOKEN,
};
use thruput_sdk::*;

/// Declares a `#[test]` running each named body here with `$setup`.
macro_rules! code_replacement_tests {
    ($setup:path) => {
        code_replacement_tests!(
            $setup;
            deployments_are_visible_in_their_transaction_and_from_the_next_block,
            replacement_applies_to_later_calls_in_its_transaction,
            the_requesting_call_cannot_be_reentered,
            state_carries_over_to_the_new_code,
            the_last_request_in_a_transaction_supersedes_earlier_ones,
            requests_from_different_transactions_in_a_block_conflict,
            requests_do_not_conflict_with_other_operations,
            requests_that_do_not_commit_have_no_effect,
            unavailable_code_is_rejected_as_deploy_contract_rejects_it
        );
    };
    ($setup:path; $($name:ident),*) => {
        $(
            #[test]
            #[ignore = "requires executor support for code replacement"]
            fn $name() {
                common::$name($setup)
            }
        )*
    };
}

fn deployer() -> ContractAddress {
    ContractAddress::named("deployer")
}

fn nobody() -> ContractAddress {
    ContractAddress::named("nobody")
}

fn deploy(
    env: &TestEnvironmentHandle,
    nonce: u8,
    code: SHA256Hash,
) -> ContractAddress {
    env.transact(|tx| {
        tx.call(&deployer())
            .run(move || deploy_contract(&SHA256Hash::new([nonce; 32]), &code))
    })
    .assert_return_as()
}

/// A test environment and the code hashes of `code_replacement` and its
/// variants `_b` and `_c`, available for deployment.
pub type Setup = fn() -> (TestEnvironmentHandle, [SHA256Hash; 3]);

/// Probes `p` and `q`, both deployed with code `a`. Codes `b` and `c` are the
/// same probe with distinct hashes; `variant()` reports 1, 2 and 3.
struct Fx {
    env: TestEnvironmentHandle,
    p: ContractAddress,
    q: ContractAddress,
    a: SHA256Hash,
    b: SHA256Hash,
    c: SHA256Hash,
}

impl Fx {
    /// Deploy `q`, then `p` in the next block, which stays open.
    fn deploy(setup: Setup) -> Self {
        let (env, [a, b, c]) = setup();
        assert!(a != b && b != c && a != c);
        env.advance_block();
        let q = deploy(&env, 2, a);
        env.advance_block();
        let p = deploy(&env, 1, a);
        Self { env, p, q, a, b, c }
    }

    fn new(setup: Setup) -> Self {
        let f = Self::deploy(setup);
        f.env.advance_block();
        f
    }

    fn advance(&self) {
        self.env.advance_block();
    }

    fn balance(&self, of: ContractAddress) -> i128 {
        self.env
            .transact(|tx| {
                tx.call(&nobody()).run(move || {
                    ERC20Client::new(&ADDRESS_NATIVE_TOKEN).get_balance_of(&of)
                })
            })
            .assert_return_as()
    }

    fn mint(&self, to: ContractAddress, amount: i128) {
        self.env
            .transact(|tx| {
                tx.call(&ADDRESS_GENESIS_ROOT).run(move || {
                    ERC20Client::new(&ADDRESS_NATIVE_TOKEN).mint(&to, amount)
                })
            })
            .assert_success();
    }

    fn call<T: WriteXDR>(
        &self,
        probe: ContractAddress,
        f: impl FnOnce(ReplacementProbeClient) -> T + UnwindSafe,
    ) -> TransactResult {
        self.env.transact(|tx| {
            tx.call(&nobody())
                .run(move || f(ReplacementProbeClient::new(&probe)))
        })
    }

    /// Several calls in one transaction from `nobody`.
    fn within<T>(&self, f: impl FnOnce() -> T + UnwindSafe) -> T
    where
        T: WriteXDR + ReadXDROwned,
    {
        self.env
            .transact(|tx| tx.call(&nobody()).run(f))
            .assert_return_as()
    }

    /// Execute successfully, then try to commit in the open block.
    fn reserve<T: WriteXDR>(
        &self,
        probe: ContractAddress,
        f: impl FnOnce(ReplacementProbeClient) -> T + UnwindSafe,
    ) -> TryCommitResult {
        self.env.transact_manual(|tx| {
            tx.call(&nobody())
                .run(move || f(ReplacementProbeClient::new(&probe)))
                .assert_success();
            tx.try_commit_transaction()
        })
    }

    fn hash(&self, probe: ContractAddress) -> SHA256Hash {
        self.call(probe, |p| p.current_hash()).assert_return_as()
    }

    fn variant(&self, probe: ContractAddress) -> u32 {
        self.call(probe, |p| p.variant()).assert_return_as()
    }

    /// The hash of `of` as another probe sees it.
    fn hash_of(&self, of: ContractAddress) -> Option<SHA256Hash> {
        let observer = if of == self.p { self.q } else { self.p };
        self.call(observer, move |p| p.hash_of(of))
            .assert_return_as()
    }
}

fn committed(r: TryCommitResult) {
    assert!(matches!(r, TryCommitResult::Ok), "{r:?}");
}

fn excluded(r: TryCommitResult) {
    assert!(
        matches!(r, TryCommitResult::TxNonDeterministicError(_)),
        "{r:?}"
    );
}

pub fn deployments_are_visible_in_their_transaction_and_from_the_next_block(
    setup: Setup,
) {
    let f = Fx::deploy(setup);
    let (p, q, a) = (f.p, f.q, f.a);
    // Other transactions in the deploying block do not see `p`.
    assert_eq!(f.hash_of(p), None);
    // In its deploying transaction, a new contract knows its code, and so do
    // other contracts.
    let r = f.env.transact(|tx| {
        tx.call(&deployer()).run(move || {
            let probe = deploy_contract(&SHA256Hash::new([3; 32]), &a);
            (
                ReplacementProbeClient::new(&probe).current_hash(),
                ReplacementProbeClient::new(&q).hash_of(probe),
            )
        })
    });
    assert_eq!(
        r.assert_return_as::<(SHA256Hash, Option<SHA256Hash>)>(),
        (a, Some(a))
    );
    f.advance();
    assert_eq!(f.hash(p), f.a);
    assert_eq!(f.hash_of(p), Some(f.a));
    assert_eq!(f.hash_of(f.q), Some(f.a));
    // An address with nothing deployed.
    assert_eq!(f.hash_of(nobody()), None);
}

pub fn replacement_applies_to_later_calls_in_its_transaction(setup: Setup) {
    let f = Fx::new(setup);
    let (p, q, a, b) = (f.p, f.q, f.a, f.b);
    let seen = f.within(move || {
        // The requesting call finishes in the code it started with.
        let during = ReplacementProbeClient::new(&p).replace(b);
        // Later calls run the new code.
        let after = ReplacementProbeClient::new(&p).current_hash();
        let variant = ReplacementProbeClient::new(&p).variant();
        let observed = ReplacementProbeClient::new(&q).hash_of(p);
        (during, after, variant, observed)
    });
    assert_eq!(seen, (a, b, 2, Some(b)));
    // Other transactions in the block keep the old code.
    assert_eq!(f.hash(p), f.a);
    assert_eq!(f.hash_of(p), Some(f.a));
    assert_eq!(f.variant(p), 1);
    f.advance();
    assert_eq!(f.hash(p), f.b);
    assert_eq!(f.hash_of(p), Some(f.b));
    assert_eq!(f.variant(p), 2);
    // The replaced contract still runs, keeps its address, and the request
    // applies once.
    f.call(p, |p| p.touch()).assert_success();
    f.advance();
    assert_eq!(f.hash(p), f.b);
    // Another contract with the old code is unaffected.
    assert_eq!(f.hash(f.q), f.a);
}

pub fn the_requesting_call_cannot_be_reentered(setup: Setup) {
    // Thruput refuses re-entrance, so no call runs the new code at an
    // address while the old code's call there is open, although
    // `get_contract_hash` already reports the new code.
    let f = Fx::new(setup);
    let (p, q, b) = (f.p, f.q, f.b);
    let r = f.call(p, move |p| p.replace_then_reenter(b, q));
    assert_eq!(
        r.assert_return_as::<(bool, SHA256Hash, Option<SHA256Hash>)>(),
        (false, f.a, Some(f.b))
    );
    f.advance();
    assert_eq!(f.hash(p), f.b);
}

pub fn state_carries_over_to_the_new_code(setup: Setup) {
    let f = Fx::new(setup);
    let (p, b) = (f.p, f.b);
    f.mint(p, 100);
    f.call(p, |p| p.save(7)).assert_success();
    f.advance();

    // In the replacing transaction, the new code reads what the old code
    // wrote there, and holds and can spend the same balance.
    let seen = f.within(move || {
        let p = ReplacementProbeClient::new(&p);
        p.save(8);
        p.replace(b);
        let seen = (p.variant(), p.saved());
        p.send(nobody(), 40);
        seen
    });
    assert_eq!(seen, (2, Some(8)));
    // A write by the old code in another transaction of the replacement
    // block also carries over.
    committed(f.reserve(p, |p| p.save(9)));
    f.advance();

    // Same address, storage and native balance; only the code changed.
    assert_eq!(f.variant(p), 2);
    assert_eq!(
        f.call(p, |p| p.saved()).assert_return_as::<Option<u32>>(),
        Some(9)
    );
    assert_eq!(f.balance(p), 60);
    assert_eq!(f.balance(nobody()), 40);
}

pub fn the_last_request_in_a_transaction_supersedes_earlier_ones(
    setup: Setup,
) {
    let f = Fx::new(setup);
    let (p, b, c) = (f.p, f.b, f.c);
    let after = f.within(move || {
        ReplacementProbeClient::new(&p).replace_twice(b, c);
        ReplacementProbeClient::new(&p).variant()
    });
    assert_eq!(after, 3);
    f.advance();
    assert_eq!(f.hash(p), f.c);
    assert_eq!(f.variant(p), 3);
}

pub fn requests_from_different_transactions_in_a_block_conflict(setup: Setup) {
    let f = Fx::new(setup);
    let (p, b, c) = (f.p, f.b, f.c);
    committed(f.reserve(p, move |p| p.replace(b)));
    excluded(f.reserve(p, move |p| p.replace(c)));
    f.advance();
    assert_eq!(f.hash(p), f.b);
    // A later block can request again.
    f.call(p, move |p| p.replace(c)).assert_success();
    f.advance();
    assert_eq!(f.hash(p), f.c);
}

pub fn requests_do_not_conflict_with_other_operations(setup: Setup) {
    let f = Fx::new(setup);
    let (p, b, c) = (f.p, f.b, f.c);
    committed(f.reserve(p, |p| p.touch()));
    committed(f.reserve(p, move |p| p.replace(b)));
    committed(f.reserve(p, |p| p.touch()));
    f.advance();
    assert_eq!(f.hash(p), f.b);
    committed(f.reserve(p, move |p| p.replace(c)));
    committed(f.reserve(p, |p| p.touch()));
    f.advance();
    assert_eq!(f.hash(p), f.c);
}

pub fn requests_that_do_not_commit_have_no_effect(setup: Setup) {
    let f = Fx::new(setup);
    let (p, q, a, b, c) = (f.p, f.q, f.a, f.b, f.c);
    // The requesting transaction aborts.
    assert_eq!(
        f.call(p, move |p| p.replace_then_throw(b))
            .assert_abort_as::<ProbeError>(),
        ProbeError::Thrown
    );
    // The requesting call aborts, but its caller catches that and commits.
    // Later calls in that transaction keep the old code.
    let (caught, after) = f.within(move || {
        let caught =
            ReplacementProbeClient::new(&p).replace_in_caught_call(q, c);
        (caught, ReplacementProbeClient::new(&q).current_hash())
    });
    assert!(caught);
    assert_eq!(after, a);
    // The requesting transaction executes but is excluded at commit.
    committed(f.reserve(q, move |q| q.replace(b)));
    excluded(f.reserve(q, move |q| q.replace(c)));
    f.advance();
    assert_eq!(f.hash(p), f.a);
    assert_eq!(f.hash(q), f.b);
}

pub fn unavailable_code_is_rejected_as_deploy_contract_rejects_it(
    setup: Setup,
) {
    let f = Fx::new(setup);
    let p = f.p;
    let unknown = SHA256Hash::new([0xee; 32]);
    let deploy = f
        .env
        .transact(|tx| {
            tx.call(&deployer()).run(move || {
                deploy_contract(&SHA256Hash::new([4; 32]), &unknown)
            })
        })
        .assert_abort_as::<LibraryExn>();
    let replace = f
        .call(p, move |p| p.replace(unknown))
        .assert_abort_as::<LibraryExn>();
    for e in [deploy, replace] {
        assert!(
            e.as_syscall_exn().is_some_and(|s| {
                s.has_code(
                    SyscallErrorCode::kSyscallErrorCodeInvalidSyscallInput,
                )
            }),
            "{e:?}"
        );
    }
    f.advance();
    assert_eq!(f.hash(p), f.a);
}
