//! RV32 binary wrapper for the host-only time conversion negative fixture.
//! Its library does not compile for the guest, so this never links.

#![no_std]
#![no_main]

extern crate host_time_conversion;
