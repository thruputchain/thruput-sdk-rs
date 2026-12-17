use thruput_contract_spec::{
    ContractArrayType, ContractArrayTypeView, ContractEnumDef,
    ContractEnumDefView, ContractEnumVariant, ContractEnumVariantView,
    ContractEventDef, ContractEventDefView, ContractExceptionType,
    ContractExceptionTypeView, ContractField, ContractFieldView,
    ContractNamedType, ContractNamedTypeView, ContractSpec, ContractSpecId,
    ContractSpecIdView, ContractSpecInterface, ContractSpecInterfaceView,
    ContractSpecMethod, ContractSpecMethodView, ContractSpecString,
    ContractSpecView, ContractStructDef, ContractStructDefView, ContractType,
    ContractTypeDef, ContractTypeDefView, ContractTypeInfo, ContractTypeName,
    ContractTypeRefSpec, ContractTypeSpec, ContractTypeView,
    ContractUnionCase, ContractUnionCaseType, ContractUnionCaseTypeView,
    ContractUnionCaseView, ContractUnionDef, ContractUnionDefView,
    ContractVectorType, ContractVectorTypeView, SpecFragment,
    SpecFragmentView, SpecInterfaceFragment, SpecInterfaceFragmentView,
    SpecMethodFragment, SpecMethodFragmentView,
};
use xdrs::cxs::{decode, encode};
use xdrs::txs;

fn s(value: &str) -> ContractSpecString {
    ContractSpecString::try_from(value).unwrap()
}

/// The segments every fixture id below carries, apart from `declared`.
///
/// `idv` and `id` must describe the same id: this file roundtrips a view
/// through its owned form and compares, so a mismatch here would read as an
/// encoding bug rather than a fixture one.
const FIXTURE_CRATE: &str = "testcrate";
const FIXTURE_MAJOR: &str = "0";
const FIXTURE_MODULE: &str = "testcrate";

/// The declarer the interface fixtures carry, in both forms.
const DECLARER_CRATE: &str = "test_if";
const DECLARER_MAJOR: &str = "0.1";

fn declarer() -> ContractSpecId {
    ContractSpecId {
        crate_name: s(DECLARER_CRATE),
        major: s(DECLARER_MAJOR),
        module_path: s(DECLARER_CRATE),
        declared: s("Iface"),
    }
}

const fn declarerv() -> ContractSpecIdView<'static> {
    ContractSpecIdView {
        crate_name: DECLARER_CRATE,
        major: DECLARER_MAJOR,
        module_path: DECLARER_CRATE,
        declared: "Iface",
    }
}

/// A fixture id, owned.
fn id(declared: &str) -> ContractSpecId {
    ContractSpecId {
        crate_name: s(FIXTURE_CRATE),
        major: s(FIXTURE_MAJOR),
        module_path: s(FIXTURE_MODULE),
        declared: s(declared),
    }
}

/// A reference to the non-generic fixture type `declared`, owned.
fn named(declared: &str) -> ContractType {
    named_with(declared, vec![])
}

/// A reference to the fixture type `declared` with type arguments, owned.
fn named_with(declared: &str, args: Vec<ContractType>) -> ContractType {
    ContractType::Named {
        named: ContractNamedType {
            name: id(declared),
            args: args.try_into().unwrap(),
        },
    }
}

