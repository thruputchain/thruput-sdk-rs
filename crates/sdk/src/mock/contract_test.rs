//! Test sugar over the fluent mock-execution API.
//!
//! The canonical test pattern is:
//! ```rust,ignore
//! let env = TestEnvironment::no_cost();
//! let result = env.transact(|tx| tx.call(&addr).run(|| { /* contract code */ }));
//! result.assert_success();
//! ```
//! `contract_test!` and `client_test` are thin sugar over that pattern.

use crate::call::RawCallError;
use crate::exn::FaultInfo;
use crate::exn::RawException;
use crate::types::transaction::InvocationFrameOutput::*;
use crate::*;
use std::panic::UnwindSafe;
use std::vec::Vec;

/// Decode a `TransactResult`'s root-frame outcome into the same
/// `Result<T, RawCallError>` shape that contract clients produce.
/// Use this when a test asserts on typed exceptions/selectors rather
/// than raw buffers.
///
/// The success path requires a committed transaction (panics on commit
/// failure); Abort/Fault decode frame-only.
pub fn into_root_call_result<T>(
    result: &TransactResult,
) -> Result<T, RawCallError>
where
    T: ReadXDROwned + ReceiveAuthHandles,
{
    match result.frame().output() {
        Return { return_buffer } => {
            // A successful frame whose commit failed must not decode to Ok —
            // mirror the legacy wrappers, which panicked on commit failure.
            match result.exec_result() {
                &ExecResult::ExecResultOK => {}
                r => panic!("Transaction failed: {:?}", r),
            }
            // No returned auth handles: the root frame has no caller to hand
            // them back to.
            crate::call::contract_call_decode::<T>(
                return_buffer.as_slice(),
                [],
            )
            .map_err(crate::call::widen_uninhabited_exn)
        }
        // Kept raw, not typed-decoded: callers assert on the selector and
        // payload of whatever came back.
        Abort { abort_buffer } => {
            match RawException::from_abort_buf(abort_buffer.as_slice()) {
                Ok(exn) => Err(RawCallError::Exception(exn)),
                Err(e) => Err(RawCallError::UnparseableAbort(
                    FaultString::from_display(e),
                )),
            }
        }
        // Whatever the harness recorded for this frame's own panic. There
        // is no record when the frame faulted without an ordinary panic to
        // catch — a syscall that runs out of gas unwinds an `InvokeError`
        // instead, which carries no message — or when the fault came from a
        // called contract (see `TransactResult::fault_panic`). Both read
        // back as `"<fault>"`.
        Fault => Err(RawCallError::Fault(
            result
                .fault_panic()
                .map(FaultInfo::from)
                .unwrap_or_default(),
        )),
        other => {
            panic!("unsupported InvocationFrameOutput variant: {:?}", other)
        }
    }
}

/// Run some code in the test environment, as a single auto-committed
/// transaction at a deterministic per-test address.
///
#[macro_export]
macro_rules! contract_test {
    ($name:ident $test_body:tt) => {
        #[test]
        fn $name() {
            let env = $crate::TestEnvironment::no_cost();
            env.transact(|tx| {
                let addr = <$crate::ContractAddress as $crate::Named>::named(
                    stringify!($name),
                );
                tx.call(&addr).run(|| $test_body)
            })
            .assert_success();
        }
    };
}

pub trait TestRegisterFn: Fn(&TestEnvironmentHandle) -> MockContract {}

impl<T> TestRegisterFn for T where T: Fn(&TestEnvironmentHandle) -> MockContract
{}

pub fn client_test<R, F, C>(register: R, run_test: F)
where
    R: TestRegisterFn,
    F: FnOnce(&C) + UnwindSafe,
    C: crate::call::ContractClient,
{
    static CLIENT_TEST_NONCE: DeployNonce =
        DeployNonce::new(SHA256Hash::new(hash_to_array!("CLIENT_TEST_NONCE")));

    let env = TestEnvironment::no_cost();
    let code = ContractHash::<C>::of_mock(&register(&env));

    env.transact(|tx| {
        let caller = <ContractAddress as Named>::named("client_test");
        tx.call(&caller).run(move || {
            // Deploy the contract under test and hand the caller a client.
            let client = C::at(&code.deploy(&CLIENT_TEST_NONCE));
            run_test(&client);
        })
    })
    .assert_success();
}

pub fn load_rv32_contract<P>(path: P) -> Contract
where
    P: AsRef<std::path::Path>,
{
    use crate::contract::ContractBlob;

    let raw_rv32 = std::fs::read(path.as_ref()).unwrap_or_else(|e| {
        panic!(
            "{}: couldn't load rv32 contract: {}",
            path.as_ref().to_str().unwrap_or("?"),
            e
        )
    });

    let contract: ContractBlob = ContractBlob {
        data: BytesM(raw_rv32),
    };

    Contract::kRv32 {
        rv32_contract: contract,
    }
}

pub fn deploy_address(
    deployer_address: &ContractAddress,
    nonce: &SHA256Hash,
    contract_hash: &SHA256Hash,
) -> ContractAddress {
    use sha2::{Digest, Sha256};
    use thruput_xdr::contract::ContractDeploymentHashPreimage;

    let preimage = ContractDeploymentHashPreimage {
        deployer_address: *deployer_address,
        nonce: *nonce,
        contract_hash: *contract_hash,
    };
    let preimage: Vec<u8> = xdrs::txs::encode(&preimage).unwrap();

    let mut hasher = Sha256::new();
    hasher.update(preimage.as_slice());

    let mut addr = [1u8; 32];
    hasher.finalize_into((&mut addr).into());

    addr.into()
}

#[cfg(test)]
mod tests {
    use super::load_rv32_contract;
    use std::format;
    use std::fs;

    #[test]
    fn load_rv32_contract_wraps_artifact_bytes() {
        let bytes = b"fake-rv32-artifact";
        let path = std::env::temp_dir().join(format!(
            "thruput-sdk-load-rv32-contract-{}.rv32a",
            std::process::id()
        ));
        fs::write(&path, bytes).unwrap();

        let contract = load_rv32_contract(&path);

        fs::remove_file(&path).unwrap();
        match contract {
            thruput_xdr::contract::Contract::kRv32 { rv32_contract } => {
                assert_eq!(rv32_contract.data.0, bytes);
            }
            other => panic!("expected rv32 contract, got {other:?}"),
        }
    }
}
