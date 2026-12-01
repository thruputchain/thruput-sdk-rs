//! The shared tests against native mock contracts.
//!
//! Ignored until the executor provides the syscalls. While implementing them,
//! run `cargo test -p code_replacement -- --include-ignored`.

#[macro_use]
mod common;
use thruput_sdk::*;

fn setup() -> (TestEnvironmentHandle, [SHA256Hash; 3]) {
    let env = TestEnvironment::no_cost();
    let codes = [
        *code_replacement::register_mock_contract(&env).as_hash(),
        *code_replacement_b::register_mock_contract(&env).as_hash(),
        *code_replacement_c::register_mock_contract(&env).as_hash(),
    ];
    (env, codes)
}

code_replacement_tests!(setup);
