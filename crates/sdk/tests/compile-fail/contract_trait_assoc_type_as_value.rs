//! A caller that knows no implementation sees each associated type as
//! `Opaque`, which has no value encoding. So an associated type appears only
//! where the wire carries bytes, inside `Encoded<..>` or `Signed<..>`: as a
//! plain argument, the interface's client cannot encode it.
#![allow(unexpected_cfgs)]

use thruput_sdk::*;

#[contract]
pub trait Vault {
    type Asset;

    fn deposit(&mut self, asset: Self::Asset);
}

fn main() {}
