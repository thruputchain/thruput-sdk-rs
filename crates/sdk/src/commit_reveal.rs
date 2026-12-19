//! Commit–reveal: fix a secret on chain first, show it later.
//!
//! An owner publishes the digest of their data in one block and the data in
//! a later one, so nobody can see the data, or copy it, before it is fixed.
//! This module has the two parts every such contract needs:
//!
//! - [`commitment`], the digest. It binds the contract's tag, this contract,
//!   the caller, a scope, a salt and the payload, and its byte layout is the
//!   one [`Commitment`] documents, so a client computes the same digest
//!   off-chain.
//! - [`RollingCommitments`], a store for contracts with no deadline, such as
//!   bounties: anyone commits any digest at any time, and a reveal checks
//!   that it was committed in an earlier block.
//!
//! A contract with a commit window and then a reveal window keeps one
//! commitment per owner in its own `Map` and checks the windows itself. It
//! still uses [`commitment`].
//!
//! ```ignore
//! use thruput_sdk::commit_reveal::{RollingCommitments, commitment};
//!
//! const ENTRY: SHA256Hash = sha256_static!("my-crate/entry");
//!
//! #[thruput_sdk::storage]
//! pub struct Bounty {
//!     commitments: RollingCommitments,
//!     winner: Value<ContractAddress>,
//! }
//!
//! #[contract]
//! impl Bounty {
//!     pub fn commit(&mut self, digest: SHA256Hash) {
//!         if self.commitments.commit(&digest) {
//!             // charge the caller for one stored item
//!         }
//!     }
//!
//!     pub fn reveal(&mut self, salt: SHA256Hash, answer: u64) {
//!         let digest = commitment(&ENTRY, &salt, &(), &answer);
//!         self.commitments.open(&digest).or_throw(Error::NotCommitted);
//!         // Check the answer, and that nobody has won. The write is
//!         // exclusive, so of two winners in one block only one lands.
//!         self.winner.set_exclusive(&get_caller());
//!     }
//! }
//! ```
//!
//! # Off-chain
//!
//! The SDK hashes through the SHA-256 syscall, which exists only inside a
//! transaction: natively it needs a test frame, and without the `dev`
//! feature it has no dispatch at all. A client fills in a
//! [`Commitment`] with the contract's address and its own, and hashes with
//! `thruput_domain_separator::Sha2`:
//!
//! ```ignore
//! use thruput_domain_separator::{Commitment, Sha2};
//!
//! let digest = Commitment {
//!     tag: ENTRY,
//!     contract: bounty,
//!     owner: me,
//!     salt,
//!     scope: &(),
//!     payload: &answer,
//! }
//! .digest::<Sha2>();
//! ```

use crate::exn::NoneIfMissing;
use crate::storage::{Keypath, Map, Value};
use crate::{
    BlockHeight, SHA256Hash, get_block_height, get_caller, get_current_address,
};
use xdrs::WriteXDR;

pub use thruput_domain_separator::Commitment;

/// The digest the caller commits to, for this contract.
///
/// The [`Commitment`] with this contract as `contract` and the caller as
/// `owner`, so a reveal cannot forget either. Use one `tag` for each kind of
/// commitment the contract takes, and `&()` as `scope` if there is no
/// round or id to bind.
///
/// Streams the encoding through the VM's incremental hasher, one update per
/// field, so the payload needs no buffer: its size is not limited, and
/// hashing it allocates nothing.
pub fn commitment<S, P>(
    tag: &SHA256Hash,
    salt: &SHA256Hash,
    scope: &S,
    payload: &P,
) -> SHA256Hash
where
    S: WriteXDR + ?Sized,
    P: WriteXDR + ?Sized,
{
    digest(&Commitment {
        tag: *tag,
        contract: get_current_address(),
        owner: get_caller(),
        salt: *salt,
        scope,
        payload,
    })
}

