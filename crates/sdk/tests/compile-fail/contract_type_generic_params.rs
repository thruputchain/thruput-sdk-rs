//! A generic contract type takes plain type parameters only: the macros
//! bound the field types that use a parameter, so a parameter needs no
//! bounds of its own, and the spec has no way to record lifetimes, const
//! parameters or defaults.

use thruput_sdk::*;

#[contract_type]
pub struct Bounded<T: Clone> {
    pub value: T,
}

#[contract_type]
pub struct Defaulted<T = u32> {
    pub value: T,
}

#[contract_type]
pub struct Constrained<T>
where
    T: Clone,
{
    pub value: T,
}

#[contract_type]
pub struct Borrowed<'a> {
    pub value: &'a str,
}

#[contract_type]
pub struct Fixed<const N: usize> {
    pub value: [u8; N],
}

#[contract_type]
pub enum Either<L: Clone, R> {
    Left(L) = 0,
    Right(R) = 1,
}

fn main() {}
