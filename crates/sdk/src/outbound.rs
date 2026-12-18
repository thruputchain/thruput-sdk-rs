//! Outbound messages, for consumers that verify this chain as a light client.
//!
//! Each block commits to its outbound messages in `ProposalHeader::outbound_hash`:
//! the root of an RFC 6962 Merkle tree with one leaf per sending contract and
//! message id. A light client proves that a block holds a message with that
//! leaf's audit path.

use crate::re_throw::OrSyscallThrow;
use crate::sys::{self, SyscallNo};
use crate::types::OutboundMessageId;

/// Adds `message_id` to the current contract's outbound queue: the block's tree
/// of outbound messages gets a leaf of this contract and `message_id`.
///
/// A block has one leaf per contract and id, so a contract that needs every
/// insert to be seen must make its ids unique. The chain does not interpret
/// the id. Inserts are discarded if the frame aborts.
///
/// Experimental: `OutboundQueueInsert` is outside the syscall API's
/// compatibility contract.
///
/// Throws a syscall exception, aborting the frame, if the contract has already
/// inserted the network's maximum number of messages in this transaction.
pub fn insert_outbound_message(message_id: &OutboundMessageId) {
    sys::raw_OutboundQueueInsert(message_id)
        .or_syscall_throw(SyscallNo::kOutboundQueueInsert);
}
