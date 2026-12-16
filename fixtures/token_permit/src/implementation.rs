//! Token state and signed grant entrypoints.

use thruput_sdk::signer::Signed;
use thruput_sdk::storage::deletable::Deletable;
use thruput_sdk::storage::{Balance, Map, Value};
use thruput_sdk::*;
use thruput_token_if::{
    AllowanceChangeEvent, AllowanceDeleteEvent, Amount, Difference, MintEvent,
    Token, TokenError, TransferEvent, check_amount,
};
use thruput_token_permit_if::{
    DeleteAllowanceGrant, PermitGrant, TokenPermit, TokenPermitError,
};

type Allowance = thruput_sdk::storage::NNInt;

#[thruput_sdk::storage]
#[cfg_attr(feature = "dev", derive(Debug))]
pub struct PermitToken {
    administrator: Value<ContractAddress>,
    balances: Map<ContractAddress, Balance>,
    allowances: Map<ContractAddress, Map<ContractAddress, Allowance>>,
    total_supply: Balance,
}

impl PermitToken {
    // Internal helpers. None of these check authorization.

    fn _lazy_increase_balance(
        &mut self,
        owner: &ContractAddress,
        amount: Amount,
    ) {
        self.balances
            .at_mut(owner)
            .try_lazy_increase(amount)
            .unwrap_or_else(|_| throw(TokenError::TooLarge));
    }

    fn _decrease_balance(&mut self, owner: &ContractAddress, amount: Amount) {
        self.balances
            .at_mut(owner)
            .try_decrease(amount)
            .unwrap_or_else(|_| throw(TokenError::TooLarge));
    }

    fn _adjust_allowance(
        &mut self,
        owner: &ContractAddress,
        spender: &ContractAddress,
        diff: Difference,
    ) {
        let mut owner_allowances = self.allowances.at_mut(owner);
        let mut allowance = owner_allowances.at_mut(spender);
        allowance
            .try_strict_inc(diff)
            .unwrap_or_else(|_| throw(TokenError::TooLarge));
    }

    fn _delete_allowance(
        &mut self,
        owner: &ContractAddress,
        spender: &ContractAddress,
    ) {
        let remaining = self.allowance(owner, spender);
        self.allowances
            .at_mut(owner)
            .at_mut(spender)
            .delete_exclusive();
        AllowanceDeleteEvent::new(owner, spender, remaining).log();
    }

    fn _move(
        &mut self,
        owner: &ContractAddress,
        receiver: &ContractAddress,
        amount: Amount,
    ) {
        check_amount(amount);
        self._decrease_balance(owner, amount);
        self._lazy_increase_balance(receiver, amount);

        TransferEvent::new(owner, receiver, amount).log();
    }
}

#[contract]
impl Token for PermitToken {
    fn transfer(&mut self, receiver: &ContractAddress, amount: Amount) {
        let owner = get_caller();
        self._move(&owner, receiver, amount);
    }

    fn transfer_from(
        &mut self,
        owner: &ContractAddress,
        receiver: &ContractAddress,
        amount: Amount,
    ) {
        check_amount(amount);
        let spender = get_caller();
        self._adjust_allowance(owner, &spender, -amount);
        self._move(owner, receiver, amount);
    }

    fn adjust_allowance(
        &mut self,
        spender: &ContractAddress,
        difference: Difference,
    ) {
        let owner = get_caller();
        let mut allowances = self.allowances.at_mut(&owner);
        let mut allowance = allowances.at_mut(spender);
        allowance
            .try_strict_inc(difference)
            .unwrap_or_else(|_| throw(TokenError::TooLarge));
        AllowanceChangeEvent::new(&owner, spender, difference).log();
    }

    fn delete_allowance(&mut self, spender: &ContractAddress) {
        self._delete_allowance(&get_caller(), spender);
    }

    fn allowance(
        &self,
        owner: &ContractAddress,
        spender: &ContractAddress,
    ) -> Amount {
        self.allowances
            .at(owner)
            .at(spender)
            .try_get()
            .none_if_missing()
            .unwrap_or(0) as Amount
    }

    fn get_balance_of(&self, addr: &ContractAddress) -> Amount {
        self.balances.at(addr).get()
    }

    fn get_balance(&self) -> Amount {
        let owner = get_caller();
        self.balances.at(&owner).get()
    }

    fn total_supply(&self) -> Amount {
        self.total_supply.get()
    }
}

#[contract]
impl thruput_token_if::TokenBalanceCleanup for PermitToken {
    fn delete_balance(&mut self) {
        let owner = get_caller();
        let mut balance = self.balances.at_mut(&owner);
        ensure(balance.get() == 0, TokenError::BalanceNotZero);
        balance.delete_exclusive();
    }
}

// The owner of a grant is whoever minted it. `consume` reports that address
// from the runtime, so it is the one fact about a grant the submitter cannot
// choose; the grant's payload says the rest. Reaching this contract at all
// already proves the grant was minted for it.
#[contract]
impl TokenPermit for PermitToken {
    fn transfer_from_signed(
        &mut self,
        grant: Signed<PermitGrant>,
        receiver: &ContractAddress,
        amount: Amount,
    ) {
        let (grant, owner) = grant.consume();
        // The grant names who may spend it and how much; the caller must be
        // them, asking for no more. No allowance is written, so this is the
        // whole authorization check.
        if get_caller() != grant.spender {
            throw(TokenPermitError::NotSpender);
        }
        if amount > grant.amount {
            throw(TokenPermitError::ExceedsGrant);
        }
        self._move(&owner, receiver, amount);
    }

    fn increase_allowance_signed(&mut self, grant: Signed<PermitGrant>) {
        let (grant, owner) = grant.consume();
        let difference = check_amount(grant.amount);
        self._adjust_allowance(&owner, &grant.spender, difference);
        AllowanceChangeEvent::new(&owner, &grant.spender, difference).log();
    }

    fn delete_allowance_signed(
        &mut self,
        grant: Signed<DeleteAllowanceGrant>,
    ) {
        let (grant, owner) = grant.consume();
        self._delete_allowance(&owner, &grant.spender);
    }
}

#[contract]
impl thruput_token_if::TokenMint for PermitToken {
    fn mint(&mut self, receiver: &ContractAddress, amount: Amount) {
        check_amount(amount);
        ensure(
            get_caller() == self.administrator.get(),
            TokenError::MustBeContractOwner,
        );
        // Establish the checked supply bound first. Once it holds, the lazy
        // receiver increase cannot overflow an individual balance.
        self.total_supply
            .try_increase(amount)
            .unwrap_or_else(|_| throw(TokenError::TooLarge));
        self._lazy_increase_balance(receiver, amount);

        MintEvent::new(receiver, amount).log();
    }
}

#[contract(version = "0.1.0", throws = TokenError)]
pub trait FixtureInit {
    fn initialize(&mut self, administrator: &ContractAddress);
}
#[contract]
impl FixtureInit for PermitToken {
    fn initialize(&mut self, administrator: &ContractAddress) {
        if self.administrator.try_get().none_if_missing().is_some() {
            throw(TokenError::AlreadyInitialized);
        }
        self.administrator.set(administrator);
    }
}
thruput_interface_discovery_if::impl_interface_discovery!();
