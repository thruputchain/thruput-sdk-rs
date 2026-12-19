//! The scenarios, shared by the native tests and the rv32 ones: each takes
//! a deployed, initialized bounty, so both builds of the contract are held
//! to the same behaviour.
//!
//! Every transaction in a block reads the state as of the block's start.
//! `env.transact` runs one transaction in the current block; `advance` ends
//! the block.

#![allow(dead_code)]

use ::commit_reveal::{ANSWER, BountyClient, BountyError, NOTE, Note};
use thruput_domain_separator::{Commitment, Sha2};
use thruput_sdk::*;

/// The answer whose hash the bounty is initialized with.
pub const RIGHT: u64 = 42;

pub fn alice() -> ContractAddress {
    ContractAddress::named("alice")
}
pub fn bob() -> ContractAddress {
    ContractAddress::named("bob")
}
pub fn mallory() -> ContractAddress {
    ContractAddress::named("mallory")
}
fn deployer() -> ContractAddress {
    ContractAddress::named("deployer")
}

pub fn salt(n: u8) -> SHA256Hash {
    SHA256Hash::new([n; 32])
}

pub struct Harness {
    pub env: TestEnvironmentHandle,
    pub bounty: ContractAddress,
}

impl Harness {
    /// The contract as a native mock.
    pub fn native() -> Self {
        let env = TestEnvironment::no_cost();
        let bounty = ContractAddress::named("bounty");
        ::commit_reveal::register_mock_contract(&env)
            .deploy_contract_to(&bounty);
        Self::initialized(env, bounty)
    }

    /// The contract as the lowered rv32 artifact at `path`.
    pub fn rv32(path: &str) -> Self {
        static NONCE: DeployNonce =
            DeployNonce::new(sha256_static!("COMMIT_REVEAL_RV32"));
        let artifact = load_rv32_contract(path);
        let env = TestEnvironment::no_cost();
        let code = ContractHash::<BountyClient>::new(
            env.setup_create_contract(&artifact),
        );
        let result = env.transact(|tx| {
            tx.call(&deployer())
                .run(move || ContractAddress::from(code.deploy(&NONCE)))
        });
        result.assert_success();
        let bounty = result.assert_return_as::<ContractAddress>();
        // The deployment is visible from the next block.
        env.advance_block();
        Self::initialized(env, bounty)
    }

    fn initialized(
        env: TestEnvironmentHandle,
        bounty: ContractAddress,
    ) -> Self {
        env.transact(|tx| {
            tx.call(&deployer()).run(move || {
                BountyClient::new(&bounty).initialize(RIGHT.hash());
            })
        })
        .assert_success();
        env.advance_block();
        Self { env, bounty }
    }

    pub fn advance(&self) {
        self.env.advance_block();
    }

    pub fn height(&self) -> BlockHeight {
        let result = self
            .env
            .transact(|tx| tx.call(&deployer()).run(get_block_height));
        result.assert_success();
        result.assert_return_as()
    }

    /// What a client computes: the digest `owner` commits to, with `sha2`,
    /// outside any transaction.
    pub fn client_digest(
        &self,
        owner: ContractAddress,
        salt: SHA256Hash,
        answer: u64,
    ) -> SHA256Hash {
        Commitment {
            tag: ANSWER,
            contract: self.bounty,
            owner,
            salt,
            scope: &(),
            payload: &answer,
        }
        .digest::<Sha2>()
    }

    pub fn commit(
        &self,
        who: ContractAddress,
        digest: SHA256Hash,
    ) -> TransactResult {
        let bounty = self.bounty;
        self.env.transact(|tx| {
            tx.call(&who)
                .run(move || BountyClient::new(&bounty).commit(digest))
        })
    }

    pub fn reveal(
        &self,
        who: ContractAddress,
        salt: SHA256Hash,
        answer: u64,
    ) -> TransactResult {
        let bounty = self.bounty;
        self.env.transact(|tx| {
            tx.call(&who)
                .run(move || BountyClient::new(&bounty).reveal(salt, answer))
        })
    }

    /// Commit as `who`, assert it stored a new item, and return its block.
    pub fn committed(
        &self,
        who: ContractAddress,
        salt: SHA256Hash,
        answer: u64,
    ) -> BlockHeight {
        let height = self.height();
        let result = self.commit(who, self.client_digest(who, salt, answer));
        result.assert_success();
        assert!(result.assert_return_as::<bool>(), "a new item");
        height
    }

