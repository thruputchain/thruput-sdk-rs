//! Multiply/divide in a plain test, with no transaction. Without the
//! `software-arithmetic` feature these are the runtime's host operations.

mod native;

use native::native;

use thruput_u256::{Rounding, U256, checked_mul_div_u128};

#[test]
fn mul_div_u128_matches_a_transaction() {
    let cases = [
        // Exact, and rounded down.
        (6, 7, 21, Some(2)),
        (7, 10, 4, Some(17)),
        // The widest product.
        (u128::MAX, u128::MAX, u128::MAX, Some(u128::MAX)),
        // A quotient past 128 bits, and a zero divisor.
        (u128::MAX, 3, 2, None),
        (1, 1, 0, None),
    ];
    let check = || {
        for (a, b, d, expected) in cases {
            assert_eq!(checked_mul_div_u128(a, b, d), expected);
        }
    };
    check();
    native(check);
}

#[test]
fn mul_div_u256_matches_a_transaction() {
    let small = |n| U256::from(n);
    let max = U256::MAX;
    let cases = [
        (
            small(6),
            small(7),
            small(21),
            Some(small(2)),
            Some(small(2)),
        ),
        (
            small(7),
            small(10),
            small(4),
            Some(small(17)),
            Some(small(18)),
        ),
        (max, max, max, Some(max), Some(max)),
        (max, small(3), small(2), None, None),
        (small(1), small(1), small(0), None, None),
    ];
    let check = || {
        for (x, y, d, floor, ceil) in cases {
            let rounded =
                |rounding| U256::checked_mul_div_rounding(x, y, d, rounding);
            assert_eq!(rounded(Rounding::Floor), floor);
            assert_eq!(rounded(Rounding::Ceil), ceil);
        }
    };
    check();
    native(check);
}

#[test]
fn square_roots_match_a_transaction() {
    let check = || {
        assert_eq!(U256::from(99).integer_sqrt(), U256::from(9));
        assert_eq!(
            U256::from(99).sqrt_rounding(Rounding::Ceil),
            U256::from(10)
        );
        assert_eq!(U256::MAX.integer_sqrt(), U256::from(u128::MAX));
    };
    check();
    native(check);
}
