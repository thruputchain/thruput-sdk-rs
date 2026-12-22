//! One-shot hashing and signature checks in a plain test, with no
//! transaction.

use ed25519_dalek::{Signer, SigningKey};
use thruput_sdk::crypto::{sha256, verify_signature_ed25519};
use thruput_sdk::types::{Ed25519PublicKey, Ed25519Signature};
use thruput_sdk::*;

#[test]
fn sha256_needs_no_transaction() {
    assert_eq!(
        sha256(b"foobar"),
        SHA256Hash::new(hash_to_array!(b"foobar"))
    );
}

#[test]
fn verify_signature_needs_no_transaction() {
    let key = SigningKey::from_bytes(&[7; 32]);
    let public_key = Ed25519PublicKey::from(key.verifying_key().to_bytes());
    let signature = Ed25519Signature::from(key.sign(b"foobar").to_bytes());
    assert!(verify_signature_ed25519(&public_key, &signature, b"foobar"));
    assert!(!verify_signature_ed25519(
        &public_key,
        &signature,
        b"foobaz"
    ));
}
