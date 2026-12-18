//! Outbound messages, inserted against the real host.

use thruput_sdk::exn::LibraryExn;
use thruput_sdk::sys::{SyscallErrorCode, SyscallNo};
use thruput_sdk::{
    ContractAddress, Named, OutboundMessage, OutboundMessageId,
    TestEnvironment, insert_outbound_message,
};
use thruput_xdr::network_config::ConfigParam;

#[test]
fn frame_result_holds_each_insert() {
    let env = TestEnvironment::no_cost();
    let sender = ContractAddress::named("outbound_sender");
    let first = OutboundMessageId::new([1; 32]);
    let second = OutboundMessageId::new([2; 32]);

    let result = env.transact(|tx| {
        tx.call(&sender).run(move || {
            insert_outbound_message(&first);
            insert_outbound_message(&second);
            insert_outbound_message(&first);
        })
    });

    result.assert_success();
    let expected = [first, second, first]
        .map(|message_id| OutboundMessage { sender, message_id });
    assert_eq!(result.frame().outbound_messages(), expected);
}

#[test]
fn insert_over_the_limit_throws() {
    let env = TestEnvironment::builder()
        .no_cost()
        .with_config_param(
            ConfigParam::kConfigParamMaxOutboundQueueBlockEntries {
                max_outbound_queue_block_entries: 1,
            },
        )
        .build();

    let result = env.transact(|tx| {
        tx.call(&ContractAddress::named("outbound_over_limit"))
            .run(|| {
                insert_outbound_message(&OutboundMessageId::new([1; 32]));
                insert_outbound_message(&OutboundMessageId::new([2; 32]));
            })
    });

    match result.assert_abort_as::<LibraryExn>() {
        LibraryExn::Syscall(e)
            if e.is(
                SyscallNo::kOutboundQueueInsert,
                SyscallErrorCode::kSyscallErrorCodeInvalidSyscallInput,
            ) => {}
        other => {
            panic!("expected the insert's syscall exception, got {other:?}")
        }
    }
    assert!(result.frame().outbound_messages().is_empty());
}
