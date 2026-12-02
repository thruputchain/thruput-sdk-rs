//! Per-frame choice of the mock contract code that runs a call.
//!
//! Without a router, a call into an address runs the entrypoints of the mock
//! deployed there. A [`MockRouter`] installed with
//! [`TestEnvironment::set_mock_router`](crate::test_environment::TestEnvironment::set_mock_router)
//! can name another registered mock instead, each time a call enters a mock
//! contract. Tests use it to model platform features that change an
//! address's code within a transaction, which the setup deployment path
//! (effective from the next block) cannot express.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use thruput_xdr::types::SHA256Hash;

use crate::mock_contract::MockContractInner;

/// Chooses which registered mock runs each call into a mock contract.
///
/// Both methods run inside the callee's frame, before and after its
/// entrypoint, so syscalls see the callee's address, storage and
/// transaction. They may make syscalls and contract calls; calls the router
/// makes into mock contracts are routed too. A throw or panic out of
/// [`enter`](Self::enter) fails the call as one out of the entrypoint would.
pub trait MockRouter: Send + Sync {
    /// Return the hash of the registered mock whose entrypoints run this
    /// call. `deployed` is the hash of the mock deployed at the callee's
    /// address; return it to dispatch as usual.
    fn enter(&self, deployed: &SHA256Hash) -> SHA256Hash;

    /// Called after the routed entrypoint returns, whatever its outcome, for
    /// each call whose [`enter`](Self::enter) returned. Calls nest, so exits
    /// pair with enters in last-in, first-out order.
    fn exit(&self) {}
}

/// Mock lookup and router shared by an environment and its mock contracts.
#[derive(Default)]
pub(crate) struct MockDispatch {
    router: Mutex<Option<Arc<dyn MockRouter>>>,
    /// Registered mocks by hash. The environment owns the pointees and
    /// outlives every call that dispatches through this table.
    mocks: Mutex<HashMap<[u8; 32], usize>>,
}

impl MockDispatch {
    pub(crate) fn add(
        &self,
        hash: &SHA256Hash,
        inner: *mut MockContractInner,
    ) {
        self.mocks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(hash.into_inner(), inner as usize);
    }

    pub(crate) fn get(
        &self,
        hash: &SHA256Hash,
    ) -> Option<*mut MockContractInner> {
        self.mocks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&hash.into_inner())
            .map(|&inner| inner as *mut MockContractInner)
    }

    pub(crate) fn set_router(&self, router: Option<Arc<dyn MockRouter>>) {
        *self.router.lock().unwrap_or_else(PoisonError::into_inner) = router;
    }

    /// The installed router, cloned out so no lock is held while it or the
    /// entrypoint runs; both may re-enter dispatch.
    pub(crate) fn router(&self) -> Option<Arc<dyn MockRouter>> {
        self.router
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
