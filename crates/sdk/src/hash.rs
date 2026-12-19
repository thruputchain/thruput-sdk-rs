//! Hash trait

use crate::crypto::{SHA256Hash, sha256};
use crate::{FaultString, HandlingError, library_throw};

/// SHA-256 of a value's CXS encoding.
///
/// The blanket impl covers every [`WriteXDR`](xdrs::WriteXDR) type: it encodes
/// the value into the shared scratch buffer and hashes the bytes. Under the
/// `alloc` feature the scratch grows to fit, so there is no size limit. In the
/// no-alloc guest the scratch is a fixed [`SCRATCH_MAX`](crate::internal::SCRATCH_MAX)
/// (4 KiB) buffer; a value whose encoding exceeds it throws
/// [`HandlingError::EncodingException`] (a non-returning library exception),
/// matching how terminal returns and aborts handle the same overflow.
pub trait Hash {
    fn hash(&self) -> SHA256Hash;
}

// We encode the whole value into the shared scratch buffer before hashing.
// TODO: Use the incremental-hashing interface.
impl<T> Hash for T
where
    T: xdrs::WriteXDR,
{
    fn hash(&self) -> SHA256Hash {
        crate::call::with_scratch(|buf| {
            crate::internal::encode_scratch(buf, self).unwrap_or_else(|e| {
                library_throw(HandlingError::EncodingException(
                    FaultString::via_display(&e),
                ))
            });
            sha256(buf.as_slice())
        })
    }
}

/// SHA-256 of `prefix || cxs(value)`, streamed through a VM [`Hasher`].
///
/// Unlike [`Hash`], no buffer holds the encoding: each piece goes to the
/// hasher as it is written, one update per field. So the value's size is not
/// limited by the scratch buffer, and hashing it allocates nothing, which
/// matters to a guest whose allocator never frees.
///
/// Every byte comes from `xdrs`'s own CXS writer: scalars are encoded by
/// [`IntoBufWriter`](xdrs::cxs::into_buf_writer::IntoBufWriter) into a
/// 9-byte buffer, the longest CXS scalar. A value that will not encode, such
/// as a `BytesM` over its bound, throws [`HandlingError::EncodingException`]
/// as [`Hash`] does.
//
// TODO: `Hash` could use this too, in place of the scratch buffer.
pub(crate) fn sha256_prefixed_cxs<T>(prefix: &[u8], value: &T) -> SHA256Hash
where
    T: xdrs::WriteXDR + ?Sized,
{
    let mut writer = HashWriter(crate::Hasher::new());
    writer.0.update(prefix);
    // The format parameter is a marker the writer ignores: it writes CXS.
    value.write_xdr::<(), _>(&mut writer).unwrap_or_else(|e| {
        library_throw(HandlingError::EncodingException(
            FaultString::via_display(&e),
        ))
    });
    writer.0.finish()
}

/// A CXS `Writer` whose output is hashed rather than stored.
struct HashWriter(crate::Hasher);

impl HashWriter {
    /// Hash what `write` writes to a CXS writer: one scalar.
    fn scalar(
        &mut self,
        write: impl FnOnce(
            &mut xdrs::cxs::into_buf_writer::IntoBufWriter<'_>,
        ) -> xdrs::WriteResult<()>,
    ) -> xdrs::WriteResult<()> {
        use core::mem::MaybeUninit;
        let mut bytes = [MaybeUninit::<u8>::uninit(); 9];
        let mut cxs =
            xdrs::cxs::into_buf_writer::IntoBufWriter::new(&mut bytes);
        write(&mut cxs)?;
        let written = cxs.written();
        // SAFETY: the writer initializes every byte it counts.
        let bytes = unsafe {
            core::slice::from_raw_parts(bytes.as_ptr() as *const u8, written)
        };
        self.0.update(bytes);
        Ok(())
    }
}

impl<F> xdrs::Writer<F> for HashWriter {
    fn write_opaque_fixed(&mut self, bytes: &[u8]) -> xdrs::WriteResult<()> {
        self.0.update(bytes);
        Ok(())
    }

    fn write_opaque_unpadded(
        &mut self,
        bytes: &[u8],
    ) -> xdrs::WriteResult<()> {
        self.0.update(bytes);
        Ok(())
    }

    // CXS does not pad opaques.
    fn write_opaque_padding(&mut self, _len: usize) -> xdrs::WriteResult<()> {
        Ok(())
    }

    // CXS writes a variable opaque as its length, as a `u32`, then its
    // bytes.
    fn write_opaque_variable(
        &mut self,
        bytes: &[u8],
    ) -> xdrs::WriteResult<()> {
        let len = u32::try_from(bytes.len())
            .map_err(|_| xdrs::WriteError::InvalidArrayLength)?;
        xdrs::Writer::<F>::write_u32(self, len)?;
        self.0.update(bytes);
        Ok(())
    }

    fn write_i64(&mut self, n: i64) -> xdrs::WriteResult<()> {
        self.scalar(|w| xdrs::Writer::write_i64(w, n))
    }

    fn write_i32(&mut self, n: i32) -> xdrs::WriteResult<()> {
        self.scalar(|w| xdrs::Writer::write_i32(w, n))
    }

    fn write_i16(&mut self, n: i16) -> xdrs::WriteResult<()> {
        self.scalar(|w| xdrs::Writer::write_i16(w, n))
    }

    fn write_u64(&mut self, n: u64) -> xdrs::WriteResult<()> {
        self.scalar(|w| xdrs::Writer::write_u64(w, n))
    }

    fn write_u32(&mut self, n: u32) -> xdrs::WriteResult<()> {
        self.scalar(|w| xdrs::Writer::write_u32(w, n))
    }

    fn write_u16(&mut self, n: u16) -> xdrs::WriteResult<()> {
        self.scalar(|w| xdrs::Writer::write_u16(w, n))
    }

    fn write_bool(&mut self, b: bool) -> xdrs::WriteResult<()> {
        self.scalar(|w| xdrs::Writer::write_bool(w, b))
    }

    fn write_f32(&mut self, n: f32) -> xdrs::WriteResult<()> {
        self.scalar(|w| xdrs::Writer::write_f32(w, n))
    }

    fn write_f64(&mut self, n: f64) -> xdrs::WriteResult<()> {
        self.scalar(|w| xdrs::Writer::write_f64(w, n))
    }
}
