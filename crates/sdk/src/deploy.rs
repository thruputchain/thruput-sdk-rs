//! System functions: Contract deployment
//!
//! [`CodeHash::deploy`] is the typed form: it takes a [`DeployNonce`] and
//! returns an [`Address`](crate::Address). The free functions here take and
//! return the untyped hashes and address.

mod typed;

pub use typed::{CodeHash, DeployNonce};

use crate::exn::{LibraryExn, library_throw};
use crate::get_current_address;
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
/// This replaces the currently-running contract with the contract whose hash
/// is `contract_hash`, effective in the next block. (As it does not affect
/// what code runs in the current block, it also does not change the result of
/// `get_current_contract_hash`.) The last replacement request in a particular
/// transaction supersedes any previous ones.
///
/// Only the code changes. The contract keeps its address, its storage
/// (including writes made by the old code in the replacement's block) and its
/// native-token balance. State that other contracts keep about the address,
/// such as token allowances, is unaffected.
///
/// The request takes effect only if the calling transaction commits and is
/// included in the current block. Replacement requests made by different
/// transactions in the same block conflict with each other, but not with other
/// contract operations.
///
/// Like [`deploy_contract`], this throws a [`LibraryExn::Syscall`] exception
/// with [`kSyscallErrorCodeInvalidSyscallInput`] when the contract with that
/// hash is not available: it must already exist on chain or be provided in
/// the transaction's `contracts_to_deploy` field.
///
/// [`kSyscallErrorCodeInvalidSyscallInput`]: crate::sys::SyscallErrorCode::kSyscallErrorCodeInvalidSyscallInput
pub fn replace_current_contract(contract_hash: &SHA256Hash) {
    let _ = contract_hash;
    todo!()
}

/// Get the hash of the contract deployed at a given address.
///
/// Returns the contract hash deployed at `address` in the committed snapshot,
/// or `None` when nothing is deployed there.
pub fn get_contract_hash(address: &ContractAddress) -> Option<SHA256Hash> {
    let _ = address;
    todo!()
}

/// Get the hash of the contract deployed at the current address.
///
/// Returns the current contract's own hash.
///
/// Like [`get_contract_hash`], this reads the committed snapshot. In the
/// transaction that deploys the current contract, such as one that deploys and
/// initializes it, the snapshot does not yet contain it, so this throws
/// [`LibraryExn::CurrentContractNotCommitted`].
#[cfg_attr(not(target_arch = "riscv32"), track_caller)]
pub fn get_current_contract_hash() -> SHA256Hash {
    match get_contract_hash(&get_current_address()) {
        Some(hash) => hash,
        None => library_throw(LibraryExn::CurrentContractNotCommitted),
    }
}
