//! A type library with a `macro_rules!` macro that passes this crate's
//! types, written with `$crate`, to a macro of the invoking crate.
//!
//! `$crate` must resolve to this crate wherever the tokens go. The invoking
//! crate's macro applies `#[contract_type]` and `#[contract]`, so the call
//! site of those macros is in the invoking crate. The contract and spec
//! macros must keep the original resolution in every item they generate,
//! including the items that only build for RV32. `macro_types_user`
//! invokes the macro and builds for RV32.

#![cfg_attr(not(feature = "dev"), no_std)]

use thruput_sdk::*;

/// A field type that the invoking crate does not import.
#[contract_type]
pub struct Amount {
    pub value: u64,
}

/// Calls `$callback!` with the path of [`Amount`].
#[macro_export]
macro_rules! with_amount_type {
    ($callback:ident) => {
        $callback!($crate::Amount);
    };
}