/// The same fixture id, as the const view.
const fn idv(declared: &'static str) -> ContractSpecIdView<'static> {
    ContractSpecIdView {
        crate_name: FIXTURE_CRATE,
        major: FIXTURE_MAJOR,
        module_path: FIXTURE_MODULE,
        declared,
    }
}

fn assert_xdr_tag<T: xdrs::WriteXDR>(value: &T, expected: i32) {
    let encoded = encode(value).unwrap();
    assert!(!encoded.is_empty());
    // cxs encodes these small discriminants as a single leading tag byte.
    assert_eq!(encoded[0], expected as u8);
}

#[test]
fn contract_spec_roundtrips_through_xdr() {
    let spec = ContractSpec {
        interfaces: vec![ContractSpecInterface {
            name: s("Named"),
            vers: s("0.1.0"),
            throws: vec![ContractExceptionType {
                selector: 0xDEAD,
                ty: named("DemoError"),
            }]
            .try_into()
            .unwrap(),
            methods: vec![ContractSpecMethod {
                effect: None,
                name: s("ping"),
                args: vec![ContractField {
                    name: s("value"),
                    ty: ContractType::U32,
                }]
                .try_into()
                .unwrap(),
                return_type: ContractType::Void,
            }]
            .try_into()
            .unwrap(),
        }]
        .try_into()
        .unwrap(),
        type_defs: vec![ContractTypeDef::TypeDefEnum {
            enum_def: ContractEnumDef {
                name: id("DemoError"),
                variants: vec![ContractEnumVariant {
                    name: s("Nope"),
                    value: 7,
                }]
                .try_into()
                .unwrap(),
            },
        }]
        .try_into()
        .unwrap(),
        events: vec![ContractEventDef {
            name: id("TransferEvent"),
            signature: [0xAB; 32].into(),
            topics: vec![ContractField {
                name: s("from"),
                ty: ContractType::Address,
            }]
            .try_into()
            .unwrap(),
            fields: vec![ContractField {
                name: s("amount"),
                ty: ContractType::U128,
            }]
            .try_into()
            .unwrap(),
        }]
        .try_into()
        .unwrap(),
    };

    let encoded = encode(&spec).unwrap();
    let decoded: ContractSpec = decode(&encoded).unwrap();
    assert_eq!(decoded, spec);
}

/// `AnyOf(Payload, u64)`, owned.
fn any_of_owned() -> ContractType {
    ContractType::AnyOf {
        any_of: vec![named("Payload"), ContractType::U64]
            .try_into()
            .unwrap(),
    }
}

#[test]
fn borrowed_views_convert_to_owned_model() {
    let named_payload = ContractTypeView::named(idv("Payload"));
    let named_error = ContractTypeView::named(idv("DemoError"));
    let field_views = [ContractFieldView {
        name: "count",
        ty: ContractTypeView::U32,
    }];
    let variant_views = [ContractEnumVariantView {
        name: "Nope",
        value: 7,
    }];
    let wrapped_fields = [ContractFieldView {
        name: "payload",
        ty: named_payload,
    }];
    let tuple_types = [named_payload];
    let case_views = [
        ContractUnionCaseView {
            name: "Wrapped",
            discriminant: 1,
            case_type: ContractUnionCaseTypeView::Struct(&wrapped_fields),
        },
        ContractUnionCaseView {
            name: "Packed",
            discriminant: 2,
            case_type: ContractUnionCaseTypeView::Tuple(&tuple_types),
        },
    ];
    let method_args = [ContractFieldView {
        name: "payload",
        ty: named_payload,
    }];
    let option_named_error = ContractTypeView::Option(&named_error);
    let vec_named_payload = ContractTypeView::Vector(ContractVectorTypeView {
        element: &named_payload,
        max_len: u32::MAX,
    });
    let any_of_members = [named_payload, ContractTypeView::U64];
    let any_of = ContractTypeView::AnyOf(&any_of_members);
    let boxed_u64 = ContractTypeView::Named(ContractNamedTypeView {
        name: idv("Boxed"),
        args: &[ContractTypeView::U64],
    });
    let tuple_items = [
        ContractTypeView::Void,
        ContractTypeView::Bool,
        ContractTypeView::U32,
        ContractTypeView::I32,
        ContractTypeView::U64,
        ContractTypeView::I64,
        ContractTypeView::U128,
        ContractTypeView::I128,
        ContractTypeView::String(5),
        ContractTypeView::Address,
        option_named_error,
        vec_named_payload,
        ContractTypeView::named(idv("Payload")),
        ContractTypeView::U8,
        ContractTypeView::Array(ContractArrayTypeView {
            element: &ContractTypeView::U8,
            len: 32,
        }),
        ContractTypeView::SignedToken(&named_payload),
        ContractTypeView::SignedToken(&ContractTypeView::Opaque),
        ContractTypeView::SignedToken(&any_of),
        ContractTypeView::U256,
        ContractTypeView::I256,
        ContractTypeView::Encoded(&named_payload),
        ContractTypeView::Encoded(&ContractTypeView::Opaque),
        ContractTypeView::Opaque,
        any_of,
        ContractTypeView::TypeParam("T"),
        boxed_u64,
    ];
    let methods = [ContractSpecMethodView {
        effect: None,
        name: "ping",
        args: &method_args,
        return_type: ContractTypeView::Tuple(&tuple_items),
    }];
    let interface_throws = [ContractExceptionTypeView {
        selector: 0xDEAD,
        ty: named_error,
    }];
    let interfaces = [ContractSpecInterfaceView {
        name: "Named",
        version: "0.1.0",
        throws: &interface_throws,
        methods: &methods,
    }];
    let boxed_fields = [ContractFieldView {
        name: "value",
        ty: ContractTypeView::TypeParam("T"),
    }];
    let type_defs = [
        ContractTypeDefView::Struct(ContractStructDefView {
            name: idv("Payload"),
            type_params: &[],
            fields: &field_views,
        }),
        ContractTypeDefView::Enum(ContractEnumDefView {
            name: idv("DemoError"),
            variants: &variant_views,
        }),
        ContractTypeDefView::Union(ContractUnionDefView {
            name: idv("Envelope"),
            type_params: &[],
            cases: &case_views,
        }),
        ContractTypeDefView::Struct(ContractStructDefView {
            name: idv("Boxed"),
            type_params: &["T"],
            fields: &boxed_fields,
        }),
    ];
    let event_topics = [ContractFieldView {
        name: "from",
        ty: ContractTypeView::Address,
    }];
    let event_fields = [ContractFieldView {
        name: "payload",
        ty: named_payload,
    }];
    let events = [ContractEventDefView {
        name: idv("TransferEvent"),
        signature: [0xAB; 32],
        topics: &event_topics,
        fields: &event_fields,
    }];

    let owned = ContractSpec::from(ContractSpecView {
        interfaces: &interfaces,
        type_defs: &type_defs,
        events: &events,
    });

    assert_eq!(owned.interfaces.len(), 1);
    assert_eq!(owned.type_defs.len(), 4);
    assert_eq!(
        owned.events.as_slice(),
        &[ContractEventDef {
            name: id("TransferEvent"),
            signature: [0xAB; 32].into(),
            topics: vec![ContractField {
                name: s("from"),
                ty: ContractType::Address,
            }]
            .try_into()
            .unwrap(),
            fields: vec![ContractField {
                name: s("payload"),
                ty: named("Payload"),
            }]
            .try_into()
            .unwrap(),
        }]
    );
    assert_eq!(
        owned.interfaces[0].throws.as_slice(),
        &[ContractExceptionType {
            selector: 0xDEAD,
            ty: named("DemoError"),
        }]
    );
    assert_eq!(
        owned.interfaces[0].methods[0].return_type,
        ContractType::Tuple {
            tuple: vec![
                ContractType::Void,
                ContractType::Bool,
                ContractType::U32,
                ContractType::I32,
                ContractType::U64,
                ContractType::I64,
                ContractType::U128,
                ContractType::I128,
                ContractType::String { max_len: 5 },
                ContractType::Address,
                ContractType::Option {
                    option_inner: Box::new(named("DemoError")),
                },
                ContractType::Vector {
                    vector: ContractVectorType {
                        element: Box::new(named("Payload")),
                        max_len: u32::MAX,
                    },
                },
                named("Payload"),
                ContractType::U8,
                ContractType::Array {
                    array: ContractArrayType {
                        element: Box::new(ContractType::U8),
                        len: 32,
                    },
                },
                ContractType::SignedToken {
                    signed_token_payload: Box::new(named("Payload")),
                },
                ContractType::SignedToken {
                    signed_token_payload: Box::new(ContractType::Opaque),
                },
                ContractType::SignedToken {
                    signed_token_payload: Box::new(any_of_owned()),
                },
                ContractType::U256,
                ContractType::I256,
                ContractType::Encoded {
                    encoded_inner: Box::new(named("Payload")),
                },
                ContractType::Encoded {
                    encoded_inner: Box::new(ContractType::Opaque),
                },
                ContractType::Opaque,
                any_of_owned(),
                ContractType::TypeParam { type_param: s("T") },
                named_with("Boxed", vec![ContractType::U64]),
            ]
            .try_into()
            .unwrap()
        }
    );
    assert_eq!(
        owned.type_defs[3],
        ContractTypeDef::TypeDefStruct {
            struct_def: ContractStructDef {
                name: id("Boxed"),
                type_params: vec![s("T")].try_into().unwrap(),
                fields: vec![ContractField {
                    name: s("value"),
                    ty: ContractType::TypeParam { type_param: s("T") },
                }]
                .try_into()
                .unwrap(),
            }
        }
    );
    assert_eq!(
        owned.type_defs[2],
        ContractTypeDef::TypeDefUnion {
            union_def: ContractUnionDef {
                name: id("Envelope"),
                type_params: vec![].try_into().unwrap(),
                cases: vec![
                    ContractUnionCase {
                        name: s("Wrapped"),
                        discriminant: 1,
                        case_type: ContractUnionCaseType::UnionCaseStruct {
                            struct_fields: vec![ContractField {
                                name: s("payload"),
                                ty: named("Payload"),
                            },]
                            .try_into()
                            .unwrap(),
                        },
                    },
                    ContractUnionCase {
                        name: s("Packed"),
                        discriminant: 2,
                        case_type: ContractUnionCaseType::UnionCaseTuple {
                            tuple: vec![named("Payload"),].try_into().unwrap(),
                        },
                    },
                ]
                .try_into()
                .unwrap(),
            }
        }
    );
}

#[test]
fn fragment_and_view_conversions_roundtrip() {
    let interface_throws = [ContractExceptionTypeView {
        selector: 0xDEAD,
        ty: ContractTypeView::named(idv("DemoError")),
    }];
    let interface = SpecInterfaceFragmentView {
        interface_name: "Named",
        interface_version: "0.1.0",
        declared_by: declarerv(),
        throws: &interface_throws,
        emits: &[],
    };
    let method = SpecMethodFragmentView {
        interface_name: "Named",
        interface_version: "0.1.0",
        declared_by: declarerv(),
        method: ContractSpecMethodView {
            effect: None,
            name: "ping",
            args: &[ContractFieldView {
                name: "payload",
                ty: ContractTypeView::named(idv("Payload")),
            }],
            return_type: ContractTypeView::Void,
        },
    };
    let type_def = ContractTypeDefView::Union(ContractUnionDefView {
        name: idv("Envelope"),
        type_params: &[],
        cases: &[ContractUnionCaseView {
            name: "Empty",
            discriminant: 0,
            case_type: ContractUnionCaseTypeView::Void,
        }],
    });

    let interface_fragment =
        SpecFragment::from(SpecFragmentView::Interface(interface));
    let method_fragment = SpecFragment::from(SpecFragmentView::Method(method));
    let type_def_fragment =
        SpecFragment::from(SpecFragmentView::TypeDef(type_def));

    assert!(matches!(
        interface_fragment,
        SpecFragment::SpecInterface { .. }
    ));
    assert!(matches!(method_fragment, SpecFragment::SpecMethod { .. }));
    assert!(matches!(
        type_def_fragment,
        SpecFragment::SpecTypeDef {
            type_def: ContractTypeDef::TypeDefUnion { .. }
        }
    ));

    assert_eq!(
        ContractTypeDef::from(type_def),
        ContractTypeDef::TypeDefUnion {
            union_def: thruput_contract_spec::ContractUnionDef {
                name: id("Envelope"),
                type_params: vec![].try_into().unwrap(),
                cases: vec![thruput_contract_spec::ContractUnionCase {
                    name: s("Empty"),
                    discriminant: 0,
                    case_type: ContractUnionCaseType::UnionCaseVoid,
                }]
                .try_into()
                .unwrap(),
            }
        }
    );

    let encoded = encode(&interface_fragment).unwrap();
    let decoded: SpecFragment = decode(&encoded).unwrap();
    assert_eq!(decoded, interface_fragment);

    let encoded = encode(&method_fragment).unwrap();
    let decoded: SpecFragment = decode(&encoded).unwrap();
    assert_eq!(decoded, method_fragment);

    let encoded = encode(&type_def_fragment).unwrap();
    let decoded: SpecFragment = decode(&encoded).unwrap();
    assert_eq!(decoded, type_def_fragment);
}

#[test]
fn borrowed_fragment_views_roundtrip_into_owned_fragments_via_txs() {
    let interface_throws = [ContractExceptionTypeView {
        selector: 0xDEAD,
        ty: ContractTypeView::named(idv("DemoError")),
    }];
    let interface = SpecFragmentView::Interface(SpecInterfaceFragmentView {
        interface_name: "Named",
        interface_version: "0.3.0",
        declared_by: declarerv(),
        throws: &interface_throws,
        emits: &[],
    });
    let method = SpecFragmentView::Method(SpecMethodFragmentView {
        interface_name: "Named",
        interface_version: "0.3.0",
        declared_by: declarerv(),
        method: ContractSpecMethodView {
            effect: None,
            name: "ping",
            args: &[ContractFieldView {
                name: "payload",
                ty: ContractTypeView::named(idv("Payload")),
            }],
            return_type: ContractTypeView::Void,
        },
    });
    let type_def = SpecFragmentView::TypeDef(ContractTypeDefView::Struct(
        ContractStructDefView {
            name: idv("Payload"),
            type_params: &[],
            fields: &[ContractFieldView {
                name: "count",
                ty: ContractTypeView::U32,
            }],
        },
    ));
    let event = SpecFragmentView::Event(ContractEventDefView {
        name: idv("TransferEvent"),
        signature: [0xAB; 32],
        topics: &[ContractFieldView {
            name: "from",
            ty: ContractTypeView::Address,
        }],
        fields: &[ContractFieldView {
            name: "payload",
            ty: ContractTypeView::named(idv("Payload")),
        }],
    });

    let encoded = txs::encode(&interface).unwrap();
    let decoded: SpecFragment = txs::decode(&encoded).unwrap();
    assert_eq!(decoded, SpecFragment::from(interface));

    let encoded = txs::encode(&method).unwrap();
    let decoded: SpecFragment = txs::decode(&encoded).unwrap();
    assert_eq!(decoded, SpecFragment::from(method));

    let encoded = txs::encode(&type_def).unwrap();
    let decoded: SpecFragment = txs::decode(&encoded).unwrap();
    assert_eq!(decoded, SpecFragment::from(type_def));

    let encoded = txs::encode(&event).unwrap();
    let decoded: SpecFragment = txs::decode(&encoded).unwrap();
    assert_eq!(decoded, SpecFragment::from(event));
    assert!(matches!(
        SpecFragment::from(event),
        SpecFragment::SpecEvent { .. }
    ));
}

#[test]
fn borrowed_fragment_views_have_const_txs_writers() {
    const THROWS: [ContractExceptionTypeView<'static>; 1] =
        [ContractExceptionTypeView {
            selector: 0xDEAD,
            ty: ContractTypeView::named(idv("DemoError")),
        }];
    const FRAGMENT: SpecInterfaceFragmentView<'static> =
        SpecInterfaceFragmentView {
            interface_name: "Named",
            interface_version: "0.1.0",
            declared_by: declarerv(),
            throws: &THROWS,
            emits: &[],
        };
    const RAW: [u8; FRAGMENT.const_txs_size()] = {
        let mut w = txs::ConstWriter::<{ FRAGMENT.const_txs_size() }>::new();
        FRAGMENT.const_write_txs(&mut w);
        w.into_bytes()
    };

    let runtime = txs::encode(&FRAGMENT).unwrap();
    assert_eq!(&RAW, runtime.as_slice());
}

#[test]
fn enum_numbering_and_fragment_tags_are_pinned() {
    assert_xdr_tag(&ContractType::Void, 0);
    assert_xdr_tag(&ContractType::Bool, 1);
    assert_xdr_tag(&ContractType::U32, 2);
    assert_xdr_tag(&ContractType::I32, 3);
    assert_xdr_tag(&ContractType::U64, 4);
    assert_xdr_tag(&ContractType::I64, 5);
    assert_xdr_tag(&ContractType::U128, 6);
    assert_xdr_tag(&ContractType::I128, 7);
    assert_xdr_tag(&ContractType::String { max_len: 5 }, 8);
    assert!(decode::<ContractType>(&[9]).is_err());
    assert_xdr_tag(&ContractType::Address, 10);
    assert_xdr_tag(
        &ContractType::Option {
            option_inner: Box::new(ContractType::Void),
        },
        11,
    );
    assert_xdr_tag(
        &ContractType::Vector {
            vector: ContractVectorType {
                element: Box::new(ContractType::Void),
                max_len: u32::MAX,
            },
        },
        12,
    );
    assert_xdr_tag(
        &ContractType::Tuple {
            tuple: vec![ContractType::Void].try_into().unwrap(),
        },
        13,
    );
    assert_xdr_tag(&named("DemoError"), 14);
    assert_xdr_tag(&ContractType::U8, 15);
    assert_xdr_tag(
        &ContractType::Array {
            array: ContractArrayType {
                element: Box::new(ContractType::U8),
                len: 32,
            },
        },
        16,
    );
    assert_xdr_tag(
        &ContractType::SignedToken {
            signed_token_payload: Box::new(ContractType::U64),
        },
        17,
    );
    assert_xdr_tag(&ContractType::U256, 18);
    assert_xdr_tag(&ContractType::I256, 19);
    assert_xdr_tag(
        &ContractType::Encoded {
            encoded_inner: Box::new(ContractType::Opaque),
        },
        20,
    );
    assert_xdr_tag(&ContractType::Opaque, 21);
    assert_xdr_tag(&any_of_owned(), 22);
    assert_xdr_tag(&ContractType::TypeParam { type_param: s("T") }, 23);

    assert_xdr_tag(
        &ContractTypeDef::TypeDefStruct {
            struct_def: thruput_contract_spec::ContractStructDef {
                name: id("Payload"),
                type_params: vec![].try_into().unwrap(),
                fields: vec![].try_into().unwrap(),
            },
        },
        0,
    );
    assert_xdr_tag(
        &ContractTypeDef::TypeDefEnum {
            enum_def: thruput_contract_spec::ContractEnumDef {
                name: id("Choice"),
                variants: vec![].try_into().unwrap(),
            },
        },
        1,
    );
    assert_xdr_tag(
        &ContractTypeDef::TypeDefUnion {
            union_def: thruput_contract_spec::ContractUnionDef {
                name: id("Envelope"),
                type_params: vec![].try_into().unwrap(),
                cases: vec![].try_into().unwrap(),
            },
        },
        2,
    );

    assert_xdr_tag(
        &SpecFragment::SpecInterface {
            interface_fragment: SpecInterfaceFragment {
                interface_name: s("Named"),
                interface_version: s("0.1.0"),
                declared_by: declarer(),
                throws: vec![].try_into().unwrap(),
                emits: vec![].try_into().unwrap(),
            },
        },
        0,
    );
    assert_xdr_tag(
        &SpecFragment::SpecMethod {
            method_fragment: SpecMethodFragment {
                interface_name: s("Named"),
                interface_version: s("0.1.0"),
                declared_by: declarer(),
                method: ContractSpecMethod {
                    effect: None,
                    name: s("ping"),
                    args: vec![].try_into().unwrap(),
                    return_type: ContractType::Void,
                },
            },
        },
        1,
    );
    assert_xdr_tag(
        &SpecFragment::SpecTypeDef {
            type_def: ContractTypeDef::TypeDefEnum {
                enum_def: thruput_contract_spec::ContractEnumDef {
                    name: id("Choice"),
                    variants: vec![].try_into().unwrap(),
                },
            },
        },
        2,
    );

    let event_def = ContractEventDef {
        name: id("TransferEvent"),
        signature: [0xAB; 32].into(),
        topics: vec![].try_into().unwrap(),
        fields: vec![].try_into().unwrap(),
    };
    assert_xdr_tag(
        &SpecFragment::SpecEvent {
            event_def: event_def.clone(),
        },
        4,
    );
    assert_xdr_tag(&SpecFragment::ExportedSpecEvent { event_def }, 5);
}

/// Converts `view` to the owned model, checks it against `expected`, and
/// checks that both forms encode to the same bytes and decode back.
fn assert_view_matches_owned(
    view: ContractTypeView<'_>,
    expected: ContractType,
) {
    let owned = ContractType::from(view);
    assert_eq!(owned, expected);
    let bytes = encode(&owned).unwrap();
    assert_eq!(encode(&view).unwrap(), bytes);
    assert_eq!(txs::encode(&view).unwrap(), txs::encode(&owned).unwrap());
    assert_eq!(decode::<ContractType>(&bytes).unwrap(), owned);
}

#[test]
fn string_and_byte_limits_roundtrip() {
    use thruput_contract_spec::type_ref;

    for ty in [type_ref::<String>(), type_ref::<&str>()] {
        assert_view_matches_owned(
            ty,
            ContractType::String { max_len: u32::MAX },
        );
    }
    for ty in [
        type_ref::<heapless::String<5>>(),
        type_ref::<xdr_common::StringM<5>>(),
    ] {
        assert_view_matches_owned(ty, ContractType::String { max_len: 5 });
    }
    assert_view_matches_owned(
        type_ref::<xdr_common::StringM<0>>(),
        ContractType::String { max_len: 0 },
    );
    assert_view_matches_owned(
        type_ref::<xdr_common::BytesM<5>>(),
        ContractType::Vector {
            vector: ContractVectorType {
                element: Box::new(ContractType::U8),
                max_len: 5,
            },
        },
    );
}

#[test]
fn signed_token_payload_types_roundtrip() {
    // One payload type.
    assert_view_matches_owned(
        ContractTypeView::SignedToken(&ContractTypeView::named(idv(
            "TransferAuth",
        ))),
        ContractType::SignedToken {
            signed_token_payload: Box::new(named("TransferAuth")),
        },
    );

    // An erased payload is `Opaque`, not an absent payload.
    assert_view_matches_owned(
        ContractTypeView::SignedToken(&ContractTypeView::Opaque),
        ContractType::SignedToken {
            signed_token_payload: Box::new(ContractType::Opaque),
        },
    );

    // Any one of several payload types.
    assert_view_matches_owned(
        ContractTypeView::SignedToken(&ContractTypeView::AnyOf(&[
            ContractTypeView::named(idv("Payload")),
            ContractTypeView::U64,
        ])),
        ContractType::SignedToken {
            signed_token_payload: Box::new(any_of_owned()),
        },
    );

    // Nested child tokens spec recursively.
    assert_view_matches_owned(
        ContractTypeView::SignedToken(&ContractTypeView::SignedToken(
            &ContractTypeView::Opaque,
        )),
        ContractType::SignedToken {
            signed_token_payload: Box::new(ContractType::SignedToken {
                signed_token_payload: Box::new(ContractType::Opaque),
            }),
        },
    );
}

#[test]
fn encoded_opaque_any_of_and_type_param_roundtrip() {
    assert_view_matches_owned(
        ContractTypeView::Encoded(&ContractTypeView::named(idv("Payload"))),
        ContractType::Encoded {
            encoded_inner: Box::new(named("Payload")),
        },
    );
    assert_view_matches_owned(
        ContractTypeView::Encoded(&ContractTypeView::Opaque),
        ContractType::Encoded {
            encoded_inner: Box::new(ContractType::Opaque),
        },
    );
    assert_view_matches_owned(ContractTypeView::Opaque, ContractType::Opaque);
    assert_view_matches_owned(
        ContractTypeView::AnyOf(&[
            ContractTypeView::named(idv("Payload")),
            ContractTypeView::U64,
        ]),
        any_of_owned(),
    );
    assert_view_matches_owned(
        ContractTypeView::TypeParam("T"),
        ContractType::TypeParam { type_param: s("T") },
    );
}

#[test]
fn named_type_args_roundtrip() {
    // A non-generic reference carries no args, in both forms.
    assert_view_matches_owned(
        ContractTypeView::named(idv("Payload")),
        named("Payload"),
    );
    assert_eq!(
        ContractTypeView::named(idv("Payload")),
        ContractTypeView::Named(ContractNamedTypeView {
            name: idv("Payload"),
            args: &[],
        })
    );

    // Args keep their order and may themselves be generic references.
    assert_view_matches_owned(
        ContractTypeView::Named(ContractNamedTypeView {
            name: idv("Pair"),
            args: &[
                ContractTypeView::U64,
                ContractTypeView::Named(ContractNamedTypeView {
                    name: idv("Boxed"),
                    args: &[ContractTypeView::TypeParam("T")],
                }),
            ],
        }),
        named_with(
            "Pair",
            vec![
                ContractType::U64,
                named_with(
                    "Boxed",
                    vec![ContractType::TypeParam { type_param: s("T") }],
                ),
            ],
        ),
    );
}

#[test]
fn type_params_roundtrip_on_struct_and_union_defs() {
    let struct_view = ContractTypeDefView::Struct(ContractStructDefView {
        name: idv("Pair"),
        type_params: &["A", "B"],
        fields: &[
            ContractFieldView {
                name: "first",
                ty: ContractTypeView::TypeParam("A"),
            },
            ContractFieldView {
                name: "second",
                ty: ContractTypeView::TypeParam("B"),
            },
        ],
    });
    let union_view = ContractTypeDefView::Union(ContractUnionDefView {
        name: idv("Maybe"),
        type_params: &["T"],
        cases: &[
            ContractUnionCaseView {
                name: "Nothing",
                discriminant: 0,
                case_type: ContractUnionCaseTypeView::Void,
            },
            ContractUnionCaseView {
                name: "Just",
                discriminant: 1,
                case_type: ContractUnionCaseTypeView::Tuple(&[
                    ContractTypeView::TypeParam("T"),
                ]),
            },
        ],
    });
    let param = |name: &str| ContractType::TypeParam {
        type_param: s(name),
    };
    let expected = [
        ContractTypeDef::TypeDefStruct {
            struct_def: ContractStructDef {
                name: id("Pair"),
                type_params: vec![s("A"), s("B")].try_into().unwrap(),
                fields: vec![
                    ContractField {
                        name: s("first"),
                        ty: param("A"),
                    },
                    ContractField {
                        name: s("second"),
                        ty: param("B"),
                    },
                ]
                .try_into()
                .unwrap(),
            },
        },
        ContractTypeDef::TypeDefUnion {
            union_def: ContractUnionDef {
                name: id("Maybe"),
                type_params: vec![s("T")].try_into().unwrap(),
                cases: vec![
                    ContractUnionCase {
                        name: s("Nothing"),
                        discriminant: 0,
                        case_type: ContractUnionCaseType::UnionCaseVoid,
                    },
                    ContractUnionCase {
                        name: s("Just"),
                        discriminant: 1,
                        case_type: ContractUnionCaseType::UnionCaseTuple {
                            tuple: vec![param("T")].try_into().unwrap(),
                        },
                    },
                ]
                .try_into()
                .unwrap(),
            },
        },
    ];

    for (view, expected) in [struct_view, union_view].into_iter().zip(expected)
    {
        let owned = ContractTypeDef::from(view);
        assert_eq!(owned, expected);
        assert_eq!(txs::encode(&view).unwrap(), txs::encode(&owned).unwrap());

        // Through the raw fragment form the macros emit, too.
        let fragment = SpecFragmentView::TypeDef(view);
        let decoded: SpecFragment =
            txs::decode(&txs::encode(&fragment).unwrap()).unwrap();
        assert_eq!(decoded, SpecFragment::from(fragment));
        assert_eq!(decoded, SpecFragment::SpecTypeDef { type_def: expected });
    }
}

#[test]
fn contract_type_spec_helpers_are_derived_from_type_def() {
    struct Payload;

    impl ContractTypeName for Payload {
        const NAME: ContractSpecIdView<'static> = idv("Payload");
    }

    impl ContractTypeSpec for Payload {
        const TYPE_DEF: ContractTypeDefView<'static> =
            ContractTypeDefView::Struct(ContractStructDefView {
                name: <Self as ContractTypeName>::NAME,
                type_params: &[],
                fields: &[ContractFieldView {
                    name: "count",
                    ty: ContractTypeView::U32,
                }],
            });
    }

    impl ContractTypeRefSpec for Payload {
        const INFO: ContractTypeInfo<'static> = ContractTypeInfo {
            ty: <Self as ContractTypeSpec>::TYPE_DEF.type_ref(),
        };
    }

    assert_eq!(Payload::TYPE_DEF.symbol(), idv("Payload"));
    assert_eq!(Payload::TYPE_DEF.symbol().declared, "Payload");
    assert_eq!(thruput_contract_spec::symbol::<Payload>(), idv("Payload"));
    assert_eq!(
        thruput_contract_spec::type_ref::<Payload>(),
        ContractTypeView::named(idv("Payload")),
    );
    assert!(matches!(Payload::TYPE_DEF, ContractTypeDefView::Struct(_)));
    assert_eq!(
        thruput_contract_spec::type_ref::<Payload>(),
        Payload::TYPE_DEF.type_ref()
    );

    // The supertraits make `NAME` and `INFO` reachable from this bound alone.
    fn name_and_ref<T: ContractTypeSpec>()
    -> (ContractSpecIdView<'static>, ContractTypeView<'static>) {
        (T::NAME, T::INFO.ty)
    }
    assert_eq!(
        name_and_ref::<Payload>(),
        (Payload::TYPE_DEF.symbol(), Payload::TYPE_DEF.type_ref())
    );
}

#[test]
fn contract_type_ref_helpers_cover_primitives_and_composites() {
    assert_eq!(
        thruput_contract_spec::type_ref::<u8>(),
        ContractTypeView::U8
    );
    assert_eq!(
        thruput_contract_spec::type_ref::<u32>(),
        ContractTypeView::U32
    );
    assert_eq!(
        thruput_contract_spec::type_ref::<Option<u32>>(),
        ContractTypeView::Option(&ContractTypeView::U32)
    );
    assert_eq!(
        thruput_contract_spec::type_ref::<Vec<u8>>(),
        ContractTypeView::Vector(ContractVectorTypeView {
            element: &ContractTypeView::U8,
            max_len: u32::MAX,
        })
    );
    assert_eq!(
        thruput_contract_spec::type_ref::<&[u8]>(),
        ContractTypeView::Vector(ContractVectorTypeView {
            element: &ContractTypeView::U8,
            max_len: u32::MAX,
        })
    );
    assert_eq!(
        thruput_contract_spec::type_ref::<Vec<u32>>(),
        ContractTypeView::Vector(ContractVectorTypeView {
            element: &ContractTypeView::U32,
            max_len: u32::MAX,
        })
    );
    assert_eq!(
        thruput_contract_spec::type_ref::<[u8; 32]>(),
        ContractTypeView::Array(ContractArrayTypeView {
            element: &ContractTypeView::U8,
            len: 32,
        })
    );
    assert_eq!(
        thruput_contract_spec::type_ref::<[bool; 4]>(),
        ContractTypeView::Array(ContractArrayTypeView {
            element: &ContractTypeView::Bool,
            len: 4,
        })
    );
    assert_eq!(
        thruput_contract_spec::type_ref::<(u32, bool)>(),
        ContractTypeView::Tuple(&[
            ContractTypeView::U32,
            ContractTypeView::Bool,
        ])
    );
}

#[test]
fn alias_byte_collections_resolve_via_trait_layer() {
    type Byte = u8;
    type Blob = Vec<Byte>;
    type Hash = [Byte; 32];

    assert_eq!(
        thruput_contract_spec::type_ref::<Blob>(),
        ContractTypeView::Vector(ContractVectorTypeView {
            element: &ContractTypeView::U8,
            max_len: u32::MAX,
        })
    );
    assert_eq!(
        thruput_contract_spec::type_ref::<Hash>(),
        ContractTypeView::Array(ContractArrayTypeView {
            element: &ContractTypeView::U8,
            len: 32,
        })
    );
}

#[test]
fn interface_fragment_emits_roundtrips() {
    let throws = [ContractExceptionTypeView {
        selector: 0xDEAD,
        ty: ContractTypeView::named(idv("DemoError")),
    }];
    let view = SpecFragmentView::Interface(SpecInterfaceFragmentView {
        interface_name: "Token",
        interface_version: "0.1.0",
        declared_by: declarerv(),
        throws: &throws,
        emits: &[idv("TransferEvent"), idv("ApprovalEvent")],
    });
    let encoded = txs::encode(&view).unwrap();
    let decoded: SpecFragment = txs::decode(&encoded).unwrap();
    let SpecFragment::SpecInterface {
        ref interface_fragment,
    } = decoded
    else {
        panic!("wrong variant");
    };
    assert_eq!(
        interface_fragment.emits.to_vec(),
        vec![id("TransferEvent"), id("ApprovalEvent")]
    );
    assert_eq!(interface_fragment.throws.len(), 1);
    assert_eq!(interface_fragment.throws[0].selector, 0xDEAD);
    // Owned conversion path agrees:
    let owned = SpecFragment::from(view);
    assert_eq!(owned, decoded);
}

#[test]
fn contract_type_ref_helpers_cover_thruput_xdr_builtins() {
    assert_eq!(
        thruput_contract_spec::type_ref::<thruput_xdr::types::ContractAddress>(
        ),
        ContractTypeView::Address
    );
    assert_eq!(
        thruput_contract_spec::type_ref::<thruput_xdr::types::BlockHeight>(),
        ContractTypeView::I64
    );
    assert_eq!(
        thruput_contract_spec::type_ref::<thruput_xdr::types::TimePoint>(),
        ContractTypeView::U64
    );
    assert_eq!(
        thruput_contract_spec::type_ref::<thruput_xdr::types::TimeSpan>(),
        ContractTypeView::U64
    );
}
