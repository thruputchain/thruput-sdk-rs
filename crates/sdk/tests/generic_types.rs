//! Generic contract types: a `#[contract_type]` with type parameters.
//!
//! The type has one spec definition, whatever its type arguments are. Its
//! fields reach a parameter through `TypeParam`, and each use of the type
//! passes its arguments in `Named`. Its impls bound its field types, not its
//! parameters, so `Envelope<Opaque>` encodes: its `Encoded<Opaque>` field
//! is bytes, though `Opaque` has no encoding.

#![allow(unexpected_cfgs, dead_code)]

use thruput_sdk::__contract_spec::{
    ContractFieldView, ContractNamedTypeView, ContractStructDefView,
    ContractTypeDefView, ContractTypeName, ContractTypeRefSpec,
    ContractTypeSpec, ContractTypeView, ContractUnionCaseTypeView,
    ContractUnionDefView,
};
use thruput_sdk::mintable::MintableType;
use thruput_sdk::xdr::cxs;
use thruput_sdk::*;

#[contract_type]
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub amount: u64,
}

/// A body that a forwarder can pass on without knowing its type.
#[contract_type]
#[derive(Debug, Clone, PartialEq)]
pub struct Envelope<T> {
    pub nonce: u64,
    pub body: Encoded<T>,
}

#[contract_type]
#[derive(Debug, Clone, PartialEq)]
pub enum Page<T> {
    Empty = 0,
    Items(Vec<T>) = 1,
}

/// Parameters with the names the encoding derives once used for their own
/// (`F`, `W`, `R`) compile.
#[contract_type]
pub struct Trio<F, W, R> {
    pub f: F,
    pub w: W,
    pub r: R,
}

/// A type that is not generic, holding generic ones: it must still be a
/// contract type, and mintable.
#[contract_type]
#[derive(Debug, Clone, PartialEq)]
pub struct Holder {
    pub envelope: Envelope<Request>,
    pub page: Page<u32>,
}

fn named(ty: ContractTypeView<'static>) -> ContractNamedTypeView<'static> {
    match ty {
        ContractTypeView::Named(named) => named,
        other => panic!("not a named type: {other:?}"),
    }
}

#[test]
fn the_definition_records_its_parameters_and_where_fields_use_them() {
    let ContractTypeDefView::Struct(ContractStructDefView {
        name,
        type_params,
        fields,
    }) = <Envelope<Request> as ContractTypeSpec>::TYPE_DEF
    else {
        panic!("Envelope is a struct");
    };
    assert_eq!(name, <Envelope<Request> as ContractTypeName>::NAME);
    assert_eq!(type_params, ["T"]);
    assert_eq!(
        fields,
        [
            ContractFieldView {
                name: "nonce",
                ty: ContractTypeView::U64,
            },
            ContractFieldView {
                name: "body",
                ty: ContractTypeView::Encoded(&ContractTypeView::TypeParam(
                    "T"
                )),
            },
        ]
    );
}

#[test]
fn every_instance_shares_one_definition() {
    assert_eq!(
        <Envelope<Request> as ContractTypeSpec>::TYPE_DEF,
        <Envelope<Opaque> as ContractTypeSpec>::TYPE_DEF
    );
}

#[test]
fn a_reference_passes_its_type_arguments() {
    let request = named(<Envelope<Request> as ContractTypeRefSpec>::INFO.ty);
    assert_eq!(request.name, <Envelope<Request> as ContractTypeName>::NAME);
    assert_eq!(request.args, [<Request as ContractTypeRefSpec>::INFO.ty]);

    let opaque = named(<Envelope<Opaque> as ContractTypeRefSpec>::INFO.ty);
    assert_eq!(opaque.args, [ContractTypeView::Opaque]);
}

#[test]
fn a_generic_union_records_its_parameters() {
    let ContractTypeDefView::Union(ContractUnionDefView {
        type_params,
        cases,
        ..
    }) = <Page<u32> as ContractTypeSpec>::TYPE_DEF
    else {
        panic!("Page is a union");
    };
    assert_eq!(type_params, ["T"]);
    assert_eq!(cases[0].case_type, ContractUnionCaseTypeView::Void);
    let ContractUnionCaseTypeView::Tuple([ContractTypeView::Vector(items)]) =
        cases[1].case_type
    else {
        panic!("Items holds one vector");
    };
    assert_eq!(*items.element, ContractTypeView::TypeParam("T"));
}

#[test]
fn an_opaque_body_encodes_as_the_typed_one() {
    let typed = Envelope {
        nonce: 7,
        body: Encoded::new(&Request { amount: 5 }).unwrap(),
    };
    let opaque = Envelope::<Opaque> {
        nonce: 7,
        body: Encoded::from_bytes(typed.body.clone().into_bytes()),
    };
    let bytes = cxs::encode(&typed).unwrap();
    assert_eq!(cxs::encode(&opaque).unwrap(), bytes);

    // A forwarder decodes and re-encodes without knowing the body's type.
    let forwarded: Envelope<Opaque> = cxs::decode(&bytes).unwrap();
    assert_eq!(cxs::encode(&forwarded).unwrap(), bytes);

    let received: Envelope<Request> = cxs::decode(&bytes).unwrap();
    assert_eq!(received.body.decode().unwrap(), Request { amount: 5 });

    // The body's length prefix is what tells a reader that does not know
    // its type where the next value starts.
    let second = Envelope {
        nonce: 8,
        body: Encoded::new(&Request { amount: 6 }).unwrap(),
    };
    let both = cxs::encode(&vec![typed.clone(), second.clone()]).unwrap();
    let forwarded: Vec<Envelope<Opaque>> = cxs::decode(&both).unwrap();
    assert_eq!(forwarded[1].nonce, 8);
    assert_eq!(cxs::encode(&forwarded).unwrap(), both);
    let received: Vec<Envelope<Request>> = cxs::decode(&both).unwrap();
    assert_eq!(received, [typed, second]);
}

#[test]
fn a_generic_union_round_trips() {
    for page in [Page::Empty, Page::Items(vec![1u32, 2, 3])] {
        let bytes = cxs::encode(&page).unwrap();
        assert_eq!(cxs::decode::<Page<u32>>(&bytes).unwrap(), page);
    }
}

#[test]
fn a_type_holding_generic_types_is_mintable() {
    fn mintable<T: Mintable>()
    where
        T::Preimage: WriteXDR + for<'r> ReadXDR<'r>,
    {
    }
    mintable::<Holder>();
    mintable::<Envelope<Request>>();
    mintable::<Page<u32>>();

    // A generic type's preimage mirrors it field by field.
    fn preimage_of<T: MintableType>() {}
    preimage_of::<Envelope<Opaque>>();
}
