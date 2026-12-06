//! A #[contract] trait's associated type is one type that each
//! implementation chooses: it takes no default and no #[cfg]. A signature
//! names `Self` only through the trait's own associated types, and only as
//! `Self::X`: a supertrait's, or one projected through another trait, is known
//! only to an implementation.
#![allow(unexpected_cfgs)]

use thruput_sdk::*;

#[contract]
pub trait Defaulted {
    type Asset = u32;

    fn ping(&self) -> u32;
}

#[contract]
pub trait Conditional {
    #[cfg(feature = "a")]
    type Asset;

    fn ping(&self) -> u32;
}

pub trait Policy {
    type Grant;
}

#[contract]
pub trait Vault: Policy<Grant = u64> {
    type Asset;

    fn policy(&self) -> Encoded<<Self as Policy>::Grant>;
}

#[contract]
pub trait Ledger {
    type Asset: Policy;

    fn grant(&self) -> Encoded<<Self::Asset as Policy>::Grant>;
}

fn main() {}
