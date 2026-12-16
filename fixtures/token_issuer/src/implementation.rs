use crate::*;
use thruput_sdk::block::get_block_height;
use thruput_sdk::signer::Signed;
use thruput_sdk::storage::{Balance, Deletable, Map, NNInt, Node, Value};
use thruput_sdk::*;

#[thruput_sdk::storage]
#[derive(thruput_sdk::Deletable)]
pub(crate) struct Allowance {
    amount: NNInt,
    expiry: Value<BlockHeight>,
}

#[thruput_sdk::storage]
pub struct TokenContract {
    settings: Value<Settings>,
    administrator: Value<ContractAddress>,
    mint_authority: Value<ContractAddress>,
    authorizations: Map<ContractAddress, Value<bool>>,
    balances: Map<ContractAddress, Balance>,
    allowances: Map<ContractAddress, Map<ContractAddress, Node<Allowance>>>,
    supply: Balance,
}

#[contract_type]
struct Settings {
    pub name: Name,
    pub symbol: Symbol,
    pub decimals: u32,
    pub policy: Policy,
}

impl TokenContract {
    fn settings(&self) -> Settings {
        self.settings
            .try_get()
            .none_if_missing()
            .unwrap_or_else(|| throw(TokenControlsError::NotInitialized))
    }
    fn require_admin(&self) {
        ensure(
            get_caller() == self.admin(),
            TokenControlsError::Unauthorized,
        );
    }
    fn require_holder(&self, id: &ContractAddress) {
        ensure(self.authorized(id), TokenControlsError::HolderNotAuthorized);
    }
    fn init(
        &mut self,
        administrator: &ContractAddress,
        minter: &ContractAddress,
        settings: &Settings,
    ) {
        ensure(
            self.settings.try_get().none_if_missing().is_none(),
            TokenError::AlreadyInitialized,
        );
        ensure(
            !settings.policy.clawback_enabled
                || settings.policy.auth_revocable,
            TokenControlsError::InvalidPolicy,
        );
        self.settings.set_exclusive(settings);
        self.administrator.set_exclusive(administrator);
        self.mint_authority.set_exclusive(minter);
    }

    fn adjust(
        &mut self,
        owner: &ContractAddress,
        spender: &ContractAddress,
        diff: Difference,
    ) {
        self.settings();
        self.allowances
            .at_mut(owner)
            .at_mut(spender)
            .amount
            .try_strict_inc(diff)
            .unwrap_or_else(|_| throw(TokenError::TooLarge));
    }
    fn allowance_is_live(
        &self,
        owner: &ContractAddress,
        spender: &ContractAddress,
    ) -> bool {
        self.allowances
            .at(owner)
            .at(spender)
            .expiry
            .try_get()
            .none_if_missing()
            .is_none_or(|until| get_block_height() <= until)
    }
    fn spend(
        &mut self,
        owner: &ContractAddress,
        spender: &ContractAddress,
        amount: Amount,
    ) {
        check_amount(amount);
        ensure(
            amount == 0 || self.allowance_is_live(owner, spender),
            TokenError::TooLarge,
        );
        self.adjust(owner, spender, -amount);
    }
    // The stored amount, whether or not it has expired.
    fn stored_allowance(
        &self,
        owner: &ContractAddress,
        spender: &ContractAddress,
    ) -> Amount {
        self.allowances
            .at(owner)
            .at(spender)
            .amount
            .try_get()
            .none_if_missing()
            .unwrap_or(0) as Amount
    }
    // Delete the stored allowance under an exclusive lock, returning the
    // amount removed.
    fn remove(
        &mut self,
        owner: &ContractAddress,
        spender: &ContractAddress,
    ) -> Difference {
        self.settings();
        let removed = self.stored_allowance(owner, spender);
        self.allowances
            .at_mut(owner)
            .at_mut(spender)
            .delete_exclusive();
        removed
    }
    fn delete(&mut self, owner: &ContractAddress, spender: &ContractAddress) {
        let removed = self.remove(owner, spender);
        AllowanceDeleteEvent::new(owner, spender, removed).log();
    }
    fn debit(&mut self, from: &ContractAddress, amount: Amount) {
        check_amount(amount);
        self.balances
            .at_mut(from)
            .try_decrease(amount)
            .unwrap_or_else(|_| throw(TokenError::TooLarge));
    }
    fn credit(&mut self, to: &ContractAddress, amount: Amount) {
        // Checked supply and conservation bound each holder's balance.
        self.balances
            .at_mut(to)
            .try_lazy_increase(amount)
            .unwrap_or_else(|_| throw(TokenError::TooLarge));
    }
    fn move_tokens(
        &mut self,
        from: &ContractAddress,
        to: &ContractAddress,
        amount: Amount,
    ) {
        self.require_holder(from);
        self.require_holder(to);
        self.debit(from, amount);
        self.credit(to, amount);
        TransferEvent::new(from, to, amount).log();
    }
    fn destroy(&mut self, from: &ContractAddress, amount: Amount) {
        self.debit(from, amount);
        self.supply
            .try_decrease(amount)
            .unwrap_or_else(|_| throw(TokenError::TooLarge));
        BurnEvent::new(from, amount).log();
    }
    fn forced_burn(&mut self, from: &ContractAddress, amount: Amount) {
        ensure(
            get_caller() == self.admin(),
            TokenError::MustBeContractOwner,
        );
        ensure(
            self.settings().policy.clawback_enabled,
            TokenControlsError::OperationDisabled,
        );
        self.destroy(from, amount);
        ClawbackEvent { from, amount }.log();
    }
}

