//! Test sugar over the fluent mock-execution API.
//!
//! The canonical test pattern is:
//! ```rust,ignore
//! let env = TestEnvironment::no_cost();
//! let result = env.transact(|tx| tx.call(&addr).run(|| { /* contract code */ }));
//! result.assert_success();
//! ```
//! `contract_test!` and `client_test` are thin sugar over that pattern.
//! `test_rv32` is the harness for running real rv32 artifacts through the
//! full SignedTransaction path (the only place gas_consumed is observable).

use crate::call::RawCallError;
use crate::exn::FaultInfo;
use crate::exn::RawException;
use crate::types::transaction::InvocationFrameOutput::*;
use crate::*;
use native_exec::rv32_stack_usage::Rv32StackUsage;
use native_exec::transaction_handler::TransactionHandler;
use std::panic::UnwindSafe;
use std::vec::Vec;
use thruput_native_exec as native_exec;
use thruput_xdr::auth_claim::{AuthClaim, AuthClaim_source_address_claim};
use thruput_xdr::contract::ContractEntrypointID;
use thruput_xdr::network_config::{ConfigParam, ConfigParamID};
use thruput_xdr::transaction::{
    Invocation, InvocationFrameStatusCode, SignedTransaction, Transaction,
    Uniquifier,
};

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

mod contract_test_guest {
    use crate::ContractHash;
    use alloc::boxed::Box;
    use core::error::Error;

    /// A test body for [`test_rv32`](super::test_rv32).
    pub trait ContractTest {
        /// The client, or tuple of clients, of the contract under test.
        type Client;

        /// Runs the test. `code` is the code hash of the contract under
        /// test, which is registered and not yet deployed.
        fn run(
            &self,
            code: &ContractHash<Self::Client>,
        ) -> Result<(), Box<dyn Error>>;
    }
}

pub use contract_test_guest::*;

#[derive(Copy, Clone, Debug)]
pub struct Stats {
    pub gas_consumed: u64,
    /// The stack record of the most recent rv32 call the test body made;
    /// `None` if it made none. See [`Rv32StackUsage`].
    pub rv32_stack_usage: Option<Rv32StackUsage>,
}

/// Build a one-shot TransactionHandler that runs `test` as a mock contract
/// method through the full SignedTransaction path. Internal harness for
/// `test_rv32` — everything else uses `env.transact`.
fn guest_test_handler<F>(
    env: &TestEnvironmentHandle,
    test: F,
) -> TransactionHandler
where
    F: Fn() + UnwindSafe + Clone + Send + Sync + 'static,
{
    let mut test_contract = env.add_contract();
    let entrypoint = ContractEntrypointID::from([0; 8]);
    test_contract.register_method(entrypoint, test);
    let _ = env.setup_create_contract(&test_contract.as_contract());

    let invoke_addr: ContractAddress = [0xFF; 32].into();

    env.setup_create_deployment(&invoke_addr, &test_contract.as_contract());

    let default_auth_claim: AuthClaim = AuthClaim::kSourceAddressAuthData {
        source_address_claim: AuthClaim_source_address_claim {
            allowed_keys: 0,
            required_weight: 0,
        },
    };

    // The most gas the network lets one transaction budget: hogd refuses a
    // larger gas_limit before anything runs. A configuration that omits the
    // parameter takes the protocol's 1,000,000,000.
    let gas_limit = match native_exec::network_config::find_config_param(
        &env.get_network_config(),
        ConfigParamID::kConfigParamMaxTxGas,
    ) {
        Some(ConfigParam::kConfigParamMaxTxGas { max_tx_gas }) => *max_tx_gas,
        _ => 1_000_000_000,
    };

    let stx = SignedTransaction {
        signatures: Vec::new().try_into().unwrap(),
        tx: Transaction {
            // hogd refuses a transaction whose expiry is below the executing
            // block's height; it sets no upper bound.
            uniquifier: Uniquifier {
                block_expiry_height: BlockHeight::MAX,
                nonce: 0,
            },
            auth_claim: default_auth_claim,
            invocation: Invocation {
                invoked_address: invoke_addr,
                entrypoint,
                gas_limit,
                calldata: [].try_into().unwrap(),
            },
            contracts_to_deploy: Vec::new().try_into().unwrap(),
        },
        pubkey_claim_key: None,
    };

    TransactionHandler::new(env.clone(), &stx)
}

pub fn test_rv32<P, T>(path: P, test: T) -> Stats
where
    P: AsRef<std::path::Path>,
    T: ContractTest + Clone + 'static + core::panic::UnwindSafe + Send + Sync,
{
    let contract = load_rv32_contract(path);

    // Set up the contract. Storage costs are off: the test body cannot fund
    // the contract it deploys, whose storage would be charged to its own
    // native balance.
    let env = TestEnvironment::no_cost();
    TestEnvironment::enable_syscall_logging();
    let contract_hash = env.setup_create_contract(&contract);

    let mut handler = guest_test_handler(&env, move || -> () {
        test.run(ContractHash::from_ref(&contract_hash))
            .unwrap_or_else(|e| panic!("run method failed: {}", e));
    });

    let res = handler.root_invoke();

    if res.output.status_code() != InvocationFrameStatusCode::Return {
        panic!("Root invocation panicked with code {:?}", res.output);
    }

    let gas_consumed = res.gas_consumed;

    // std::println!("gas consumed: {}", gas_consumed);

    match handler.try_commit_transaction() {
        native_exec::TryCommitResult::Ok => {}
        // Note: these results are also deterministic:
        //     TxDeterministicError
        //     TxRootFrameReverted
        r => panic!("Transaction failed: {:?}", r),
    }

    Stats {
        gas_consumed,
        rv32_stack_usage: res.rv32_stack_usage(),
    }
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
    use super::guest_test_handler;
    use super::load_rv32_contract;
    use crate::TestEnvironment;
    use std::format;
    use std::fs;
    use std::string::String;

    #[test]
    fn panic_with_live_transaction_handler_survives_drop() {
        // Parity with native-exec's
        // `panic_with_open_transaction_is_not_masked_by_drop`, but for the real
        // `TransactionHandler` (full SignedTransaction) path: a test that
        // panics while a handler is live (invoked but not yet committed) must
        // let the original panic propagate, not have it masked by a second
        // panic from `Drop`'s FFI teardown.
        //
        // This drives the clean-abort path — the FFI abort/close succeed, so
        // the only way `Drop` could double-panic here is if it panicked
        // unconditionally (as it did before the teardown errors were routed
        // through `drop_failure`). We can't inject an FFI teardown *failure*
        // from a unit test, so this guards against reintroducing an
        // unconditional Drop panic rather than reproducing the conditional
        // double-failure that the fix ultimately hardens against.
        let caught =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let env = TestEnvironment::new(None);
                let mut handler = guest_test_handler(&env, || {});
                // Transaction invoked but never committed or aborted: Drop must
                // abort it during unwind.
                let _ = handler.root_invoke();
                panic!("original failure message");
            }));

        let payload = caught.expect_err("the panic must propagate, not abort");
        let msg = payload
            .downcast_ref::<&'static str>()
            .copied()
            .or_else(|| payload.downcast_ref::<String>().map(String::as_str));
        assert_eq!(
            msg,
            Some("original failure message"),
            "the original panic message must survive Drop cleanup"
        );
    }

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
