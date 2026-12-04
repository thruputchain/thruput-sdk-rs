//! System functions: Contract deployment
//!
//! [`ContractHash::deploy`] is the typed form: it takes a [`DeployNonce`] and
//! returns an [`Address`](crate::Address). The free functions here take and
//! return the untyped hashes and address.

mod typed;

pub use typed::{ContractHash, DeployNonce};

use crate::exn::syscall_throw;
use crate::re_throw::OrSyscallThrow;
use crate::sys::{self, SyscallNo};
use crate::types::{ContractAddress, SHA256Hash};
use core::mem::MaybeUninit;

/// The address [`deploy_contract`] gives for `nonce` and `contract_hash` when
/// the current contract calls it. Untyped form of
/// [`ContractHash::deploy_address`].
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
/// [`ContractHash::deploy_address_for`].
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
/// Untyped form of [`ContractHash::current`].
///
/// Throws a `LibraryExn::Syscall` if nothing is deployed at the current
/// address, which happens only where the default wallet or a native test's
/// `run` closure runs.
pub fn get_contract_hash() -> SHA256Hash {
    let mut out_hash: MaybeUninit<SHA256Hash> = MaybeUninit::uninit();

    sys::uninit_GetContractHash(None, &mut out_hash)
        .or_syscall_throw(SyscallNo::kGetContractHash);

    unsafe { out_hash.assume_init() }
}

/// The contract hash of the contract deployed at `address`, or `None` if
/// nothing is deployed there. Untyped form of
/// [`Address::contract_hash`](crate::Address::contract_hash).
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
/// Untyped form of [`ContractHash::deploy`].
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
