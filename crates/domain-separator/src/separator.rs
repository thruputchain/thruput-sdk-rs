//! The domain separators: each the CXS bytes of
//! `DomainSeparator { ext: 0, domain_separator: <name> }`, computed at compile
//! time. The protocol's come from `thruput_xdr::domain_separator`.

pub use thruput_xdr::domain_separator::{
    PARALLEL_BATCH, PROPOSAL_TXS, PUBKEY_ACCOUNT, PUBLIC_KEY, TRANSACTION,
};

/// Domain separator for signed operations (`"SignedOp"`); see `SignedOp`.
///
/// Signed directly, like [`TRANSACTION`]. Not a protocol separator: the
/// validator never sees these bytes, only contracts and clients do. If the
/// envelope layout ever changes, give the new layout a new name so signatures
/// made under the old one stop verifying.
pub const SIGNED_OP: &[u8] = thruput_xdr::domain_separator!(b"SignedOp");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_op_expected_bytes() {
        // 0x00 (ext discriminant) + 0x08 (opaque len) + "SignedOp".
        assert_eq!(SIGNED_OP, b"\x00\x08SignedOp");
    }

    #[test]
    fn signed_op_is_not_a_protocol_separator() {
        for protocol in [
            PUBKEY_ACCOUNT,
            PUBLIC_KEY,
            TRANSACTION,
            PROPOSAL_TXS,
            PARALLEL_BATCH,
        ] {
            assert_ne!(SIGNED_OP, protocol);
        }
    }
}
