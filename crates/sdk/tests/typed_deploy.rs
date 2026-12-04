//! `ContractHash<C>` and `DeployNonce` stand in for a `SHA256Hash` everywhere one
//! is stored or passed, encode identically, and deploy to an `Address<C>`.

#![allow(unexpected_cfgs)]

use thruput_contract_spec::ContractTypeRefSpec;
use thruput_sdk::storage::{Map, Value};
use thruput_sdk::xdr::cxs;
use thruput_sdk::*;

pub struct Drop;

#[contract]
impl Drop {
    pub fn label() -> u32 {
        42
    }
}

#[contract(version = "1.0.0")]
pub trait Metadata {
    fn name_len() -> u32;
}

#[contract]
impl Metadata for Drop {
    fn name_len() -> u32 {
        5
    }
}

/// Carries a typed code hash, with the derives a `SHA256Hash` field allows.
#[contract_type]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub drop_code: ContractHash<DropClient>,
    pub salt: DeployNonce,
    pub fee: u32,
}

/// The same shape with untyped hashes.
#[contract_type]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UntypedConfig {
    pub drop_code: SHA256Hash,
    pub salt: SHA256Hash,
    pub fee: u32,
}

#[derive(Event, Clone, Debug)]
pub struct Created {
    #[topic]
    pub code: ContractHash<DropClient>,
    #[topic]
    pub nonce: DeployNonce,
    pub drop: Address<DropClient>,
}

const DOMAIN: u32 = 0x4452_4f50;

#[thruput_sdk::storage]
pub struct Factory {
    config: Value<Config>,
    code: Value<ContractHash<DropClient>>,
    both: Value<ContractHash<(DropClient, MetadataClient)>>,
    created: Map<DeployNonce, Value<Address<DropClient>>>,
    fees: Map<ContractHash<DropClient>, Value<u32>>,
}

impl Factory {
    /// A nonce in the namespace of `creator`.
    fn nonce(creator: &ContractAddress, salt: &DeployNonce) -> DeployNonce {
        DeployNonce::derive(&(DOMAIN, creator, salt))
    }
}

#[contract]
impl Factory {
    pub fn set_config(&mut self, config: Config) {
        self.fees.at_mut(&config.drop_code).set(&config.fee);
        self.code.set(&config.drop_code);
        self.config.set(&config);
    }

    pub fn set_both(
        &mut self,
        both: &ContractHash<(DropClient, MetadataClient)>,
    ) {
        self.both.set(both);
    }

    pub fn config(&self) -> Config {
        self.config.get()
    }

    pub fn code(&self) -> ContractHash<DropClient> {
        self.code.get()
    }

    /// Reads the entry through the untyped hash: a typed key is the same
    /// storage key.
    pub fn fee(&self, code: &SHA256Hash) -> u32 {
        self.fees.at(ContractHash::from_ref(code)).get()
    }

    pub fn count(&self, salts: &[DeployNonce]) -> u32 {
        salts.len() as u32
    }

    pub fn predict(
        &self,
        creator: &ContractAddress,
        salt: &DeployNonce,
    ) -> Address<DropClient> {
        self.code.get().deploy_address(&Self::nonce(creator, salt))
    }

    /// Deploys in the caller's namespace and calls the new contract through
    /// the client the code hash names.
    pub fn create(&mut self, salt: &DeployNonce) -> Address<DropClient> {
        let nonce = Self::nonce(&get_caller(), salt);
        let drop = self.code.get().deploy(&nonce);
        assert_eq!(drop.client().label(), 42);
        self.created.at_mut(salt).set(&drop);
        drop
    }

    pub fn created(&self, salt: &DeployNonce) -> Address<DropClient> {
        self.created.at(salt).get()
    }

    /// Calls both interfaces of one deployment.
    pub fn create_both(&mut self, salt: &DeployNonce) -> u32 {
        let both = self.both.get().deploy(salt);
        DropClient::at(&both).label() + MetadataClient::at(&both).name_len()
    }
}

