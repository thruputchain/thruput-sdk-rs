#![no_std]
#![no_main]

extern crate thruput_token_controls_if;

thruput_sdk::export_interface_spec!(thruput_token_controls_if::TokenAdmin);
thruput_sdk::export_interface_spec!(
    thruput_token_controls_if::TokenAuthorization
);
thruput_sdk::export_interface_spec!(thruput_token_controls_if::TokenClawback);
thruput_sdk::export_interface_spec!(thruput_token_controls_if::TokenBurn);
