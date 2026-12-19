//! `TransactionHandler`, which runs a signed transaction and decodes its own
//! result rather than a mock frame's.

use std::panic::UnwindSafe;
use thruput_native_exec::test_environment::TestEnvironment;
use thruput_native_exec::transaction_handler::{
    RootInvokeResult, TransactionHandler,
};
use thruput_xdr::auth_claim::{AuthClaim, AuthClaim_source_address_claim};
use thruput_xdr::contract::ContractEntrypointID;
use thruput_xdr::outbound_queue::{OutboundMessage, OutboundMessageId};
use thruput_xdr::transaction::{
    Invocation, InvocationFrameOutput, SignedTransaction, Transaction,
    Uniquifier,
};
use thruput_xdr::types::{BlockHeight, ContractAddress};

const ADDR: ContractAddress = ContractAddress::new([0x42; 32]);
const ID: OutboundMessageId = OutboundMessageId::new([7; 32]);

/// A handler for a signed transaction whose root invocation runs `body`.
fn handler(
    body: impl Fn() + UnwindSafe + Clone + Send + Sync + 'static,
) -> TransactionHandler {
    let env = TestEnvironment::new(None);
    let entrypoint = ContractEntrypointID::from([0; 8]);
    env.register_mock(|c| c.register_method(entrypoint, body))
        .deploy_contract_to(&ADDR);
    // An expiry of 0 or a gas limit of u64::MAX gets the transaction
    // rejected before its root invocation runs.
    let stx = SignedTransaction {
        signatures: Vec::new().try_into().unwrap(),
        tx: Transaction {
            uniquifier: Uniquifier {
                block_expiry_height: BlockHeight::from_blocks(1_000),
                nonce: 0,
            },
            auth_claim: AuthClaim::kSourceAddressAuthData {
                source_address_claim: AuthClaim_source_address_claim {
                    allowed_keys: 0,
                    required_weight: 0,
                },
            },
            invocation: Invocation {
                invoked_address: ADDR,
                entrypoint,
                gas_limit: 10_000_000,
                calldata: [].try_into().unwrap(),
            },
            contracts_to_deploy: Vec::new().try_into().unwrap(),
        },
        pubkey_claim_key: None,
    };
    TransactionHandler::new(env, &stx)
}

/// Runs `body` as the root invocation of a signed transaction.
fn root_invoke(
    body: impl Fn() + UnwindSafe + Clone + Send + Sync + 'static,
) -> RootInvokeResult {
    handler(body).root_invoke()
}

#[test]
fn root_invoke_returns_each_outbound_insert() {
    let result = root_invoke(|| {
        thruput_xdr::syscalls::raw_OutboundQueueInsert(&ID).unwrap();
        thruput_xdr::syscalls::raw_OutboundQueueInsert(&ID).unwrap();
    });

    let message = OutboundMessage {
        sender: ADDR,
        message_id: ID,
    };
    assert_eq!(result.outbound_messages, [message.clone(), message]);
}

#[test]
fn root_invoke_drops_outbound_inserts_of_a_reverted_root() {
    let result = root_invoke(|| {
        thruput_xdr::syscalls::raw_OutboundQueueInsert(&ID).unwrap();
        thruput_xdr::syscalls::raw_Return(&[1], true, &[]);
    });

    assert!(matches!(result.output, InvocationFrameOutput::Abort { .. }));
    assert!(result.outbound_messages.is_empty());
}

#[test]
fn panic_with_live_transaction_handler_survives_drop() {
    // A test that panics while a handler holds an invoked but uncommitted
    // transaction must keep its own panic: Drop aborts the transaction during
    // the unwind and must not panic again.
    let caught =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut handler = handler(|| {});
            let result = handler.root_invoke();
            assert!(matches!(
                result.output,
                InvocationFrameOutput::Return { .. }
            ));
            panic!("original failure message");
        }));

    let payload = caught.expect_err("the panic must propagate, not abort");
    assert_eq!(
        payload.downcast_ref::<&'static str>().copied(),
        Some("original failure message"),
        "the original panic message must survive Drop cleanup"
    );
}
