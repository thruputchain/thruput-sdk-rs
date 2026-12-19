//! The preimage of a commit–reveal commitment.
//!
//! A contract that wants a secret revealed only after it is fixed has the
//! owner publish a digest first, then the data. The digest must bind
//! everything that makes the data the owner's, for this purpose, in this
//! contract, or someone can copy a commitment and reveal it as their own.
//! [`Commitment`] spells that binding once, so the contract (hashing with the
//! syscall) and a client preparing the commitment (hashing with `sha2`)
//! produce the same digest. Nothing here reaches the node.

use thruput_xdr::types::{ContractAddress, SHA256Hash};
use xdrs::{WriteResult, WriteXDR, Writer, WriterUnchecked};

/// What a commit–reveal digest is the SHA-256 of.
///
/// The digest is `sha256` of these bytes:
///
/// ```text
/// offset  size  field
///      0     1  0x00         domain separator: ext discriminant
///      1     1  0x0a         domain separator: name length, 10
///      2    10  "Commitment" domain separator: name, ASCII
///     12    32  tag
///     44    32  contract
///     76    32  owner
///    108    32  salt
///    140     *  cxs(scope)
///      *     *  cxs(payload)
/// ```
///
/// The first 12 bytes are `cxs(DomainSeparator("Commitment"))`, the
/// [`COMMITMENT`](crate::COMMITMENT) constant. The next four fields are raw
/// 32-byte values with no framing. `cxs(x)` is the CXS encoding of `x`, the
/// encoding the chain uses for call arguments, so a client that can encode a
/// contract's arguments can encode these. A scope of `()` encodes to no
/// bytes.
///
/// The encoding is injective for a given scope type and payload type: the
/// fixed fields have fixed offsets, and a CXS value is self-delimiting, so
/// `cxs(scope) || cxs(payload)` splits one way only. It does not separate
/// two *types* whose values encode alike. That is the tag's job: use one tag
/// for each kind of commitment a contract takes, and one scope type and one
/// payload type under each tag.
///
/// Each field closes a way to misuse a commitment:
///
/// - `tag`, a constant the contract chooses, such as
///   `sha256_static!("my-crate/entry")`, separates this contract's kinds of
///   commitment from each other;
/// - `contract` stops a commitment made for one contract being revealed at
///   another;
/// - `owner` stops someone copying a commitment, or the revealed data, and
///   revealing it as their own;
/// - `salt`, 32 bytes the owner draws at random and keeps until the reveal,
///   stops a guess at a small payload being checked against the digest;
/// - `scope`, such as a round number, stops a commitment made for one round
///   being revealed in another.
#[derive(Debug)]
pub struct Commitment<'a, S: ?Sized, P: ?Sized> {
    /// The kind of commitment, chosen by the contract.
    pub tag: SHA256Hash,
    /// The contract the commitment is made to.
    pub contract: ContractAddress,
    /// Who may reveal it.
    pub owner: ContractAddress,
    /// The owner's secret randomness.
    pub salt: SHA256Hash,
    /// What the commitment is for, such as a round. `&()` for none.
    pub scope: &'a S,
    /// What is committed to.
    pub payload: &'a P,
}

// By hand: every field is `Copy`, whatever `S` and `P` are, but the derive
// would require `S: Copy` and `P: Copy`, which a `[u8]` payload is not.
impl<S: ?Sized, P: ?Sized> Clone for Commitment<'_, S, P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S: ?Sized, P: ?Sized> Copy for Commitment<'_, S, P> {}

#[cfg(feature = "alloc")]
impl<S: WriteXDR + ?Sized, P: WriteXDR + ?Sized> Commitment<'_, S, P> {
    /// The digest, hashed with `H`.
    ///
    /// A client hashes with `Sha2`. A contract should use
    /// `thruput_sdk::commit_reveal::commitment`, which fills in the contract
    /// and the owner from the call and hashes with the syscall.
    #[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
    pub fn digest<H: crate::Sha256Backend>(&self) -> SHA256Hash {
        crate::COMMITMENT.hash::<H, _>(self)
    }

    /// The bytes [`digest`](Self::digest) hashes, for a client to check its
    /// own encoding against.
    #[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
    pub fn preimage(&self) -> WriteResult<alloc::vec::Vec<u8>> {
        crate::COMMITMENT.preimage(self)
    }
}

