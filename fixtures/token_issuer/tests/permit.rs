// Exercise the same signed-wallet consumer contract against the issuer token.
extern crate token_issuer as token_permit;
#[path = "../../token_permit/tests/shared/mod.rs"]
mod shared;

use thruput_sdk::ContractAddress;
fn initialize_token(address: &ContractAddress, admin: &ContractAddress) {
    token_issuer::IssuerInitClient::new(address).initialize(
        admin,
        "Test".try_into().unwrap(),
        "T".try_into().unwrap(),
        7,
        token_issuer::Policy {
            auth_required: false,
            auth_revocable: false,
            clawback_enabled: false,
        },
    );
}
