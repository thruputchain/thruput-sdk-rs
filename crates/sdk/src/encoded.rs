//! [`Encoded<T>`]: a value carried as its encoding.

use crate::xdr::*;
use core::fmt;
use core::marker::PhantomData;

/// A value of type `T`, carried on the wire as its CXS encoding inside
/// a byte vector: a length prefix, then `T`'s encoding. It is not `T` written
/// inline.
///
/// The length prefix is what makes `T` optional to know. A caller that does
/// not know `T` can still read past the value and pass it on: it holds the
/// bytes as an `Encoded<Opaque>`. Written inline, the value could not be read
/// without knowing `T`. The contract spec still records `T`, so a client that
/// reads the spec knows what the bytes hold.
///
/// The bytes hold exactly one value of type `T` and nothing after it.
/// `decode` rejects anything else.
///
/// `T` holds no auth token: a token's handle travels beside the call, not in
/// its encoding, so a decoded token would have none. The contract build
/// rejects a signature with a token inside `Encoded`.
///
/// Reading an `Encoded<T>` from the wire, and decoding it, need the
/// `alloc-api` feature: the bytes are read into an owned buffer. Writing one
/// does not, so a contract without an allocator can still send one.
///
/// ```ignore
/// let body: Encoded<WalletRequest> = Encoded::new(&request)?;
/// let request: WalletRequest = body.decode()?;
/// ```
pub struct Encoded<T> {
    bytes: BytesM,
    // `fn() -> T`: an `Encoded<T>` owns no `T`, so it is `Send`, `Sync` and
    // `Unpin` whatever `T` is.
    _type: PhantomData<fn() -> T>,
}

impl<T> Encoded<T> {
    /// Bytes that hold a value of type `T`, without checking them.
    /// `decode` checks them.
    pub fn from_bytes(bytes: BytesM) -> Self {
        Self {
            bytes,
            _type: PhantomData,
        }
    }

    /// The encoded bytes.
    pub fn as_bytes(&self) -> &[u8] {
        self.bytes.as_slice()
    }

    /// The encoded bytes, by value.
    pub fn into_bytes(self) -> BytesM {
        self.bytes
    }

    /// The same bytes, as a value whose type the holder does not know: what
    /// a caller that only passes it on, such as a relayer, holds.
    pub fn into_opaque(self) -> Encoded<crate::signer::Opaque> {
        Encoded::from_bytes(self.bytes)
    }
}

#[cfg(feature = "alloc-api")]
impl<T: WriteXDR> Encoded<T> {
    /// `value`, encoded.
    pub fn new(value: &T) -> WriteResult<Self> {
        let bytes = cxs::encode(value)?
            .try_into()
            .map_err(|_| WriteError::InvalidArrayLength)?;
        Ok(Self::from_bytes(bytes))
    }
}

#[cfg(feature = "alloc-api")]
impl<T: ReadXDROwned> Encoded<T> {
    /// The value. Fails unless the bytes hold exactly one value of type `T`.
    pub fn decode(&self) -> ReadResult<T> {
        cxs::decode(self.as_bytes())
    }
}

impl<T> Clone for Encoded<T> {
    fn clone(&self) -> Self {
        Self::from_bytes(self.bytes.clone())
    }
}

impl<T> PartialEq for Encoded<T> {
    fn eq(&self, other: &Self) -> bool {
        self.bytes == other.bytes
    }
}

impl<T> Eq for Encoded<T> {}

impl<T> fmt::Debug for Encoded<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Encoded").field(&self.bytes).finish()
    }
}

/// The same bytes as `BytesM`, whatever `T` is.
impl<T> WriteXDR for Encoded<T> {
    #[inline]
    fn write_xdr<F, W: Writer<F>>(&self, w: &mut W) -> WriteResult<()> {
        self.bytes.write_xdr(w)
    }

    #[inline]
    unsafe fn write_xdr_unchecked<F, W: WriterUnchecked<F>>(&self, w: &mut W) {
        // SAFETY: the caller's guarantee for `self` covers `self.bytes`,
        // which is all `self` writes.
        unsafe { self.bytes.write_xdr_unchecked(w) }
    }
}

#[cfg(feature = "alloc-api")]
impl<'r, T> ReadXDR<'r> for Encoded<T> {
    #[inline]
    fn read_xdr<R: Reader<'r>>(r: &mut R) -> ReadResult<Self> {
        Ok(Self::from_bytes(BytesM::read_xdr(r)?))
    }
}

/// The bytes hold no auth handle, so there is nothing to collect.
impl<T> crate::CollectAuthHandles for Encoded<T> {
    #[inline(always)]
    fn collect_auth_handles(
        &self,
        _out: &mut crate::AuthHandleBuf,
    ) -> Result<(), crate::FaultString> {
        Ok(())
    }
}

