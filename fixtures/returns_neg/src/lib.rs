//! Negative `#[contract(returns = ...)]` fixture.
//!
//! A trait impl may record `Signed<T>` in place of its trait method's
//! `Signed<Opaque>` return. Each misuse below must fail the build with its
//! own error, which names the method, on the host as well as the guest, in
//! const eval:
//!
//! - `returns` on a trait method that does not return `Signed<Opaque>`;
//! - `returns` with a type that is not `Signed<T>` with a payload type:
//!   `u64`, and `Signed<Opaque>` itself.
//!
//! `raw_names` is valid and must report no error: its method is a raw
//! identifier, which the spec spells `r#mint`.

#![cfg_attr(not(feature = "dev"), no_std)]

thruput_sdk::declare_mock_contract!();

pub mod not_opaque {
    use thruput_sdk::signer::Signed;
    use thruput_sdk::*;

    pub struct Counter;

    #[contract]
    pub trait Count {
        fn count() -> u32;
    }

    #[contract]
    impl Count for Counter {
        #[contract(returns = Signed<u64>)]
        fn count() -> u32 {
            1
        }
    }
}

pub mod still_opaque {
    use thruput_sdk::signer::{Opaque, Signed};
    use thruput_sdk::*;

    pub struct Issuer;

    #[contract]
    pub trait Reissue {
        fn reissue() -> Signed<Opaque>;
    }

    #[contract]
    impl Reissue for Issuer {
        #[contract(returns = Signed<Opaque>)]
        fn reissue() -> Signed<Opaque> {
            unimplemented!()
        }
    }
}

pub mod raw_names {
    use thruput_sdk::signer::{Opaque, Signed};
    use thruput_sdk::*;

    pub struct Issuer;

    #[contract]
    pub trait Mint {
        fn r#mint() -> Signed<Opaque>;
    }

    #[contract]
    impl Mint for Issuer {
        #[contract(returns = Signed<u64>)]
        fn r#mint() -> Signed<Opaque> {
            unimplemented!()
        }
    }
}

pub mod not_signed {
    use thruput_sdk::signer::{Opaque, Signed};
    use thruput_sdk::*;

    pub struct Issuer;

    #[contract]
    pub trait Issue {
        fn issue() -> Signed<Opaque>;
    }

    #[contract]
    impl Issue for Issuer {
        #[contract(returns = u64)]
        fn issue() -> Signed<Opaque> {
            unimplemented!()
        }
    }
}
