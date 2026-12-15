//! The shared tests against the lowered rv32 artifacts, which
//! `cargo gnaw build code_replacement code_replacement_b code_replacement_c`
//! writes. `CODE_REPLACEMENT{,_B,_C}_RV32_ARTIFACT` override their paths.
//!
//! Ignored until the executor provides the syscalls. While implementing them,
//! run `cargo test -p code_replacement --test rv32 -- --include-ignored`.

#[macro_use]
mod common;
use thruput_sdk::*;

// The test working directory is the fixture's package directory.
const ARTIFACTS: [(&str, &str); 3] = [
    (
        "CODE_REPLACEMENT_RV32_ARTIFACT",
        "../../target/thruput/code_replacement.rv32a",
    ),
    (
        "CODE_REPLACEMENT_B_RV32_ARTIFACT",
        "../../target/thruput/code_replacement_b.rv32a",
    ),
    (
        "CODE_REPLACEMENT_C_RV32_ARTIFACT",
        "../../target/thruput/code_replacement_c.rv32a",
    ),
];

fn setup() -> (TestEnvironmentHandle, [SHA256Hash; 3]) {
    let env = TestEnvironment::no_cost();
    let codes = ARTIFACTS.map(|(var, default)| {
        let path = std::env::var(var).unwrap_or_else(|_| default.into());
        env.setup_create_contract(&load_rv32_contract(&path))
    });
    (env, codes)
}

code_replacement_tests!(setup);