/// The bytes hold no auth handle, so there is nothing to receive.
impl<T> crate::ReceiveAuthHandles for Encoded<T> {
    #[inline(always)]
    fn receive_auth_handles(
        &mut self,
        _handles: &mut impl Iterator<Item = u32>,
    ) -> Result<(), crate::AuthTokenError> {
        Ok(())
    }
}

impl<T> crate::call::OwnedRefArg for Encoded<T> {}

/// Every `#[contract_type]` field is a `MintableType`, so a type holding an
/// `Encoded` can be a token's payload. Its preimage is the value itself, as
/// for `BytesM`: a preimage differs from its value only where the value holds
/// an auth token, and an `Encoded` holds none. `T::Preimage` would add a
/// `T: MintableType` bound, which `Opaque` does not meet.
#[cfg(feature = "alloc-api")]
impl<T> crate::mintable::MintableType for Encoded<T> {
    type Preimage = Self;
}

#[cfg(feature = "alloc-api")]
impl<T> crate::Mintable for Encoded<T> {
    fn mint_into_parent(
        preimage: Self,
        _children: &mut crate::mintable::ChildNodeBuf,
    ) -> Self {
        preimage
    }
}

/// `Encoded(T)` in the spec, and `T`'s definitions with it.
impl<T> thruput_contract_spec::ContractTypeRefSpec for Encoded<T>
where
    T: thruput_contract_spec::ContractTypeRefSpec,
{
    const INFO: thruput_contract_spec::ContractTypeInfo<'static> =
        thruput_contract_spec::ContractTypeInfo {
            ty: thruput_contract_spec::view::ContractTypeView::Encoded(
                &T::INFO.ty,
            ),
        };

    #[cfg_attr(target_arch = "riscv32", inline(never))]
    #[cfg_attr(
        target_arch = "riscv32",
        unsafe(link_section = "thruputspecanchortextv0")
    )]
    fn __thruput_spec_anchor() -> usize {
        thruput_contract_spec::mix_anchor_fn(
            0,
            <T as thruput_contract_spec::ContractTypeRefSpec>::__THRUPUT_SPEC_ANCHOR_ROOT,
        )
    }
}

#[cfg(all(test, feature = "std"))]
mod tests {
    use super::*;
    use crate::signer::Opaque;
    use thruput_contract_spec::type_ref;
    use thruput_contract_spec::view::ContractTypeView;

    #[test]
    fn round_trips_its_value() {
        let encoded = Encoded::new(&7u64).unwrap();
        assert_eq!(encoded.decode().unwrap(), 7u64);
    }

    #[test]
    fn encodes_as_bytes_whatever_its_type() {
        let encoded = Encoded::<u64>::new(&7).unwrap();
        let opaque =
            Encoded::<Opaque>::from_bytes(encoded.clone().into_bytes());
        assert_eq!(
            cxs::encode(&encoded).unwrap(),
            cxs::encode(
                &BytesM::<{ u32::MAX }>::try_from(encoded.as_bytes().to_vec())
                    .unwrap()
            )
            .unwrap()
        );
        assert_eq!(
            cxs::encode(&opaque).unwrap(),
            cxs::encode(&encoded).unwrap()
        );
    }

    /// The wire form is a length prefix, then the value's encoding, and it
    /// reads back as the same bytes.
    #[test]
    fn writes_a_length_prefix_then_the_value() {
        let encoded = Encoded::new(&7u64).unwrap();
        let value = cxs::encode(&7u64).unwrap();
        let wire = cxs::encode(&encoded).unwrap();
        let mut expected =
            cxs::encode(&u32::try_from(value.len()).unwrap()).unwrap();
        expected.extend(&value);
        assert_eq!(wire, expected);
        let read: Encoded<u64> = cxs::decode(&wire).unwrap();
        assert_eq!(read, encoded);
        assert_eq!(read.decode().unwrap(), 7u64);
    }

    #[test]
    fn decode_rejects_bytes_left_over() {
        let mut bytes = cxs::encode(&7u64).unwrap();
        bytes.push(0);
        let encoded = Encoded::<u64>::from_bytes(bytes.try_into().unwrap());
        assert!(encoded.decode().is_err());
    }

    #[test]
    fn spec_records_the_inner_type() {
        assert_eq!(
            type_ref::<Encoded<u64>>(),
            ContractTypeView::Encoded(&ContractTypeView::U64)
        );
        assert_eq!(
            type_ref::<Encoded<Opaque>>(),
            ContractTypeView::Encoded(&ContractTypeView::Opaque)
        );
    }
}
