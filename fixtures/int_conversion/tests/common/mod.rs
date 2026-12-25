//! The calls both tests make, and what each returns natively and on the
//! guest.

use int_conversion::{IntConversionClient, OutOfRange};
use thruput_sdk::*;

/// Does not fit in 32 bits; its low 32 bits are 5.
pub const WIDE: u64 = 0x1_0000_0005;

/// Asserts that `result` is the contract's [`OutOfRange`] exception.
#[track_caller]
pub fn assert_out_of_range<T: core::fmt::Debug>(result: Result<T, CallError>) {
    match result {
        Err(e) => match_exn!(e, {
            OutOfRange => {},
            _ => panic!("expected OutOfRange, got {e:?}"),
        }),
        Ok(v) => panic!("expected OutOfRange, got Ok({v:?})"),
    }
}

/// Asserts that `result` is a fault: a panic, or a trap on the guest.
#[track_caller]
pub fn assert_fault<T: core::fmt::Debug>(result: Result<T, CallError>) {
    match result {
        Err(CallError::Fault(_)) => {}
        r => panic!("expected a fault, got {r:?}"),
    }
}

/// Makes every call. `guest` is true for the rv32 artifact, where `usize`
/// is 32 bits.
pub fn check(c: &IntConversionClient, guest: bool) {
    // A silent narrowing keeps the low bits; a clamp keeps the maximum.
    assert_eq!(c.narrow_as(WIDE), 5);
    assert_eq!(c.narrow_or_max(WIDE), u32::MAX);

    // A checked narrowing returns the value, or throws.
    assert_eq!(c.try_narrow_or_throw(7), Ok(7));
    assert_out_of_range(c.try_narrow_or_throw(WIDE));

    // A 256-bit intermediate converts to an `i128` amount, or throws.
    let max = U256::from(i128::MAX as u128);
    assert_eq!(c.amount_or_throw(max), i128::MAX);
    assert_out_of_range(c.try_amount_or_throw(max + U256::ONE));

    // `usize` differs between the host and the guest.
    if guest {
        assert_eq!(c.through_usize_as(WIDE), 5);
        assert_out_of_range(c.try_through_usize_or_throw(WIDE));
    } else {
        assert_eq!(c.through_usize_as(WIDE), WIDE);
        assert_eq!(c.try_through_usize_or_throw(WIDE), Ok(WIDE));
    }

    // Overflow faults in both, given overflow checks in the release profile.
    assert_eq!(c.abs(-3), 3);
    assert_fault(c.try_abs(i32::MIN));
    assert_eq!(c.unsigned_abs(i32::MIN), 1 << 31);
    assert_eq!(c.neg(-3), 3);
    assert_fault(c.try_neg(i128::MIN));
    assert_eq!(c.add(1, 2), 3);
    assert_fault(c.try_add(u64::MAX, 1));
}
