//! The in-contract commitment digest equals the off-chain one.
//!
//! A contract hashes a commitment by streaming its CXS encoding through the
//! VM's incremental hasher; a client hashes the encoded preimage with
//! `sha2`. These tests compare the two over payloads that reach every CXS
//! writer method, and lengths around the stream's 64-byte merge buffer.
//! The fixture `commit_reveal` checks that `commitment` binds the calling
//! contract and its caller.

use thruput_domain_separator::{Commitment, Sha2};
use thruput_sdk::commit_reveal::digest;
use thruput_sdk::xdr::WriteXDR;
use thruput_sdk::*;

fn preimage<'a, S: ?Sized, P: ?Sized>(
    scope: &'a S,
    payload: &'a P,
) -> Commitment<'a, S, P> {
    Commitment {
        tag: SHA256Hash::new([0x01; 32]),
        contract: ContractAddress::from([0x02; 32]),
        owner: ContractAddress::from([0x03; 32]),
        salt: SHA256Hash::new([0x04; 32]),
        scope,
        payload,
    }
}

/// Compares the contract's digest of `payload`, under scope `7u32`, with
/// the client's. Must run inside a frame.
#[track_caller]
fn same<P: WriteXDR + ?Sized>(payload: &P) {
    let c = preimage(&7u32, payload);
    assert_eq!(digest(&c), c.digest::<Sha2>());
}

#[contract_type]
enum Shape {
    Point = 0,
    Circle = 70000,
}

contract_test!(digest_matches_the_client_for_every_cxs_writer_method {
    // Integers, at the edges of each CXS width.
    for n in [0i64, -1, 63, 64, -64, -65, i16::MAX as i64, i32::MIN as i64, i64::MAX, i64::MIN] {
        same(&n);
        same(&(n as i32));
        same(&(n as i16));
        same(&(n as u64));
        same(&(n as u32));
        same(&(n as u16));
    }
    same(&i128::MIN);
    same(&u128::MAX);
    same(&U256::MAX);
    same(&true);
    same(&false);
    same(&1.5f32);
    same(&-2.25f64);
    same(&Some(5u32));
    same(&None::<u32>);
    same(&Shape::Point);
    same(&Shape::Circle);
    same("a str");
    same(&(1u32, 2u64, SHA256Hash::new([9; 32])));
    same(&BytesM::<100>(b"bytes".to_vec()));
    same(&VecM::<u32, 10>(vec![1, 2, 3]));
    same(&());
});

contract_test!(digest_matches_the_client_around_the_merge_buffer {
    // The fixed part is 140 bytes; payloads of these lengths put the end of
    // a write on, before and after each multiple of 64.
    for len in [0usize, 1, 50, 51, 52, 63, 64, 65, 115, 116, 117, 128, 200, 5000] {
        let bytes: Vec<u8> = (0..len).map(|i| i as u8).collect();
        same(bytes.as_slice());
        same(&BytesM::<10000>(bytes));
    }
});

// Longer than the 4 KiB no-alloc scratch buffer `Hash` uses, to show the
// stream has no such limit.
contract_test!(digest_has_no_size_limit {
    same(&BytesM::<100000>(vec![0x5a; 20_000]));
});
