#![allow(clippy::len_without_is_empty)]
#![allow(clippy::new_without_default)]

//! Maybe-uninitialized buffers of static size
use core::mem::MaybeUninit as MU;

/// A buffer with an unsafe interface for initializing.
///
/// This is the SDK's single fixed-capacity byte buffer: under `alloc` the
/// scratch/return buffers are a heap `Vec`, but in the no-alloc guest they
/// are all `MUBuf`. Its surface is a deliberate subset of the `Vec`
/// interface so the same call sites work against either.
pub struct MUBuf<const SIZE: usize> {
    buf: [MU<u8>; SIZE],
    len: usize,
}

impl<const SIZE: usize> MUBuf<SIZE> {
    /// Create an uninitialized buffer
    pub const fn new() -> Self {
        Self {
            len: 0,
            buf: [const { MU::uninit() }; SIZE],
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    /// The fixed capacity. Mirrors `Vec::capacity` so receive paths can bound
    /// the host-reported length the same way under both buffer types.
    pub const fn capacity(&self) -> usize {
        SIZE
    }

    /// Reset the logical length to zero. The backing bytes are left as-is
    /// (they are `MaybeUninit` and gated by `len`).
    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// The unused tail of the buffer, after the initialized region. Mirrors
    /// `Vec::spare_capacity_mut`: it starts at `len`, not at 0, so a caller
    /// that fills it from the start and then calls [`set_len`](Self::set_len)
    /// with the byte count must [`clear`](Self::clear) first.
    pub fn spare_capacity_mut(&mut self) -> &mut [MU<u8>] {
        debug_assert!(self.len <= SIZE);
        // SAFETY: `len <= SIZE` always holds; see `set_len`.
        unsafe { self.buf.get_unchecked_mut(self.len..) }
    }

    /// Append `other` after the initialized region. Returns `Err(())` if it
    /// would overflow the fixed capacity (signature mirrors `heapless::Vec`).
    #[allow(clippy::result_unit_err)]
    pub fn extend_from_slice(&mut self, other: &[u8]) -> Result<(), ()> {
        let end = self.len + other.len();
        if end > SIZE {
            return Err(());
        }
        for (dst, &src) in self.buf[self.len..end].iter_mut().zip(other) {
            dst.write(src);
        }
        self.len = end;
        Ok(())
    }

    /// The initialized portion as a byte slice. Alias for `AsRef` so call
    /// sites can use `as_slice()` uniformly with `Vec`.
    pub fn as_slice(&self) -> &[u8] {
        self.as_ref()
    }

    /// Assert that all elements up to `len - 1` have been initialized
    ///
    /// # Safety
    ///
    /// `len` must be at most `SIZE`, and the first `len` bytes must be
    /// initialized before any use of `as_ref`. [`as_ref`](AsRef::as_ref) and
    /// [`spare_capacity_mut`](Self::spare_capacity_mut) index without a
    /// bounds check on the strength of the first condition.
    pub unsafe fn set_len(&mut self, len: usize) {
        debug_assert!(len <= SIZE, "MUBuf::set_len past capacity");
        self.len = len;
    }
}

impl<const SIZE: usize> Default for MUBuf<SIZE> {
    fn default() -> Self {
        Self::new()
    }
}

// Compare/format by the initialized region only, so `MUBuf` is a drop-in for
// the heap `Vec` that backs `ScratchBuf` under `alloc` (needed by the
// `#[derive(Debug, PartialEq)]` on `ContractError` in
// `crate::call::contract_result`, whose `Abort` variant holds an `AbortBuf`
// — a `ScratchBuf`, i.e. this `MUBuf` in the no-alloc guest).
impl<const SIZE: usize> PartialEq for MUBuf<SIZE> {
    fn eq(&self, other: &Self) -> bool {
        self.as_ref() == other.as_ref()
    }
}

impl<const SIZE: usize> Eq for MUBuf<SIZE> {}

impl<const SIZE: usize> core::fmt::Debug for MUBuf<SIZE> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(self.as_ref(), f)
    }
}

impl<const SIZE: usize> AsRef<[u8]> for MUBuf<SIZE> {
    // Get a reference to the filled/initialized portion of the buffer
    fn as_ref(&self) -> &[u8] {
        debug_assert!(self.len <= SIZE);
        // SAFETY: `len <= SIZE`, and the first `len` bytes are initialized;
        // see `set_len`.
        unsafe { self.buf.get_unchecked(..self.len).assume_init_ref() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `spare_capacity_mut` is the tail after `len`, as for `Vec`; only
    /// `clear` exposes the whole buffer again.
    #[test]
    #[should_panic(expected = "MUBuf::set_len past capacity")]
    #[cfg(debug_assertions)]
    fn set_len_past_capacity_is_caught_in_debug_builds() {
        let mut buf = MUBuf::<4>::new();
        // Breaks the contract on purpose: the debug assertion must catch
        // it before `as_ref` could read past the buffer.
        unsafe { buf.set_len(5) };
    }

    #[test]
    fn spare_capacity_starts_after_initialized_region() {
        let mut buf = MUBuf::<8>::new();
        assert_eq!(buf.spare_capacity_mut().len(), 8);
        buf.extend_from_slice(&[1, 2, 3]).unwrap();
        assert_eq!(buf.spare_capacity_mut().len(), 5);
        buf.clear();
        assert_eq!(buf.spare_capacity_mut().len(), 8);
    }
}
