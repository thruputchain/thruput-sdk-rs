use thruput_erc20_if::{Amount, ERC20Client};
use thruput_sdk::exn::NoneIfMissing;
use thruput_sdk::storage::Value;
use thruput_sdk::types::genesis_addresses::ADDRESS_NATIVE_TOKEN;
use thruput_sdk::*;

#[contract_exception]
pub enum ProbeError {
    /// Thrown deliberately after a replacement request.
    Thrown = 1,
}

#[derive(Debug)]
#[thruput_sdk::storage]
pub struct ReplacementProbe {
    /// Written by ordinary operations, never exclusively.
    marker: Value<u32>,
    /// Written and read explicitly, to show which state each code sees.
    saved: Value<u32>,
}

#[contract(throws = ProbeError, client = ReplacementProbeClient)]
impl ReplacementProbe {
    /// Request a replacement and return the current hash afterwards.
    pub fn replace(&mut self, code: SHA256Hash) -> SHA256Hash {
        replace_current_contract(&code);
        get_current_contract_hash()
    }

    /// Request two replacements in one call.
    pub fn replace_twice(&mut self, first: SHA256Hash, second: SHA256Hash) {
        replace_current_contract(&first);
        replace_current_contract(&second);
    }

    /// Request a replacement, then abort.
    pub fn replace_then_throw(&mut self, code: SHA256Hash) {
        replace_current_contract(&code);
        throw(ProbeError::Thrown)
    }

    /// Have `inner` request its own replacement and abort. Catch the abort
    /// so this transaction still commits. Returns whether `inner` aborted.
    pub fn replace_in_caught_call(
        &mut self,
        inner: ContractAddress,
        code: SHA256Hash,
    ) -> bool {
        self.marker.set(&1);
        ReplacementProbeClient::new(&inner)
            .try_replace_then_throw(code)
            .is_err()
    }

    /// The variant of the code that is running.
    #[contract(effect = "readOnly")]
    pub fn variant(&self) -> u32 {
        crate::VARIANT
    }

    /// An ordinary non-exclusive write.
    pub fn touch(&mut self) {
        self.marker.set(&1);
    }

    #[contract(effect = "readOnly")]
    pub fn current_hash(&self) -> SHA256Hash {
        get_current_contract_hash()
    }

    #[contract(effect = "readOnly")]
    pub fn hash_of(&self, address: ContractAddress) -> Option<SHA256Hash> {
        get_contract_hash(&address)
    }

    pub fn save(&mut self, value: u32) {
        self.saved.set(&value);
    }

    #[contract(effect = "readOnly")]
    pub fn saved(&self) -> Option<u32> {
        self.saved.try_get().none_if_missing()
    }

    /// Send native token from this contract's own balance.
    pub fn send(&mut self, receiver: ContractAddress, amount: Amount) {
        ERC20Client::new(&ADDRESS_NATIVE_TOKEN).transfer(&receiver, amount);
    }
}