// Policy extensions can also throw TokenControlsError through the standard client's
// unknown-error path, as with TokenPausable.
#[contract]
impl Token for TokenContract {
    fn get_balance_of(&self, owner: &ContractAddress) -> Amount {
        self.settings();
        self.balances.at(owner).get()
    }
    fn get_balance(&self) -> Amount {
        self.get_balance_of(&get_caller())
    }
    fn allowance(
        &self,
        owner: &ContractAddress,
        spender: &ContractAddress,
    ) -> Amount {
        self.settings();
        if !self.allowance_is_live(owner, spender) {
            return 0;
        }
        self.stored_allowance(owner, spender)
    }
    fn adjust_allowance(
        &mut self,
        spender: &ContractAddress,
        difference: Difference,
    ) {
        let owner = get_caller();
        self.adjust(&owner, spender, difference);
        AllowanceChangeEvent::new(&owner, spender, difference).log();
    }

    fn delete_allowance(&mut self, spender: &ContractAddress) {
        self.delete(&get_caller(), spender);
    }

    fn transfer(&mut self, receiver: &ContractAddress, amount: Amount) {
        self.move_tokens(&get_caller(), receiver, amount);
    }
    fn transfer_from(
        &mut self,
        owner: &ContractAddress,
        receiver: &ContractAddress,
        amount: Amount,
    ) {
        self.spend(owner, &get_caller(), amount);
        self.move_tokens(owner, receiver, amount);
    }

    fn total_supply(&self) -> Amount {
        self.settings();
        self.supply.get()
    }
}

#[contract]
impl thruput_token_if::TokenBalanceCleanup for TokenContract {
    fn delete_balance(&mut self) {
        self.settings();
        let owner = get_caller();
        let mut balance = self.balances.at_mut(&owner);
        ensure(balance.get() == 0, TokenError::BalanceNotZero);
        balance.delete_exclusive();
    }
}

#[contract]
impl TokenAllowanceExpiry for TokenContract {
    fn reset_allowance(
        &mut self,
        spender: &ContractAddress,
        until: BlockHeight,
    ) {
        let owner = get_caller();
        // The delete's exclusive lock covers the expiry write.
        let removed = self.remove(&owner, spender);
        self.allowances
            .at_mut(&owner)
            .at_mut(spender)
            .expiry
            .set(&until);
        AllowanceResetEvent::new(&owner, spender, removed, until).log();
    }
}

#[contract]
impl TokenMetadata for TokenContract {
    fn name(&self) -> Name {
        self.settings().name
    }
    fn symbol(&self) -> Symbol {
        self.settings().symbol
    }
    fn decimals(&self) -> u32 {
        self.settings().decimals
    }
}

