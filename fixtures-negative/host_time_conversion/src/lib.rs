//! Negative fixture: a contract that turns a bare number into a timepoint.
//!
//! `TimePoint::from_unix_nanos` and `as_unix_nanos`, and
//! `BlockHeight::from_blocks` and `as_blocks`, are for hosts: a node, an
//! indexer, a test environment. They are compiled out of `riscv32` builds. A
//! contract reads the block's timepoint and height from the syscalls, takes
//! others as arguments or from storage, and derives the rest by arithmetic.
//!
//! This contract calls one all the same. It builds on the host, where native
//! tests run and the conversions exist to set a test's clock. gnaw's
//! `fixtures-negative:host-time-conversion` task asserts that its rv32
//! build fails and names the function.

#![cfg_attr(not(feature = "dev"), no_std)]

thruput_sdk::declare_mock_contract!();

use thruput_sdk::*;

pub struct DeadlineContract;

#[contract]
impl DeadlineContract {
    /// Whether the block is past a deadline given as Unix nanoseconds.
    pub fn expired(deadline_nanos: u64) -> bool {
        block::get_block_timepoint()
            > TimePoint::from_unix_nanos(deadline_nanos)
    }
}
