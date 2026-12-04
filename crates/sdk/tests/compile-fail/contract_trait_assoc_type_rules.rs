//! A #[contract] trait's associated type is one type that each
//! implementation chooses: it takes no default and no #[cfg].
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

fn main() {}
