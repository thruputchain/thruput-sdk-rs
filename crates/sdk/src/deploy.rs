//! System functions: Contract deployment
//!
//! [`CodeHash::deploy`] is the typed form: it takes a [`DeployNonce`] and
//! returns an [`Address`](crate::Address). The free functions here take and
//! return the untyped hashes and address.

mod typed;

pub use typed::{CodeHash, DeployNonce};

use crate::exn::syscall_throw;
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

/// The contract hash of the current contract: `SHA256(XDR(Contract))`, the
/// hash [`deploy_contract`] takes and the one recorded for its address.
/// Untyped form of [`CodeHash::current`].
///
/// This is [`get_contract_hash_at`] of the
/// [current address](crate::get_current_address). A contract always runs
/// where it is deployed, so it has a hash. The one frame without one is a
/// root invocation of an address with nothing deployed, which runs the
/// chain's default wallet, or, in a native test, the closure of a `run`
/// frame as such an address; there this throws a `LibraryExn::Syscall` with
/// `kSyscallErrorCodeStorageKeyNotExist`.
pub fn get_contract_hash() -> SHA256Hash {
    let mut out_hash: MaybeUninit<SHA256Hash> = MaybeUninit::uninit();

    sys::uninit_GetContractHash(None, &mut out_hash)
        .or_syscall_throw(SyscallNo::kGetContractHash);

    unsafe { out_hash.assume_init() }
}

/// The contract hash of the contract deployed at `address`, or `None` if
/// nothing is deployed there. Untyped form of
/// [`Address::code_hash`](crate::Address::code_hash).
///
/// It reads the chain as a storage read does: a deployment earlier in this
/// transaction counts, unless its frame reverted, and one by another
/// transaction does not.
pub fn get_contract_hash_at(address: &ContractAddress) -> Option<SHA256Hash> {
    let mut out_hash: MaybeUninit<SHA256Hash> = MaybeUninit::uninit();

    match sys::uninit_GetContractHash(Some(address), &mut out_hash) {
        Ok(()) => Some(unsafe { out_hash.assume_init() }),
        Err(errno) if errno.is_storage_key_not_exist() => None,
        Err(errno) => syscall_throw(SyscallNo::kGetContractHash, errno),
    }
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
