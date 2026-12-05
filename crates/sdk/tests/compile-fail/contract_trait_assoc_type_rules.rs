//! A #[contract] trait's associated type is one type that each
//! implementation chooses: it takes no default and no #[cfg]. A signature
//! names `Self` only through the trait's own associated types: a supertrait's
//! is known only to an implementation.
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

fn main() {}
