//! Invoking a deployed contract from off-chain code.
//!
//! The items live in [`thruput_remote`], on a version line of their own, so
//! that an invoker built against one protocol version can drive proxies that
//! an SDK on another generated. They are re-exported here, and from
//! `thruput_sdk::remote`, at their existing paths.

pub use thruput_remote::{MethodEffect, RemoteInvoker, RemoteMethod};
