//! The gadget's behaviour, with the contract as a native mock. See
//! `common` for the scenarios.

mod common;

scenario_tests!(common::Harness::native());