const FACTORY: ContractAddress = ContractAddress::new([0x43; 32]);
const CALLER: ContractAddress = ContractAddress::new([0x41; 32]);
const OTHER_CALLER: ContractAddress = ContractAddress::new([0x44; 32]);
const HASH: SHA256Hash = SHA256Hash::new([0x11; 32]);
const SALT: DeployNonce = DeployNonce::new(SHA256Hash::new([0x22; 32]));

/// `Drop` implements both of its interfaces in one contract.
fn drop_mock(contract: &mut MockContract) {
    Drop::__mock(contract);
    <Drop as Metadata>::__mock(contract);
}

/// Runs `body` as `caller`, with the factory deployed and the drop code
/// registered but not deployed.
fn run_as(
    caller: ContractAddress,
    body: impl FnOnce(ContractHash<DropClient>) + std::panic::UnwindSafe + 'static,
) {
    let env = TestEnvironment::no_cost();
    let code =
        ContractHash::<DropClient>::of_mock(&env.register_mock(drop_mock));
    env.register_mock(Factory::__mock)
        .deploy_contract_to(&FACTORY);
    env.transact(|tx| tx.call(&caller).run(move || body(code)))
        .assert_success();
}

fn run(
    body: impl FnOnce(ContractHash<DropClient>) + std::panic::UnwindSafe + 'static,
) {
    run_as(CALLER, body);
}

#[test]
fn encode_as_a_hash() {
    let code = ContractHash::<DropClient>::new(HASH);
    assert_eq!(cxs::encode(&code).unwrap(), cxs::encode(&HASH).unwrap());
    assert_eq!(
        cxs::encode(&SALT).unwrap(),
        cxs::encode(SALT.as_hash()).unwrap()
    );

    let config = Config {
        drop_code: code,
        salt: SALT,
        fee: 7,
    };
    let untyped = UntypedConfig {
        drop_code: HASH,
        salt: SALT.into_hash(),
        fee: 7,
    };
    let bytes = cxs::encode(&config).unwrap();
    assert_eq!(bytes, cxs::encode(&untyped).unwrap());
    assert_eq!(cxs::decode::<Config>(&bytes).unwrap(), config);

    let max = <SHA256Hash as cxs::ConstMaxSize>::MAX_SIZE;
    assert_eq!(
        <ContractHash<DropClient> as cxs::ConstMaxSize>::MAX_SIZE,
        max
    );
    assert_eq!(<DeployNonce as cxs::ConstMaxSize>::MAX_SIZE, max);
    assert_eq!(
        core::mem::size_of::<ContractHash<(DropClient, MetadataClient)>>(),
        core::mem::size_of::<SHA256Hash>()
    );
}

#[test]
fn have_the_spec_type_of_a_hash() {
    let hash = <SHA256Hash as ContractTypeRefSpec>::INFO.ty;
    assert_eq!(
        <ContractHash<DropClient> as ContractTypeRefSpec>::INFO.ty,
        hash
    );
    assert_eq!(<DeployNonce as ContractTypeRefSpec>::INFO.ty, hash);
}

#[test]
fn have_the_topic_of_a_hash() {
    let code = ContractHash::<DropClient>::new(HASH);
    assert_eq!(
        Topic::from(code.into_topic()),
        Topic::from(HASH.into_topic()),
    );
    assert_eq!(
        Topic::from(SALT.into_topic()),
        Topic::from(SALT.as_hash().into_topic()),
    );
}

