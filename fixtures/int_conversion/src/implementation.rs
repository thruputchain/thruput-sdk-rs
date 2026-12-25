use thruput_sdk::*;

/// The value does not fit the type the method converts it to.
#[contract_exception]
pub struct OutOfRange;

pub struct IntConversion;

#[contract(client = IntConversionClient, throws(OutOfRange))]
impl IntConversion {
    /// `x as u32`: keeps the low 32 bits.
    pub fn narrow_as(x: u64) -> u32 {
        x as u32
    }

    /// `u32::try_from(x).or_throw(..)`: throws [`OutOfRange`] when `x` does
    /// not fit.
    pub fn narrow_or_throw(x: u64) -> u32 {
        u32::try_from(x).or_throw(OutOfRange)
    }

    /// `u32::try_from(x).unwrap_or(u32::MAX)`: clamps to `u32::MAX`.
    pub fn narrow_or_max(x: u64) -> u32 {
        u32::try_from(x).unwrap_or(u32::MAX)
    }

    /// `i128::try_from(x).or_throw(..)`: an amount computed in 256 bits.
    pub fn amount_or_throw(x: U256) -> i128 {
        i128::try_from(x).or_throw(OutOfRange)
    }

    /// `x as usize`, widened back: `usize` is 32 bits on the guest.
    pub fn through_usize_as(x: u64) -> u64 {
        x as usize as u64
    }

    /// `usize::try_from(x).or_throw(..)`, widened back.
    pub fn through_usize_or_throw(x: u64) -> u64 {
        usize::try_from(x).or_throw(OutOfRange) as u64
    }

    /// `x.abs()`: overflows for `i32::MIN`.
    pub fn abs(x: i32) -> i32 {
        x.abs()
    }

    /// `x.unsigned_abs()`: defined for every `i32`.
    pub fn unsigned_abs(x: i32) -> u32 {
        x.unsigned_abs()
    }

    /// `-x`: overflows for `i128::MIN`.
    pub fn neg(x: i128) -> i128 {
        -x
    }

    /// `a + b`: overflows past `u64::MAX`.
    pub fn add(a: u64, b: u64) -> u64 {
        a + b
    }
}