// Hand-written for the same reason as `SignedOp`'s: the derive does not
// synthesize bounds for unsized type parameters.
impl<S: WriteXDR + ?Sized, P: WriteXDR + ?Sized> WriteXDR
    for Commitment<'_, S, P>
{
    fn write_xdr<F, W: Writer<F>>(&self, w: &mut W) -> WriteResult<()> {
        self.tag.write_xdr(w)?;
        self.contract.write_xdr(w)?;
        self.owner.write_xdr(w)?;
        self.salt.write_xdr(w)?;
        self.scope.write_xdr(w)?;
        self.payload.write_xdr(w)
    }

    unsafe fn write_xdr_unchecked<F, W: WriterUnchecked<F>>(&self, w: &mut W) {
        // SAFETY: forwarded caller contract.
        unsafe {
            self.tag.write_xdr_unchecked(w);
            self.contract.write_xdr_unchecked(w);
            self.owner.write_xdr_unchecked(w);
            self.salt.write_xdr_unchecked(w);
            self.scope.write_xdr_unchecked(w);
            self.payload.write_xdr_unchecked(w);
        }
    }
}

#[cfg(all(test, feature = "std"))]
mod tests {
    use super::*;
    use crate::{COMMITMENT, Sha2, Sha256Backend};
    use alloc::vec::Vec;
    use hex_literal::hex;

    fn base<'a, S: ?Sized>(
        scope: &'a S,
        payload: &'a [u8],
    ) -> Commitment<'a, S, [u8]> {
        Commitment {
            tag: SHA256Hash::new([0x01; 32]),
            contract: ContractAddress::from([0x02; 32]),
            owner: ContractAddress::from([0x03; 32]),
            salt: SHA256Hash::new([0x04; 32]),
            scope,
            payload,
        }
    }

    /// Pins the layout the rustdoc table gives, which a TypeScript client
    /// reproduces byte for byte.
    #[test]
    fn layout_is_separator_fixed_fields_then_scope_then_payload() {
        let payload: &[u8] = b"hello";
        let c = base(&7u32, payload);

        let mut expected = Vec::new();
        expected.extend_from_slice(b"\x00\x0aCommitment");
        expected.extend_from_slice(&[0x01; 32]);
        expected.extend_from_slice(&[0x02; 32]);
        expected.extend_from_slice(&[0x03; 32]);
        expected.extend_from_slice(&[0x04; 32]);
        expected.extend_from_slice(&xdrs::cxs::encode(&7u32).unwrap());
        expected.extend_from_slice(&xdrs::cxs::encode(payload).unwrap());

        assert_eq!(COMMITMENT.as_bytes(), b"\x00\x0aCommitment");
        assert_eq!(c.preimage().unwrap(), expected);
        assert_eq!(
            c.digest::<Sha2>(),
            SHA256Hash::new(Sha2::sha256(&expected))
        );
    }

    /// A known answer, so a client in another language has a vector to
    /// test against. The CXS of `7u32` is one byte, and of the 5-byte
    /// payload a length byte then the bytes. The digest was checked against
    /// Python's `hashlib.sha256` over the spelled-out bytes.
    #[test]
    fn known_answer() {
        let payload: &[u8] = b"hello";
        let c = base(&7u32, payload);
        let preimage = c.preimage().unwrap();
        assert_eq!(&preimage[140..], b"\x07\x05hello");
        assert_eq!(
            c.digest::<Sha2>().into_inner(),
            hex!(
                "76e577f96176f7c14a02f82351ba270f560bf5121245e705ea7e40ba28659dc4"
            )
        );
    }

    #[test]
    fn no_scope_encodes_to_nothing() {
        let payload: &[u8] = b"hello";
        let c = base(&(), payload);
        let preimage = c.preimage().unwrap();
        assert_eq!(&preimage[140..], b"\x05hello");
    }

    /// Every field changes the digest: none of them is dead weight that a
    /// copier could vary freely.
    #[test]
    fn each_field_changes_the_digest() {
        let payload: &[u8] = b"hello";
        let other_payload: &[u8] = b"hellp";
        let c = base(&7u32, payload);
        let copy = c; // `Copy` with an unsized payload
        let digest = copy.digest::<Sha2>();
        let variants = [
            Commitment {
                tag: SHA256Hash::new([0x11; 32]),
                ..c
            },
            Commitment {
                contract: ContractAddress::from([0x12; 32]),
                ..c
            },
            Commitment {
                owner: ContractAddress::from([0x13; 32]),
                ..c
            },
            Commitment {
                salt: SHA256Hash::new([0x14; 32]),
                ..c
            },
            Commitment { scope: &8u32, ..c },
            Commitment {
                payload: other_payload,
                ..c
            },
        ];
        for (i, variant) in variants.iter().enumerate() {
            assert_ne!(variant.digest::<Sha2>(), digest, "field {i}");
        }
    }

    /// The scope and payload boundary cannot be moved: bytes taken from the
    /// end of a variable-length scope and put at the start of the payload
    /// give a different preimage, because each carries its own length.
    #[test]
    fn scope_and_payload_do_not_run_together() {
        fn with(scope: &[u8], payload: &[u8]) -> Vec<u8> {
            base(scope, payload).preimage().unwrap()
        }
        assert_ne!(with(b"ab", b"c"), with(b"a", b"bc"));
    }
}