#[test]
fn convert_and_compare_with_a_hash() {
    let code = ContractHash::<DropClient>::new(HASH);
    assert_eq!(code, HASH);
    assert_eq!(HASH, code);
    assert_eq!(code.as_hash(), &HASH);
    assert_eq!(SHA256Hash::from(code), HASH);
    assert_eq!(ContractHash::<DropClient>::from_ref(&HASH), &code);
    assert_eq!(code.cast::<FactoryClient>().into_hash(), HASH);
    assert_eq!(format!("{code:?}"), format!("{HASH:?}"));
    assert_eq!(ContractHash::<DropClient>::default(), SHA256Hash::default());

    let nonce = DeployNonce::new(HASH);
    assert_eq!(nonce, HASH);
    assert_eq!(HASH, nonce);
    assert_eq!(SHA256Hash::from(nonce), HASH);
    assert_eq!(DeployNonce::from_ref(&HASH), &nonce);
    assert_eq!(format!("{nonce:?}"), format!("{HASH:?}"));
    assert_eq!(DeployNonce::default(), SHA256Hash::default());
}

#[test]
fn derived_nonce_is_the_hash_of_the_preimage() {
    run(|_| {
        let preimage = (DOMAIN, &CALLER, &SALT);
        assert_eq!(DeployNonce::derive(&preimage), preimage.hash());
        // The typed salt hashes as the untyped one does.
        assert_eq!(
            DeployNonce::derive(&preimage),
            (DOMAIN, &CALLER, SALT.as_hash()).hash()
        );
        assert_ne!(
            DeployNonce::derive(&preimage),
            DeployNonce::derive(&(DOMAIN, &OTHER_CALLER, &SALT))
        );
    });
}

#[test]
fn deploys_to_the_predicted_typed_address() {
    run(|code| {
        let predicted: Address<DropClient> = code.deploy_address(&SALT);
        assert_eq!(code.deploy_address_for(&CALLER, &SALT), predicted);
        assert_ne!(code.deploy_address_for(&FACTORY, &SALT), predicted);

        // The typed and untyped forms agree.
        assert_eq!(
            predicted,
            get_deploy_address(SALT.as_hash(), code.as_hash())
        );
        assert_eq!(
            predicted,
            deploy_address(&CALLER, SALT.as_hash(), code.as_hash())
        );

        let drop = code.deploy(&SALT);
        assert_eq!(drop, predicted);
        assert_eq!(drop.client().label(), 42);

        // A second nonce is a second contract.
        let other = code.deploy(&DeployNonce::derive(&(DOMAIN, 1u32)));
        assert_ne!(other, drop);
        assert_eq!(other.client().label(), 42);
    });
}

#[test]
fn stored_code_hash_deploys_and_gives_the_client() {
    run(|code| {
        let factory = FactoryClient::new(&FACTORY);
        let config = Config {
            drop_code: code,
            salt: SALT,
            fee: 7,
        };
        factory.set_config(config.clone());

        assert_eq!(factory.config(), config);
        assert_eq!(factory.code(), code);
        assert_eq!(factory.fee(code.as_hash()), 7);
        assert_eq!(factory.count(&[SALT, SALT]), 2);

        let predicted = factory.predict(&CALLER, &SALT);
        let drop = factory.create(&SALT);
        assert_eq!(drop, predicted);
        assert_eq!(factory.created(&SALT), drop);
        assert_eq!(drop.client().label(), 42);

        // The factory is the deployer, and the caller is in the nonce.
        let nonce = DeployNonce::derive(&(DOMAIN, &CALLER, &SALT));
        assert_eq!(drop, code.deploy_address_for(&FACTORY, &nonce));
        assert_ne!(drop, factory.predict(&OTHER_CALLER, &SALT));
    });
}

#[test]
fn each_caller_has_its_own_addresses() {
    run_as(OTHER_CALLER, |code| {
        let factory = FactoryClient::new(&FACTORY);
        factory.set_config(Config {
            drop_code: code,
            salt: SALT,
            fee: 0,
        });
        let drop = factory.create(&SALT);
        assert_eq!(drop, factory.predict(&OTHER_CALLER, &SALT));
        assert_ne!(drop, factory.predict(&CALLER, &SALT));
    });
}