/// The digest of `commitment`, hashed with the syscall.
///
/// For a commitment whose owner is not the caller, such as one revealed by
/// a relayer for its owner. Prefer [`commitment`] otherwise.
pub fn digest<S, P>(commitment: &Commitment<'_, S, P>) -> SHA256Hash
where
    S: WriteXDR + ?Sized,
    P: WriteXDR + ?Sized,
{
    crate::hash::sha256_prefixed_cxs(
        thruput_domain_separator::COMMITMENT.as_bytes(),
        commitment,
    )
}

/// Commitments with no deadline: digest to the height of the block it was
/// first committed in.
///
/// Embed it as a field of a storage struct. Anyone may [`commit`] any digest
/// any number of times; only the first height is kept. [`open`] succeeds
/// once a digest's block is in the past. A digest from [`commitment`] names
/// its owner, so committing someone else's digest gains nothing: only its
/// owner can produce it at a reveal.
///
/// # Not once-only
///
/// Opening does not consume the commitment, and the store never deletes. The
/// contract makes its payoff once-only itself, for example with an exclusive
/// write of the payoff record, so that of two reveals in one block one
/// lands.
///
/// # Within a block
///
/// Every transaction in a block reads the state as of the block's start, and
/// later calls in one transaction see its earlier writes.
///
/// - Two commits of one new digest in one block, in two transactions: both
///   find it missing, both store the same height, and the two identical
///   writes merge. Both commit, and both return `true`, so a contract that
///   charges per new item charges both callers for the one item.
/// - A commit and an open of one digest in one block: in one transaction,
///   the open sees the commit, at the current height, which is not earlier;
///   in two, the open finds the digest missing. Either way the open fails.
/// - A commit of a digest that already exists writes nothing, so it cannot
///   conflict with anything, including an open of it in the same block.
///
/// # No cleanup
///
/// There is no delete. A `set` and a `delete` of one key conflict, so a
/// delete under a key anyone may write can be blocked by a write of that key
/// in the same block. A commit of an existing digest writes nothing here, so
/// that conflict could not happen, but a deleted digest could be committed
/// again later, and [`open`] would return the later height. Cleanup is left
/// out until it is settled who gets back a deleted item's deposit.
///
/// # Storage
///
/// Each digest holds its height as 8 big-endian bytes, not as a
/// [`BlockHeight`]: the CXS encoding of an integer is a varint, between 1 and
/// 9 bytes, so the item's size, and its storage fee, would grow with the
/// height. With 8 fixed bytes every item costs the same, and a contract can
/// price one ahead.
///
/// [`commit`]: Self::commit
/// [`open`]: Self::open
#[derive(Debug)]
pub struct RollingCommitments {
    heights: Map<SHA256Hash, Value<[u8; 8]>>,
}

impl From<Keypath> for RollingCommitments {
    fn from(keypath: Keypath) -> Self {
        Self {
            heights: Map::from(keypath),
        }
    }
}

impl RollingCommitments {
    /// Record `digest` at the current block height, unless it is already
    /// recorded. Returns whether this call stored a new item, so the
    /// contract can charge the caller for it.
    ///
    /// See [Within a block](Self#within-a-block) for two commits in one
    /// block.
    // Inline, here and in `open`, so a contract builds the map's key path
    // with its own instance of the generic code: one built in this crate
    // would be a second copy, since release builds do not share generics.
    #[inline]
    pub fn commit(&mut self, digest: &SHA256Hash) -> bool {
        let mut slot = self.heights.at_mut(digest);
        if crate::bytestring_exists(slot.key()) {
            return false;
        }
        slot.set(&get_block_height().as_blocks().to_be_bytes());
        true
    }

    /// The height `digest` was first committed at, if that is below the
    /// current block's. `None` if it was never committed, or only in this
    /// block.
    ///
    /// Map `None` to the contract's own error with `or_throw`. This does not
    /// consume the commitment.
    #[inline]
    pub fn open(&self, digest: &SHA256Hash) -> Option<BlockHeight> {
        let bytes = self.heights.at(digest).try_get().none_if_missing()?;
        let height = BlockHeight::from_blocks(i64::from_be_bytes(bytes));
        (height < get_block_height()).then_some(height)
    }
}
