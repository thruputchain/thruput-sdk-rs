//! Reads of storage that may be missing: `get_or_none`, `get_or`,
//! `get_or_default`, `get_or_throw`, `exists`, `set_new` and `take` on
//! `Value`, and `get`, `get_or_none` and `exists` on `NNInt`.

#![allow(unexpected_cfgs)]

mod common;
use common::*;

use thruput_sdk::storage::*;
use thruput_sdk::sys::{SyscallErrorCode, SyscallNo};
use thruput_sdk::*;

const ADDR: ContractAddress = ContractAddress::new([7u8; 32]);

#[contract_exception]
pub enum TestError {
    Missing = 1,
    Present = 2,
}

fn run(f: impl FnOnce() + std::panic::UnwindSafe) -> TransactResult {
    TestEnvironment::no_cost().transact(|tx| tx.call(&ADDR).run(f))
}

/// The `LibraryExn` the root frame threw.
fn library_exn(result: &TransactResult) -> exn::LibraryExn {
    use thruput_sdk::call::RawCallError;
    use thruput_sdk::exn::Exn;
    match into_root_call_result::<()>(result) {
        Err(RawCallError::Exception(e))
            if e.selector() == exn::LibraryExn::SELECTOR =>
        {
            decode_library_exn(e.payload())
        }
        other => panic!("expected a LibraryExn, got {other:?}"),
    }
}

/// A `Value<u32>` whose key holds bytes that do not decode as `u32`.
fn undecodable() -> Value<u32> {
    let keypath = Keypath::default();
    bytestring_set(&keypath.generate_key(), &[0u8; 900]);
    keypath.into()
}

/// A `Value<u32>` whose key holds an `NNInt`.
fn wrong_type() -> Value<u32> {
    let keypath = Keypath::default();
    let mut n: NNInt = keypath.clone().into();
    n.set(1);
    keypath.into()
}

contract_test!(test_value_missing_reads {
    let mut val: Value<u32> = Keypath::default().into();

    assert!(!val.exists());
    assert_eq!(val.get_or_none(), None);
    assert_eq!(val.get_or(5), 5);
    assert_eq!(val.get_or_default(), 0);

    val.set(&9);
    assert!(val.exists());
    assert_eq!(val.get_or_none(), Some(9));
    assert_eq!(val.get_or(5), 9);
    assert_eq!(val.get_or_default(), 9);
    assert_eq!(val.get_or_throw(TestError::Missing), 9);

    val.delete();
    assert!(!val.exists());
    assert_eq!(val.get_or(5), 5);
});

#[test]
fn get_or_throw_throws_the_given_exception() {
    let result = run(|| {
        let val: Value<u32> = Keypath::default().into();
        let _ = val.get_or_throw(TestError::Missing);
    });
    assert_eq!(result.assert_abort_as::<TestError>(), TestError::Missing);
}

// A default stands in for a missing key only. An undecodable value aborts
// instead of reading as the default, unlike `try_get().unwrap_or(..)`.
#[test]
fn get_or_aborts_on_an_undecodable_value() {
    let result = run(|| {
        let _ = undecodable().get_or(5);
    });
    assert_eq!(library_exn(&result), exn::LibraryExn::StorageSerialization);
}

#[test]
fn get_or_throw_rethrows_an_undecodable_value() {
    let result = run(|| {
        let _ = undecodable().get_or_throw(TestError::Missing);
    });
    assert_eq!(library_exn(&result), exn::LibraryExn::StorageSerialization);
}

#[test]
fn exists_aborts_on_another_storage_type() {
    let res = into_root_call_result::<()>(&run(|| {
        let _ = wrong_type().exists();
    }));
    assert_syscall_exception(
        &res,
        SyscallNo::kBytestringGetLen,
        SyscallErrorCode::kSyscallErrorCodeInvalidSyscallInput,
    );
}

contract_test!(test_value_set_new {
    let mut val: Value<u32> = Keypath::default().into();
    val.set_new(&3, TestError::Present);
    assert_eq!(val.get(), 3);
    assert_eq!(val.flags(), StorageFlags::ExclusiveLock);
});

#[test]
fn set_new_throws_when_present() {
    let result = run(|| {
        let mut val: Value<u32> = Keypath::default().into();
        val.set(&3);
        val.set_new(&4, TestError::Present);
    });
    assert_eq!(result.assert_abort_as::<TestError>(), TestError::Present);
}

