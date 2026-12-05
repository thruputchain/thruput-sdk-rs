//! What a contract call's arguments and return value must be.
//!
//! [`try_call_raw_with`](super::try_call_raw_with), which every generated
//! client calls, bounds its arguments and return value by these traits, so a
//! type that cannot be sent fails at the client method with these messages.

use crate::xdr::{ReadXDROwned, WriteXDR};
use crate::{CollectAuthHandles, ReceiveAuthHandles};

/// A type that can be a contract call's argument: it has a value encoding,
/// and any auth tokens it holds can be sent with it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be a contract call argument: it has no value \
               encoding",
    label = "not a contract value",
    note = "a `#[contract]` trait's client sees each associated type as \
            `Opaque`, which has no value encoding: use an associated type \
            only inside `Encoded<..>` or `Signed<..>`; a type of your own \
            becomes a contract value with `#[contract_type]`"
)]
pub trait CallArg: WriteXDR + CollectAuthHandles {}

impl<T: WriteXDR + CollectAuthHandles + ?Sized> CallArg for T {}

/// A type that can be a contract call's return value: it has a value
/// encoding, and any auth tokens it holds can be received with it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be a contract call's return value: it has no \
               value encoding",
    label = "not a contract value",
    note = "a `#[contract]` trait's client sees each associated type as \
            `Opaque`, which has no value encoding: use an associated type \
            only inside `Encoded<..>` or `Signed<..>`; a type of your own \
            becomes a contract value with `#[contract_type]`"
)]
pub trait CallReturn: ReadXDROwned + ReceiveAuthHandles {}

impl<T: ReadXDROwned + ReceiveAuthHandles> CallReturn for T {}