    pub fn winner(&self) -> Option<ContractAddress> {
        let bounty = self.bounty;
        let result = self.env.transact(|tx| {
            tx.call(&deployer())
                .run(move || BountyClient::new(&bounty).winner())
        });
        result.assert_success();
        result.assert_return_as()
    }
}

#[track_caller]
fn assert_refused(result: TransactResult, expected: BountyError) {
    assert_eq!(result.assert_abort_as::<BountyError>(), expected);
}

/// The plain case: commit, then reveal in a later block.
pub fn reveal_in_a_later_block_wins(h: &Harness) {
    let at = h.committed(alice(), salt(1), RIGHT);
    h.advance();
    let result = h.reveal(alice(), salt(1), RIGHT);
    result.assert_success();
    assert_eq!(result.assert_return_as::<BlockHeight>(), at);
    h.advance();
    assert_eq!(h.winner(), Some(alice()));
}

/// Mistake 1: a transaction sees its own writes, so a commitment made
/// earlier in the same transaction exists at the reveal. It is from this
/// block, though, and `open` takes only earlier blocks.
pub fn commit_and_reveal_in_one_transaction_is_refused(h: &Harness) {
    let bounty = h.bounty;
    let digest = h.client_digest(alice(), salt(1), RIGHT);
    h.env
        .transact(|tx| {
            tx.call(&alice()).run(move || {
                let client = BountyClient::new(&bounty);
                assert!(client.commit(digest));
                let refused = client.try_reveal(salt(1), RIGHT).unwrap_err();
                assert_eq!(refused.try_as(), Some(BountyError::NotCommitted));
            })
        })
        .assert_success();
    assert_eq!(h.winner(), None);
}

/// A commit and a reveal in two transactions of one block: the reveal reads
/// the state as of the block's start, where the digest is missing.
pub fn commit_and_reveal_in_one_block_is_refused(h: &Harness) {
    h.committed(alice(), salt(1), RIGHT);
    assert_refused(
        h.reveal(alice(), salt(1), RIGHT),
        BountyError::NotCommitted,
    );
    h.advance();
    h.reveal(alice(), salt(1), RIGHT).assert_success();
}

/// Mistake 2: a reveal that deleted its commitment could be blocked by
/// anyone re-committing the public digest in the reveal's block, since a
/// set and a delete of one key conflict. `open` deletes nothing, and a
/// commit of an existing digest writes nothing, so both land, in either
/// order.
pub fn recommit_in_the_reveal_block_does_not_block_it(h: &Harness) {
    let digest = h.client_digest(alice(), salt(1), RIGHT);
    h.committed(alice(), salt(1), RIGHT);
    h.advance();

    let recommit = h.commit(mallory(), digest);
    recommit.assert_success();
    assert!(!recommit.assert_return_as::<bool>(), "nothing new stored");
    h.reveal(alice(), salt(1), RIGHT).assert_success();
    let recommit = h.commit(mallory(), digest);
    recommit.assert_success();
    assert!(!recommit.assert_return_as::<bool>());
    h.advance();
    assert_eq!(h.winner(), Some(alice()));
}

/// Mistake 3: the digest names its owner. Mallory, who saw Alice's salt
/// and answer, computes a digest naming Mallory, which nobody committed;
/// committing Alice's digest herself does not help.
pub fn copied_reveal_is_refused(h: &Harness) {
    assert_ne!(
        h.client_digest(alice(), salt(1), RIGHT),
        h.client_digest(mallory(), salt(1), RIGHT)
    );
    h.committed(alice(), salt(1), RIGHT);
    h.commit(mallory(), h.client_digest(alice(), salt(1), RIGHT))
        .assert_success();
    h.advance();

    assert_refused(
        h.reveal(mallory(), salt(1), RIGHT),
        BountyError::NotCommitted,
    );
    h.reveal(alice(), salt(1), RIGHT).assert_success();
}

