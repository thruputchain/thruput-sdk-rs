//! Regression fixture: contract code that names a dependency's type through
//! `$crate`, which this crate's macro receives from the dependency's macro.
//!
//! This crate does not import `Amount`. If a macro gives the `$crate` token
//! the call-site span, `$crate` resolves to this crate and the RV32 build
//! cannot find `Amount`. See `macro_types_if`.

#![cfg_attr(not(feature = "dev"), no_std)]

thruput_sdk::declare_mock_contract!();

use thruput_sdk::*;

pub struct Contract;

// `tt` passes the type on as plain tokens. A `ty` fragment would reach the
// contract macros as one opaque group.
macro_rules! declare {
    ($($amount:tt)*) => {
        #[contract_type]
        pub struct Receipt {
            pub amount: $($amount)*,
        }

        #[contract]
        impl Contract {
            pub fn amount(receipt: Receipt, extra: $($amount)*) -> u64 {
                receipt.amount.value + extra.value
            }
        }
    };
}

macro_types_if::with_amount_type!(declare);
