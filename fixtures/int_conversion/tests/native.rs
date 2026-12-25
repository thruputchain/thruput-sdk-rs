//! The contract on the host, where `usize` is 64 bits and overflow checks
//! are on.

mod common;
use common::*;
use int_conversion::IntConversionClient;

#[test]
fn native_conversions() {
    thruput_sdk::client_test(
        int_conversion::register_mock_contract,
        |c: &IntConversionClient| check(c, false),
    );
}
