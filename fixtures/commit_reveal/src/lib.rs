//! A bounty with no deadline, answered by commit and reveal.
//!
//! Whoever first reveals a number whose hash is the target wins. A reveal
//! shows the answer, so a solver commits to it first, in an earlier block,
//! with [`commitment`]. The commitments live in a [`RollingCommitments`];
//! the bounty pays once by writing its winner exclusively.
//!
//! It is the smallest contract that uses the whole gadget, and the tests pin
//! the gadget's behaviour within a block and across blocks, natively and in
//! the rv32 guest.

#![cfg_attr(not(feature = "dev"), no_std)]

thruput_sdk::declare_mock_contract!();

use thruput_sdk::commit_reveal::{RollingCommitments, commitment};
use thruput_sdk::storage::Value;
use thruput_sdk::*;

/// The tag of an answer's commitment.
pub const ANSWER: SHA256Hash = sha256_static!("commit_reveal/answer");

/// The tag of a note's commitment, used only to check a scoped digest
/// against the client's.
pub const NOTE: SHA256Hash = sha256_static!("commit_reveal/note");

/// A note, the variable-length payload the scoped digest is checked with.
pub type Note = BytesM<64>;

#[contract_exception]
pub enum BountyError {
    NotInitialized = 1,
    AlreadyInitialized = 2,
    /// No commitment to this answer, from the caller, in an earlier block.
    NotCommitted = 3,
    /// The answer's hash is not the target.
    Wrong = 4,
    /// Someone has won already.
    AlreadyWon = 5,
}

#[thruput_sdk::storage]
pub struct Bounty {
    /// The hash of the answer.
    target: Value<SHA256Hash>,
    commitments: RollingCommitments,
    winner: Value<ContractAddress>,
}

#[contract(throws(BountyError))]
impl Bounty {
    pub fn initialize(&mut self, target: SHA256Hash) {
        ensure(
            self.target.try_get().none_if_missing().is_none(),
            BountyError::AlreadyInitialized,
        );
        self.target.set_exclusive(&target);
    }

    /// Commit to an answer. Returns whether this stored a new item, which a
    /// contract on a priced network would charge the caller for.
    pub fn commit(&mut self, digest: SHA256Hash) -> bool {
        self.commitments.commit(&digest)
    }

    /// Reveal the answer committed to with `salt`. Returns the height of the
    /// block it was first committed in.
    pub fn reveal(&mut self, salt: SHA256Hash, answer: u64) -> BlockHeight {
        let target = self
            .target
            .try_get()
            .none_if_missing()
            .or_throw(BountyError::NotInitialized);
        let committed = self
            .commitments
            .open(&commitment(&ANSWER, &salt, &(), &answer))
            .or_throw(BountyError::NotCommitted);
        ensure(answer.hash() == target, BountyError::Wrong);
        // The store does not make the payoff once-only: this does. A winner
        // from an earlier block is seen here; one from this block is not,
        // and the exclusive write makes the second conflict at commit.
        ensure(
            self.winner.try_get().none_if_missing().is_none(),
            BountyError::AlreadyWon,
        );
        self.winner.set_exclusive(&get_caller());
        committed
    }

    pub fn winner(&self) -> Option<ContractAddress> {
        self.winner.try_get().none_if_missing()
    }

    /// The digest the caller would commit to for `answer`.
    pub fn digest_of(&self, salt: SHA256Hash, answer: u64) -> SHA256Hash {
        commitment(&ANSWER, &salt, &(), &answer)
    }

    /// A digest with a scope and a variable-length payload, for checking
    /// the client's encoding of both.
    pub fn scoped_digest_of(
        &self,
        salt: SHA256Hash,
        round: u32,
        note: Note,
    ) -> SHA256Hash {
        commitment(&NOTE, &salt, &round, &note)
    }
}