#[contract]
impl TokenAdmin for TokenContract {
    fn admin(&self) -> ContractAddress {
        self.settings();
        self.administrator.get()
    }
    fn set_admin(&mut self, new_admin: &ContractAddress) {
        self.require_admin();
        let admin = self.admin();
        self.administrator.set_exclusive(new_admin);
        SetAdminEvent {
            admin: &admin,
            new_admin,
        }
        .log();
    }
    fn minter(&self) -> ContractAddress {
        self.settings();
        self.mint_authority.get()
    }
    fn set_minter(&mut self, new_minter: &ContractAddress) {
        self.require_admin();
        let minter = self.minter();
        self.mint_authority.set_exclusive(new_minter);
        SetMinterEvent {
            minter: &minter,
            new_minter,
        }
        .log();
    }
    fn policy(&self) -> Policy {
        self.settings().policy
    }
}

#[contract]
impl TokenAuthorization for TokenContract {
    fn authorized(&self, id: &ContractAddress) -> bool {
        let policy = self.settings().policy;
        self.authorizations
            .at(id)
            .try_get()
            .none_if_missing()
            .unwrap_or(!policy.auth_required)
    }
    fn set_authorized(&mut self, id: &ContractAddress, authorize: bool) {
        self.require_admin();
        ensure(
            authorize || self.settings().policy.auth_revocable,
            TokenControlsError::OperationDisabled,
        );
        self.authorizations.at_mut(id).set_exclusive(&authorize);
        SetAuthorizedEvent { id, authorize }.log();
    }
}

#[contract]
impl TokenClawback for TokenContract {
    fn clawback(&mut self, from: &ContractAddress, amount: Amount) {
        self.forced_burn(from, amount);
    }
}

#[contract]
impl TokenBurn for TokenContract {
    fn burn(&mut self, amount: Amount) {
        let owner = get_caller();
        self.require_holder(&owner);
        self.destroy(&owner, amount);
    }
    fn burn_from(&mut self, owner: &ContractAddress, amount: Amount) {
        self.require_holder(owner);
        self.spend(owner, &get_caller(), amount);
        self.destroy(owner, amount);
    }
}

#[contract]
impl TokenPermit for TokenContract {
    fn transfer_from_signed(
        &mut self,
        grant: Signed<PermitGrant>,
        receiver: &ContractAddress,
        amount: Amount,
    ) {
        let (grant, owner) = grant.consume();
        ensure(get_caller() == grant.spender, TokenPermitError::NotSpender);
        ensure(amount <= grant.amount, TokenPermitError::ExceedsGrant);
        self.move_tokens(&owner, receiver, amount);
    }

    fn increase_allowance_signed(&mut self, grant: Signed<PermitGrant>) {
        let (grant, owner) = grant.consume();
        let difference = check_amount(grant.amount);
        self.adjust(&owner, &grant.spender, difference);
        AllowanceChangeEvent::new(&owner, &grant.spender, difference).log();
    }

    fn delete_allowance_signed(
        &mut self,
        grant: Signed<DeleteAllowanceGrant>,
    ) {
        let (grant, owner) = grant.consume();
        self.delete(&owner, &grant.spender);
    }
}

thruput_interface_discovery_if::impl_interface_discovery!();

#[contract]
impl thruput_token_if::TokenMint for TokenContract {
    fn mint(&mut self, receiver: &ContractAddress, amount: Amount) {
        ensure(
            get_caller() == self.minter(),
            TokenError::MustBeContractOwner,
        );
        self.require_holder(receiver);
        check_amount(amount);
        self.supply
            .try_increase(amount)
            .unwrap_or_else(|_| throw(TokenError::TooLarge));
        self.credit(receiver, amount);
        MintEvent::new(receiver, amount).log();
    }
}

#[contract(version = "0.1.0", throws(TokenError, TokenControlsError))]
pub trait IssuerInit {
    fn initialize(
        &mut self,
        minter: &ContractAddress,
        name: Name,
        symbol: Symbol,
        decimals: u32,
        policy: Policy,
    );
}
#[contract]
impl IssuerInit for TokenContract {
    fn initialize(
        &mut self,
        minter: &ContractAddress,
        name: Name,
        symbol: Symbol,
        decimals: u32,
        policy: Policy,
    ) {
        self.init(
            &get_caller(),
            minter,
            &Settings {
                name,
                symbol,
                decimals,
                policy,
            },
        );
    }
}