#[test]
fn several_clients_share_one_code_hash() {
    run(|code| {
        let both = code.cast::<(DropClient, MetadataClient)>();
        let factory = FactoryClient::new(&FACTORY);
        factory.set_both(&both);
        assert_eq!(factory.create_both(&SALT), 47);

        let drop = both.deploy(&SALT);
        assert_eq!(DropClient::at(&drop).label(), 42);
        assert_eq!(MetadataClient::at(&drop).name_len(), 5);
        let narrowed: Address<MetadataClient> = drop.narrow();
        assert_eq!(narrowed.client().name_len(), 5);
    });
}

/// Reports the code hash of its own frame, and of an address, from inside a
/// contract.
pub struct Inspector;

#[contract]
impl Inspector {
    pub fn own_code() -> SHA256Hash {
        get_contract_hash()
    }

    pub fn code_at(address: &ContractAddress) -> Option<SHA256Hash> {
        get_contract_hash_at(address)
    }

    /// Deploys a copy of itself.
    pub fn copy(nonce: &DeployNonce) -> Address<InspectorClient> {
        ContractHash::<InspectorClient>::current().deploy(nonce)
    }
}

const INSPECTOR: ContractAddress = ContractAddress::new([0x45; 32]);

#[test]
fn deployed_address_reports_its_contract_hash() {
    run(|code| {
        let drop = code.deploy(&SALT);
        assert_eq!(drop.contract_hash(), Some(code));
        assert_eq!(
            get_contract_hash_at(drop.address()),
            Some(code.into_hash())
        );

        // The typed hash keeps the address's client type.
        let both: Address<(DropClient, MetadataClient)> = drop.cast();
        assert_eq!(both.contract_hash(), Some(code.cast()));

        // Another code deploys to an address reporting the other hash.
        let factory: Address<FactoryClient> = Address::new(FACTORY);
        let factory_code = factory.contract_hash().unwrap();
        assert_ne!(factory_code.into_hash(), code.into_hash());
    });
}

#[test]
fn undeployed_address_has_no_contract_hash() {
    run(|code| {
        let predicted = code.deploy_address(&SALT);
        assert_eq!(predicted.contract_hash(), None);
        assert_eq!(get_contract_hash_at(predicted.address()), None);

        // Deploying it earlier in the same transaction makes it count.
        code.deploy(&SALT);
        assert_eq!(predicted.contract_hash(), Some(code));
    });
}

#[test]
fn contract_reports_its_own_contract_hash() {
    let env = TestEnvironment::no_cost();
    let inspector = env.register_mock(Inspector::__mock);
    inspector.deploy_contract_to(&INSPECTOR);
    let inspector_code = *inspector.as_hash();
    let drop_code = *env.register_mock(drop_mock).as_hash();
    env.transact(move |tx| {
        tx.call(&CALLER).run(move || {
            let inspector = InspectorClient::new(&INSPECTOR);
            assert_eq!(inspector.own_code(), inspector_code);
            assert_eq!(inspector.code_at(&INSPECTOR), Some(inspector_code));
            assert_eq!(inspector.code_at(&FACTORY), None);

            let drop =
                ContractHash::<DropClient>::new(drop_code).deploy(&SALT);
            assert_eq!(inspector.code_at(drop.address()), Some(drop_code));

            let copy = inspector.copy(&SALT);
            assert_ne!(copy.into_address(), INSPECTOR);
            assert_eq!(
                copy.contract_hash().map(ContractHash::into_hash),
                Some(inspector_code)
            );
            assert_eq!(copy.client().own_code(), inspector_code);
        })
    })
    .assert_success();
}

#[test]
fn root_frame_with_nothing_deployed() {
    let env = TestEnvironment::no_cost();

    // Nothing is deployed at the caller's address, so there is no code
    // hash for it, and none for the frame running as it.
    env.transact(|tx| {
        tx.call(&CALLER).run(|| {
            assert_eq!(get_contract_hash_at(&get_current_address()), None);
        })
    })
    .assert_success();

    let exn: LibraryExn = env
        .transact(|tx| {
            tx.call(&CALLER).run(|| {
                get_contract_hash();
            })
        })
        .assert_abort_as();
    assert!(exn.is_storage_missing());
}
