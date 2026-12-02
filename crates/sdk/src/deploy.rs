//! System functions: Contract deployment
//!
//! [`CodeHash::deploy`] is the typed form: it takes a [`DeployNonce`] and
//! returns an [`Address`](crate::Address). The free functions here take and
//! return the untyped hashes and address.

mod typed;

pub use typed::{CodeHash, DeployNonce};

use crate::re_throw::OrSyscallThrow;
use crate::sys::{self, SyscallNo};
use crate::types::{ContractAddress, SHA256Hash};
use core::mem::MaybeUninit;

/// The address [`deploy_contract`] gives for `nonce` and `contract_hash` when
/// the current contract calls it. Untyped form of
/// [`CodeHash::deploy_address`].
pub fn get_deploy_address(
    nonce: &SHA256Hash,
    contract_hash: &SHA256Hash,
) -> ContractAddress {
    let mut out_addr: MaybeUninit<ContractAddress> =
        MaybeUninit::<ContractAddress>::uninit();

    sys::uninit_GetDeployAddress(None, nonce, contract_hash, &mut out_addr)
        .or_syscall_throw(SyscallNo::kGetDeployAddress);

    unsafe { out_addr.assume_init() }
}

/// The address [`deploy_contract`] gives for `nonce` and `contract_hash` when
/// `other_address` calls it. Untyped form of
/// [`CodeHash::deploy_address_for`].
pub fn get_deploy_address_for_other(
    other_address: &ContractAddress,
    nonce: &SHA256Hash,
    contract_hash: &SHA256Hash,
) -> ContractAddress {
    let mut out_addr: MaybeUninit<ContractAddress> =
        MaybeUninit::<ContractAddress>::uninit();

    sys::uninit_GetDeployAddress(
        Some(other_address),
        nonce,
        contract_hash,
        &mut out_addr,
    )
    .or_syscall_throw(SyscallNo::kGetDeployAddress);

    unsafe { out_addr.assume_init() }
}

/// Deploy the contract with code `contract_hash` from the current contract.
/// Untyped form of [`CodeHash::deploy`].
///
/// Both arguments are a `&SHA256Hash`, so the compiler does not catch them
/// swapped. Prefer the typed form.
pub fn deploy_contract(
    nonce: &SHA256Hash,
    contract_hash: &SHA256Hash,
) -> ContractAddress {
    let mut out_addr: MaybeUninit<ContractAddress> =
        MaybeUninit::<ContractAddress>::uninit();

    sys::uninit_DeployContract(nonce, contract_hash, &mut out_addr)
        .or_syscall_throw(SyscallNo::kDeployContract);

    unsafe { out_addr.assume_init() }
}

/// Replace the contract at the current address.
///
/// This replaces the code at the current address with the contract whose
/// hash is `contract_hash`. The replacement behaves like a storage write by
/// the current contract:
///
/// - Calls that enter the address later in the same transaction run the new
///   code. The requesting call itself finishes in the code it started with,
///   and so does [`get_current_contract_hash`] in it. Thruput refuses
///   re-entrance, so no call can enter the address while the requesting call
///   is open.
/// - Other transactions in the current block run the code in the committed
///   snapshot. Every transaction in later blocks runs the new code.
/// - The last replacement request in a transaction supersedes any previous
///   ones.
/// - A request made in a call that aborts is discarded, even if a caller
///   catches the abort, and so is every request of a transaction that does
///   not commit.
/// - Replacement requests made by different transactions in the same block
///   conflict with each other, but not with other contract operations.
///
/// Only the code changes. The contract keeps its address, its storage
/// (including writes made by the old code) and its native-token balance.
/// State that other contracts keep about the address, such as token
/// allowances, is unaffected.
///
/// Like [`deploy_contract`], this throws a
/// [`LibraryExn::Syscall`](crate::exn::LibraryExn::Syscall) exception with
/// [`kSyscallErrorCodeInvalidSyscallInput`] when the contract with that hash
/// is not available: it must already exist on chain or be provided in the
/// transaction's `contracts_to_deploy` field.
///
/// [`kSyscallErrorCodeInvalidSyscallInput`]: crate::sys::SyscallErrorCode::kSyscallErrorCodeInvalidSyscallInput
pub fn replace_current_contract(contract_hash: &SHA256Hash) {
    let _ = contract_hash;
    todo!()
}

/// Get the hash of the contract that a call to `address` would run.
///
/// Like a storage read, this sees the current transaction's own effects on
/// the committed snapshot: a contract deployed earlier in the transaction,
/// and the last replacement of `address` requested in it, including one by a
/// call that is still open. Returns `None` when nothing is deployed there.
pub fn get_contract_hash(address: &ContractAddress) -> Option<SHA256Hash> {
    let _ = address;
    todo!()
}

/// Get the hash of the code running in the current call.
///
/// This is available in every call, including in the transaction that
/// deploys the current contract. It differs from [`get_contract_hash`] of
/// the current address only after the current call has requested a
/// replacement with [`replace_current_contract`].
pub fn get_current_contract_hash() -> SHA256Hash {
    todo!()
}