contract_test!(test_value_take {
    let mut val: Value<u32> = Keypath::default().into();
    assert_eq!(val.take(), None);

    val.set(&8);
    assert_eq!(val.take(), Some(8));
    assert!(!val.exists());
    assert_eq!(val.flags(), StorageFlags::ExclusiveLock);
    assert_eq!(val.take(), None);
});

/// Store `value` at the test key in its own block.
fn seed(env: &TestEnvironmentHandle, value: u32) {
    env.transact(|tx| {
        tx.call(&ADDR).run(move || {
            let mut val: Value<u32> = Keypath::default().into();
            val.set(&value);
        })
    })
    .assert_success();
    env.advance_block();
}

/// Run `f` at the test address and commit, returning the commit result.
fn commit(
    env: &TestEnvironmentHandle,
    f: impl FnOnce() + std::panic::UnwindSafe + 'static,
) -> TryCommitResult {
    env.transact_manual(|tx| {
        tx.call(&ADDR).run(f).assert_success();
        tx.try_commit_transaction()
    })
}

// Two transactions in one block both see the value. Only the first take
// commits.
#[test]
fn second_take_in_a_block_conflicts() {
    let env = TestEnvironment::no_cost();
    seed(&env, 8);
    let take = || {
        let mut val: Value<u32> = Keypath::default().into();
        assert_eq!(val.take(), Some(8));
    };
    assert!(matches!(commit(&env, take), TryCommitResult::Ok));
    assert!(matches!(
        commit(&env, take),
        TryCommitResult::TxNonDeterministicError(_)
    ));
}

// The pattern `take` replaces: two plain deletes of one key both commit.
#[test]
fn second_plain_delete_in_a_block_commits() {
    let env = TestEnvironment::no_cost();
    seed(&env, 8);
    let claim = || {
        let mut val: Value<u32> = Keypath::default().into();
        assert_eq!(val.get_or_none(), Some(8));
        val.delete();
    };
    assert!(matches!(commit(&env, claim), TryCommitResult::Ok));
    assert!(matches!(commit(&env, claim), TryCommitResult::Ok));
}

// Identical plain writes merge. Identical `set_new`s do not.
#[test]
fn second_set_new_in_a_block_conflicts() {
    let env = TestEnvironment::no_cost();
    let init = || {
        let mut val: Value<u32> = Keypath::default().into();
        val.set_new(&3, TestError::Present);
    };
    assert!(matches!(commit(&env, init), TryCommitResult::Ok));
    assert!(matches!(
        commit(&env, init),
        TryCommitResult::TxNonDeterministicError(_)
    ));
}

contract_test!(test_nnint_missing_reads {
    let mut n: NNInt = Keypath::default().into();

    // A missing key reads as zero, as `inc` treats it.
    assert_eq!(n.get(), 0);
    assert_eq!(n.get_or_none(), None);
    assert!(!n.exists());
    assert!(n.try_get().unwrap_err().is_storage_missing());

    n.set(0);
    assert_eq!(n.get(), 0);
    assert_eq!(n.get_or_none(), Some(0));
    assert!(n.exists());

    n.inc(4);
    assert_eq!(n.get(), 4);

    n.delete();
    assert_eq!(n.get(), 0);
    assert!(!n.exists());
});

#[test]
fn nnint_get_aborts_on_another_storage_type() {
    let res = into_root_call_result::<()>(&run(|| {
        let keypath = Keypath::default();
        bytestring_set(&keypath.generate_key(), b"x");
        let n: NNInt = keypath.into();
        let _ = n.get();
    }));
    assert_syscall_exception(
        &res,
        SyscallNo::kNonnegativeIntGet,
        SyscallErrorCode::kSyscallErrorCodeInvalidSyscallInput,
    );
}

// The pattern `set_new` replaces: identical plain writes both commit.
#[test]
fn second_identical_plain_set_in_a_block_commits() {
    let env = TestEnvironment::no_cost();
    let init = || {
        let mut val: Value<u32> = Keypath::default().into();
        assert!(!val.exists());
        val.set(&3);
    };
    assert!(matches!(commit(&env, init), TryCommitResult::Ok));
    assert!(matches!(commit(&env, init), TryCommitResult::Ok));
}