/// Two commits of one new digest in one block both find it missing and
/// write the same height. Identical writes merge, so both land, and both
/// are told they stored a new item: a contract charging per item charges
/// both for one.
pub fn two_commits_of_one_digest_in_one_block_both_land(h: &Harness) {
    let at = h.height();
    let digest = h.client_digest(alice(), salt(1), RIGHT);
    for who in [alice(), mallory()] {
        let result = h.commit(who, digest);
        result.assert_success();
        assert!(result.assert_return_as::<bool>(), "both report new");
    }
    h.advance();
    let result = h.reveal(alice(), salt(1), RIGHT);
    result.assert_success();
    assert_eq!(result.assert_return_as::<BlockHeight>(), at);
}

/// A later commit of the same digest keeps the first height, which a
/// contract can use to order reveals.
pub fn the_first_height_is_kept(h: &Harness) {
    let first = h.committed(alice(), salt(1), RIGHT);
    h.advance();
    h.advance();
    let again = h.commit(alice(), h.client_digest(alice(), salt(1), RIGHT));
    again.assert_success();
    assert!(!again.assert_return_as::<bool>());
    h.advance();
    let result = h.reveal(alice(), salt(1), RIGHT);
    result.assert_success();
    assert_eq!(result.assert_return_as::<BlockHeight>(), first);
}

/// The store lets every valid reveal open; paying once is the contract's
/// job. Here two winners reveal in one block, and the exclusive write of
/// the winner makes the second conflict at commit. In a later block the
/// contract's own check refuses it.
pub fn the_payoff_is_once_only_by_the_contract(h: &Harness) {
    h.committed(alice(), salt(1), RIGHT);
    h.committed(bob(), salt(2), RIGHT);
    h.advance();

    h.reveal(alice(), salt(1), RIGHT).assert_success();
    h.reveal(bob(), salt(2), RIGHT)
        .assert_commit_failed_nondeterministically();
    h.advance();
    assert_refused(h.reveal(bob(), salt(2), RIGHT), BountyError::AlreadyWon);
    assert_eq!(h.winner(), Some(alice()));
}

pub fn a_wrong_answer_is_refused_after_opening(h: &Harness) {
    h.committed(alice(), salt(1), 7);
    h.advance();
    assert_refused(h.reveal(alice(), salt(1), 7), BountyError::Wrong);
}

/// The client's `sha2` digest equals the contract's syscall digest, with no
/// scope and a fixed-size payload, and with a scope and a variable-length
/// one.
pub fn the_client_digest_is_the_contract_digest(h: &Harness) {
    let bounty = h.bounty;
    let result = h.env.transact(|tx| {
        tx.call(&alice())
            .run(move || BountyClient::new(&bounty).digest_of(salt(9), RIGHT))
    });
    result.assert_success();
    assert_eq!(
        result.assert_return_as::<SHA256Hash>(),
        h.client_digest(alice(), salt(9), RIGHT)
    );

    let note = Note::try_from(&b"a note of some length"[..]).unwrap();
    let sent = note.clone();
    let result = h.env.transact(|tx| {
        tx.call(&bob()).run(move || {
            BountyClient::new(&bounty).scoped_digest_of(salt(9), 3, sent)
        })
    });
    result.assert_success();
    let client = Commitment {
        tag: NOTE,
        contract: h.bounty,
        owner: bob(),
        salt: salt(9),
        scope: &3u32,
        payload: &note,
    }
    .digest::<Sha2>();
    assert_eq!(result.assert_return_as::<SHA256Hash>(), client);
}

/// One `#[test]` per scenario, each on a fresh harness from `$make`.
#[macro_export]
macro_rules! scenario_tests {
    ($make:expr) => {
        scenario_tests!(@each $make;
            reveal_in_a_later_block_wins,
            commit_and_reveal_in_one_transaction_is_refused,
            commit_and_reveal_in_one_block_is_refused,
            recommit_in_the_reveal_block_does_not_block_it,
            copied_reveal_is_refused,
            two_commits_of_one_digest_in_one_block_both_land,
            the_first_height_is_kept,
            the_payoff_is_once_only_by_the_contract,
            a_wrong_answer_is_refused_after_opening,
            the_client_digest_is_the_contract_digest,
        );
    };
    (@each $make:expr; $($name:ident),* $(,)?) => {
        $(
            #[test]
            fn $name() {
                common::$name(&$make);
            }
        )*
    };
}
