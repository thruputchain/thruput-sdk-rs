//! Outbound messages, inserted with the raw syscall against the real host.

use thruput_sdk::sys::{self, SyscallErrorCode};
use thruput_sdk::{ContractAddress, Named, TestEnvironment};
use thruput_xdr::network_config::ConfigParam;
use thruput_xdr::outbound_queue::{OutboundMessage, OutboundMessageId};

#[test]
fn frame_result_holds_each_insert() {
    let env = TestEnvironment::no_cost();
    let sender = ContractAddress::named("outbound_sender");
    let first = OutboundMessageId::new([1; 32]);
    let second = OutboundMessageId::new([2; 32]);

    let result = env.transact(|tx| {
        tx.call(&sender).run(move || {
            sys::raw_OutboundQueueInsert(&first).unwrap();
            sys::raw_OutboundQueueInsert(&second).unwrap();
            sys::raw_OutboundQueueInsert(&first).unwrap();
        })
    });

    result.assert_success();
    let expected = [first, second, first]
        .map(|message_id| OutboundMessage { sender, message_id });
    assert_eq!(result.frame().outbound_messages(), expected);
}

#[test]
fn insert_over_the_limit_fails() {
    let env = TestEnvironment::builder()
        .no_cost()
        .with_config_param(
            ConfigParam::kConfigParamMaxOutboundQueueBlockEntries {
                max_outbound_queue_block_entries: 1,
            },
        )
        .build();
    let sender = ContractAddress::named("outbound_over_limit");
    let first = OutboundMessageId::new([1; 32]);

    let result = env.transact(|tx| {
        tx.call(&sender).run(move || {
            sys::raw_OutboundQueueInsert(&first).unwrap();
            let err =
                sys::raw_OutboundQueueInsert(&OutboundMessageId::new([2; 32]))
                    .unwrap_err();
            assert!(
                err.is_code(
                    SyscallErrorCode::kSyscallErrorCodeInvalidSyscallInput
                ),
                "unexpected error {err:?}"
            );
        })
    });

    result.assert_success();
    assert_eq!(
        result.frame().outbound_messages(),
        [OutboundMessage {
            sender,
            message_id: first
        }]
    );
}
