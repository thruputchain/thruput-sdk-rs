//! The rules for generic types and for the `Encoded`, `Opaque`, `AnyOf` and
//! `TypeParam` kinds, checked at the end of canonicalization, and how those
//! kinds render as JSON.

use serde_json::json;
use thruput_contract_spec::{
    ContractField, ContractNamedType, ContractSpec, ContractSpecId,
    ContractSpecMethod, ContractSpecString, ContractStructDef, ContractType,
    ContractTypeDef, ContractUnionCase, ContractUnionCaseType,
    ContractUnionDef, SpecFragment, SpecInterfaceAnchor,
    SpecInterfaceFragment, SpecMethodFragment,
};
use thruput_spec_tool::{
    SpecToolError, canonicalize_spec, type_def_to_json, type_to_json,
};

fn s(value: &str) -> ContractSpecString {
    ContractSpecString::try_from(value).unwrap()
}

fn id(declared: &str) -> ContractSpecId {
    ContractSpecId {
        crate_name: s("testcrate"),
        major: s("0"),
        module_path: s("testcrate"),
        declared: s(declared),
    }
}

/// How `id(declared)` renders in a diagnostic.
fn id_str(declared: &str) -> String {
    format!("testcrate::{declared} (testcrate@0)")
}

/// How an instance of `id(declared)` renders in a diagnostic: the id, with
/// the arguments after the name.
fn instance_str(declared: &str, args: &str) -> String {
    format!("testcrate::{declared}{args} (testcrate@0)")
}

fn declarer() -> ContractSpecId {
    ContractSpecId {
        crate_name: s("test_if"),
        major: s("0.1"),
        module_path: s("test_if"),
        declared: s("Iface"),
    }
}

// --- Type constructors -------------------------------------------------------

fn named(declared: &str) -> ContractType {
    instance(declared, vec![])
}

fn instance(declared: &str, args: Vec<ContractType>) -> ContractType {
    ContractType::Named {
        named: ContractNamedType {
            name: id(declared),
            args: args.try_into().unwrap(),
        },
    }
}

fn param(name: &str) -> ContractType {
    ContractType::TypeParam {
        type_param: s(name),
    }
}

fn token(payload: ContractType) -> ContractType {
    ContractType::SignedToken {
        signed_token_payload: Box::new(payload),
    }
}

fn encoded(inner: ContractType) -> ContractType {
    ContractType::Encoded {
        encoded_inner: Box::new(inner),
    }
}

fn any_of(members: Vec<ContractType>) -> ContractType {
    ContractType::AnyOf {
        any_of: members.try_into().unwrap(),
    }
}

fn option(inner: ContractType) -> ContractType {
    ContractType::Option {
        option_inner: Box::new(inner),
    }
}

fn field(name: &str, ty: ContractType) -> ContractField {
    ContractField { name: s(name), ty }
}

/// A struct def named `declared` with these type parameters and fields.
fn struct_def(
    declared: &str,
    type_params: &[&str],
    fields: Vec<ContractField>,
) -> ContractTypeDef {
    ContractTypeDef::TypeDefStruct {
        struct_def: ContractStructDef {
            name: id(declared),
            type_params: type_params
                .iter()
                .map(|name| s(name))
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
            fields: fields.try_into().unwrap(),
        },
    }
}

/// A union def named `declared` whose cases each carry one tuple item.
fn union_def(
    declared: &str,
    type_params: &[&str],
    cases: Vec<(&str, ContractType)>,
) -> ContractTypeDef {
    ContractTypeDef::TypeDefUnion {
        union_def: ContractUnionDef {
            name: id(declared),
            type_params: type_params
                .iter()
                .map(|name| s(name))
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
            cases: cases
                .into_iter()
                .zip(0..)
                .map(|((name, ty), discriminant)| ContractUnionCase {
                    name: s(name),
                    discriminant,
                    case_type: ContractUnionCaseType::UnionCaseTuple {
                        tuple: vec![ty].try_into().unwrap(),
                    },
                })
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
        },
    }
}

/// `Payload { amount: u64 }`: a plain type to pass as a type argument.
fn payload_def() -> ContractTypeDef {
    struct_def("Payload", &[], vec![field("amount", ContractType::U64)])
}

/// `Boxed<T> { value: T }`: uses its parameter as a value.
fn boxed_def() -> ContractTypeDef {
    struct_def("Boxed", &["T"], vec![field("value", param("T"))])
}

/// `Envelope<T> { body: Encoded<T> }`: uses its parameter only inside
/// `Encoded`.
fn envelope_def() -> ContractTypeDef {
    struct_def("Envelope", &["T"], vec![field("body", encoded(param("T")))])
}

/// `Authorized<T> { auth: Signed<T> }`: uses its parameter only as a token's
/// payload type.
fn authorized_def() -> ContractTypeDef {
    struct_def("Authorized", &["T"], vec![field("auth", token(param("T")))])
}

// --- Canonicalization --------------------------------------------------------

/// Canonicalizes one anchored interface with a single method `run(arg)`,
/// plus `type_defs`.
fn canon_arg(
    arg: ContractType,
    type_defs: Vec<ContractTypeDef>,
) -> Result<ContractSpec, SpecToolError> {
    canon_method(vec![field("arg", arg)], ContractType::Void, type_defs)
}

fn canon_method(
    args: Vec<ContractField>,
    return_type: ContractType,
    type_defs: Vec<ContractTypeDef>,
) -> Result<ContractSpec, SpecToolError> {
    let mut fragments = vec![
        SpecFragment::SpecInterface {
            interface_fragment: SpecInterfaceFragment {
                interface_name: s("Demo"),
                interface_version: s("0.1.0"),
                declared_by: declarer(),
                throws: vec![].try_into().unwrap(),
                emits: vec![].try_into().unwrap(),
            },
        },
        SpecFragment::SpecMethod {
            method_fragment: SpecMethodFragment {
                interface_name: s("Demo"),
                interface_version: s("0.1.0"),
                declared_by: declarer(),
                method: ContractSpecMethod {
                    effect: None,
                    name: s("run"),
                    args: args.try_into().unwrap(),
                    return_type,
                },
            },
        },
        SpecFragment::InterfaceAnchor {
            interface_anchor: SpecInterfaceAnchor {
                interface_name: s("Demo"),
                interface_version: s("0.1.0"),
                declared_by: declarer(),
            },
        },
    ];
    fragments.extend(
        type_defs
            .into_iter()
            .map(|type_def| SpecFragment::SpecTypeDef { type_def }),
    );
    canonicalize_spec(&fragments)
}

/// Asserts that canonicalization fails with `InvalidType(detail)`, and that
/// the error displays as `invalid type: {detail}`.
#[track_caller]
fn assert_invalid(result: Result<ContractSpec, SpecToolError>, detail: &str) {
    let err = result.expect_err("expected an invalid type");
    assert_eq!(err, SpecToolError::InvalidType(detail.to_owned()));
    assert_eq!(err.to_string(), format!("invalid type: {detail}"));
}

/// The declared names of the spec's type defs, sorted.
fn def_names(spec: &ContractSpec) -> Vec<String> {
    let mut names: Vec<String> = spec
        .type_defs
        .iter()
        .map(|def| {
            let name = match def {
                ContractTypeDef::TypeDefStruct { struct_def } => {
                    &struct_def.name
                }
                ContractTypeDef::TypeDefEnum { enum_def } => &enum_def.name,
                ContractTypeDef::TypeDefUnion { union_def } => &union_def.name,
                _ => panic!("unexpected type def variant"),
            };
            String::from_utf8(name.declared.to_vec()).unwrap()
        })
        .collect();
    names.sort();
    names
}

const OPAQUE_POSITION: &str =
    "`Opaque` appears only inside `Encoded` or as a token's payload type";
const ANY_OF_POSITION: &str = "`AnyOf` appears only as a token's payload type";

// Type parameter declarations.

#[test]
fn generic_struct_and_union_defs_are_accepted() {
    let either = union_def(
        "Either",
        &["L", "R"],
        vec![("Left", param("L")), ("Right", param("R"))],
    );
    let spec = canon_method(
        vec![
            field("boxed", instance("Boxed", vec![ContractType::U32])),
            field(
                "either",
                instance("Either", vec![ContractType::U64, named("Payload")]),
            ),
        ],
        ContractType::Void,
        vec![boxed_def(), either.clone(), payload_def()],
    )
    .unwrap();
    assert_eq!(def_names(&spec), ["Boxed", "Either", "Payload"]);
    // The definitions keep their parameters.
    assert!(spec.type_defs.contains(&boxed_def()));
    assert!(spec.type_defs.contains(&either));
}

#[test]
fn empty_type_param_name_is_rejected() {
    assert_invalid(
        canon_arg(
            instance("Boxed", vec![ContractType::U32]),
            vec![struct_def("Boxed", &[""], vec![field("value", param(""))])],
        ),
        &format!("{}: a type parameter name is empty", id_str("Boxed")),
    );
}

#[test]
fn duplicate_type_param_is_rejected() {
    assert_invalid(
        canon_arg(
            instance("Pair", vec![ContractType::U32, ContractType::U32]),
            vec![struct_def(
                "Pair",
                &["T", "T"],
                vec![field("first", param("T"))],
            )],
        ),
        &format!("{}: type parameter `T` is declared twice", id_str("Pair")),
    );
}

#[test]
fn duplicate_type_param_on_a_union_is_rejected() {
    assert_invalid(
        canon_arg(
            instance("Either", vec![ContractType::U32, ContractType::U32]),
            vec![union_def("Either", &["T", "T"], vec![("Left", param("T"))])],
        ),
        &format!("{}: type parameter `T` is declared twice", id_str("Either")),
    );
}

// TypeParam scope.

#[test]
fn type_param_in_a_method_signature_is_rejected() {
    assert_invalid(
        canon_arg(param("T"), vec![]),
        "type parameter `T` is used outside a definition that declares it",
    );
}

#[test]
fn type_param_in_a_non_generic_def_is_rejected() {
    assert_invalid(
        canon_arg(
            named("Plain"),
            vec![struct_def("Plain", &[], vec![field("value", param("T"))])],
        ),
        "type parameter `T` is used outside a definition that declares it",
    );
}

#[test]
fn type_param_the_def_does_not_declare_is_rejected() {
    assert_invalid(
        canon_arg(
            instance("Boxed", vec![ContractType::U32]),
            vec![struct_def(
                "Boxed",
                &["T"],
                vec![field("value", param("U"))],
            )],
        ),
        "type parameter `U` is used outside a definition that declares it",
    );
}

#[test]
fn type_param_passed_on_to_another_generic_type_is_accepted() {
    // `Outer<T> { inner: Boxed<T> }`: the instance `Boxed<T>` is checked
    // only once `Outer` has an argument.
    let outer = struct_def(
        "Outer",
        &["T"],
        vec![field("inner", instance("Boxed", vec![param("T")]))],
    );
    let spec = canon_arg(
        instance("Outer", vec![ContractType::U32]),
        vec![outer, boxed_def()],
    )
    .unwrap();
    assert_eq!(def_names(&spec), ["Boxed", "Outer"]);
}

// Argument count.

#[test]
fn generic_type_without_args_is_rejected() {
    assert_invalid(
        canon_arg(named("Boxed"), vec![boxed_def()]),
        &format!("{} takes 1 type arguments, not 0", id_str("Boxed")),
    );
}

#[test]
fn generic_type_with_too_many_args_is_rejected() {
    assert_invalid(
        canon_arg(
            instance("Boxed", vec![ContractType::U32, ContractType::U64]),
            vec![boxed_def()],
        ),
        &format!("{} takes 1 type arguments, not 2", id_str("Boxed")),
    );
}

#[test]
fn non_generic_type_with_args_is_rejected() {
    assert_invalid(
        canon_arg(
            instance("Payload", vec![ContractType::U32]),
            vec![payload_def()],
        ),
        &format!("{} takes 0 type arguments, not 1", id_str("Payload")),
    );
}

#[test]
fn arg_count_is_checked_inside_a_def_too() {
    let outer = struct_def("Outer", &[], vec![field("inner", named("Boxed"))]);
    assert_invalid(
        canon_arg(named("Outer"), vec![outer, boxed_def()]),
        &format!("{} takes 1 type arguments, not 0", id_str("Boxed")),
    );
}

// Recursion.

#[test]
fn recursive_non_generic_type_is_accepted() {
    let node = struct_def(
        "Node",
        &[],
        vec![
            field("value", ContractType::U32),
            field("next", option(named("Node"))),
        ],
    );
    let spec = canon_arg(named("Node"), vec![node]).unwrap();
    assert_eq!(def_names(&spec), ["Node"]);
}

#[test]
fn generic_type_that_refers_to_itself_is_rejected() {
    let list = struct_def(
        "List",
        &["T"],
        vec![
            field("head", param("T")),
            field("tail", option(instance("List", vec![param("T")]))),
        ],
    );
    assert_invalid(
        canon_arg(instance("List", vec![ContractType::U32]), vec![list]),
        &format!(
            "generic type {} refers to itself; a generic type cannot be \
             recursive",
            id_str("List")
        ),
    );
}

#[test]
fn generic_type_that_refers_to_itself_through_another_def_is_rejected() {
    // `Tree<T> { node: Node }` and `Node { children: Vec<Tree<u32>> }`.
    let tree =
        struct_def("Tree", &["T"], vec![field("node", named("TreeNode"))]);
    let node = struct_def(
        "TreeNode",
        &[],
        vec![field(
            "children",
            ContractType::Vector {
                vector: thruput_contract_spec::ContractVectorType {
                    element: Box::new(instance(
                        "Tree",
                        vec![ContractType::U32],
                    )),
                    max_len: u32::MAX,
                },
            },
        )],
    );
    assert_invalid(
        canon_arg(instance("Tree", vec![ContractType::U32]), vec![tree, node]),
        &format!(
            "generic type {} refers to itself; a generic type cannot be \
             recursive",
            id_str("Tree")
        ),
    );
}

#[test]
fn generic_type_that_refers_to_itself_in_its_own_args_is_rejected() {
    // `Nest<T> { inner: Boxed<Nest<T>> }`.
    let nest = struct_def(
        "Nest",
        &["T"],
        vec![field(
            "inner",
            instance("Boxed", vec![instance("Nest", vec![param("T")])]),
        )],
    );
    assert_invalid(
        canon_arg(
            instance("Nest", vec![ContractType::U32]),
            vec![nest, boxed_def()],
        ),
        &format!(
            "generic type {} refers to itself; a generic type cannot be \
             recursive",
            id_str("Nest")
        ),
    );
}

// Opaque positions.

#[test]
fn opaque_inside_encoded_and_as_token_payload_is_accepted() {
    canon_method(
        vec![
            field("raw", encoded(ContractType::Opaque)),
            field("auth", token(ContractType::Opaque)),
        ],
        option(encoded(ContractType::Opaque)),
        vec![],
    )
    .unwrap();
}

#[test]
fn opaque_as_a_value_is_rejected() {
    assert_invalid(canon_arg(ContractType::Opaque, vec![]), OPAQUE_POSITION);
}

#[test]
fn opaque_nested_in_a_value_is_rejected() {
    assert_invalid(
        canon_arg(option(ContractType::Opaque), vec![]),
        OPAQUE_POSITION,
    );
}

#[test]
fn opaque_as_a_return_type_is_rejected() {
    assert_invalid(
        canon_method(vec![], ContractType::Opaque, vec![]),
        OPAQUE_POSITION,
    );
}

#[test]
fn opaque_as_a_struct_field_is_rejected() {
    assert_invalid(
        canon_arg(
            named("Plain"),
            vec![struct_def(
                "Plain",
                &[],
                vec![field("value", ContractType::Opaque)],
            )],
        ),
        OPAQUE_POSITION,
    );
}

#[test]
fn opaque_inside_encoded_inside_a_value_is_accepted() {
    // `Encoded` resets the position: what is inside it is bytes.
    canon_arg(
        ContractType::Tuple {
            tuple: vec![ContractType::U32, encoded(ContractType::Opaque)]
                .try_into()
                .unwrap(),
        },
        vec![],
    )
    .unwrap();
}

// AnyOf.

#[test]
fn any_of_as_token_payload_is_accepted() {
    let spec = canon_arg(
        token(any_of(vec![named("Payload"), ContractType::U64])),
        vec![payload_def()],
    )
    .unwrap();
    // A member's definition is reachable.
    assert_eq!(def_names(&spec), ["Payload"]);
}

#[test]
fn any_of_as_a_value_is_rejected() {
    assert_invalid(
        canon_arg(any_of(vec![ContractType::U32, ContractType::U64]), vec![]),
        ANY_OF_POSITION,
    );
}

#[test]
fn any_of_inside_encoded_is_rejected() {
    assert_invalid(
        canon_arg(
            encoded(any_of(vec![ContractType::U32, ContractType::U64])),
            vec![],
        ),
        ANY_OF_POSITION,
    );
}

#[test]
fn any_of_with_one_member_is_rejected() {
    assert_invalid(
        canon_arg(token(any_of(vec![ContractType::U32])), vec![]),
        "`AnyOf` has two or more members",
    );
}

#[test]
fn any_of_with_no_members_is_rejected() {
    assert_invalid(
        canon_arg(token(any_of(vec![])), vec![]),
        "`AnyOf` has two or more members",
    );
}

#[test]
fn any_of_with_a_duplicate_member_is_rejected() {
    assert_invalid(
        canon_arg(
            token(any_of(vec![
                ContractType::U32,
                ContractType::U64,
                ContractType::U32,
            ])),
            vec![],
        ),
        "`AnyOf` lists a member twice",
    );
}

#[test]
fn any_of_with_an_any_of_member_is_rejected() {
    assert_invalid(
        canon_arg(
            token(any_of(vec![
                ContractType::U32,
                any_of(vec![ContractType::U64, ContractType::Bool]),
            ])),
            vec![],
        ),
        ANY_OF_POSITION,
    );
}

#[test]
fn any_of_with_an_opaque_member_is_rejected() {
    assert_invalid(
        canon_arg(
            token(any_of(vec![ContractType::U32, ContractType::Opaque])),
            vec![],
        ),
        OPAQUE_POSITION,
    );
}

// Generic instances: positions are checked after substitution.

#[test]
fn opaque_arg_used_only_inside_encoded_is_accepted() {
    // `Envelope<Opaque>` where `Envelope<T> { body: Encoded<T> }`.
    let spec = canon_arg(
        instance("Envelope", vec![ContractType::Opaque]),
        vec![envelope_def()],
    )
    .unwrap();
    assert_eq!(def_names(&spec), ["Envelope"]);
}

#[test]
fn opaque_arg_used_as_a_value_is_rejected() {
    // `Boxed<Opaque>` where `Boxed<T> { value: T }`.
    assert_invalid(
        canon_arg(
            instance("Boxed", vec![ContractType::Opaque]),
            vec![boxed_def()],
        ),
        &format!(
            "in {}: {OPAQUE_POSITION}",
            instance_str("Boxed", "<Opaque>")
        ),
    );
}

#[test]
fn any_of_arg_used_as_a_token_payload_is_accepted() {
    canon_arg(
        instance(
            "Authorized",
            vec![any_of(vec![named("Payload"), ContractType::U64])],
        ),
        vec![authorized_def(), payload_def()],
    )
    .unwrap();
    canon_arg(
        instance("Authorized", vec![ContractType::Opaque]),
        vec![authorized_def()],
    )
    .unwrap();
}

#[test]
fn any_of_arg_used_as_a_value_is_rejected() {
    let err = canon_arg(
        instance(
            "Boxed",
            vec![any_of(vec![ContractType::U32, ContractType::U64])],
        ),
        vec![boxed_def()],
    )
    .unwrap_err();
    let SpecToolError::InvalidType(detail) = &err else {
        panic!("expected InvalidType, got {err:?}");
    };
    assert_eq!(
        detail,
        &format!(
            "in {}: {ANY_OF_POSITION}",
            instance_str("Boxed", "<AnyOf(u32, u64)>")
        ),
    );
}

#[test]
fn opaque_arg_reaching_a_value_through_another_instance_is_rejected() {
    // `Outer<Opaque>` where `Outer<T> { inner: Boxed<T> }`: the error names
    // both instances.
    let outer = struct_def(
        "Outer",
        &["T"],
        vec![field("inner", instance("Boxed", vec![param("T")]))],
    );
    assert_invalid(
        canon_arg(
            instance("Outer", vec![ContractType::Opaque]),
            vec![outer, boxed_def()],
        ),
        &format!(
            "in {}: in {}: {OPAQUE_POSITION}",
            instance_str("Outer", "<Opaque>"),
            instance_str("Boxed", "<Opaque>")
        ),
    );
}

#[test]
fn opaque_arg_reaching_encoded_through_another_instance_is_accepted() {
    // `Outer<Opaque>` where `Outer<T> { inner: Envelope<T> }`.
    let outer = struct_def(
        "Outer",
        &["T"],
        vec![field("inner", instance("Envelope", vec![param("T")]))],
    );
    canon_arg(
        instance("Outer", vec![ContractType::Opaque]),
        vec![outer, envelope_def()],
    )
    .unwrap();
}

#[test]
fn instance_inside_a_def_is_checked() {
    // A non-generic def that holds `Boxed<Opaque>` is as wrong as a method
    // that takes it.
    let holder = struct_def(
        "Holder",
        &[],
        vec![field(
            "boxed",
            instance("Boxed", vec![ContractType::Opaque]),
        )],
    );
    assert_invalid(
        canon_arg(named("Holder"), vec![holder, boxed_def()]),
        &format!(
            "in {}: {OPAQUE_POSITION}",
            instance_str("Boxed", "<Opaque>")
        ),
    );
}

#[test]
fn instance_in_a_union_case_is_checked() {
    let maybe = union_def("Maybe", &["T"], vec![("Just", param("T"))]);
    canon_arg(
        instance("Maybe", vec![ContractType::U32]),
        vec![maybe.clone()],
    )
    .unwrap();
    assert_invalid(
        canon_arg(instance("Maybe", vec![ContractType::Opaque]), vec![maybe]),
        &format!(
            "in {}: {OPAQUE_POSITION}",
            instance_str("Maybe", "<Opaque>")
        ),
    );
}

// Reachability through type arguments.

#[test]
fn defs_named_in_type_args_are_reachable() {
    // `Payload` is named only as an argument of `Boxed`; `Inner` only as an
    // argument nested inside another argument.
    let spec = canon_method(
        vec![
            field("boxed", instance("Boxed", vec![named("Payload")])),
            field(
                "nested",
                instance(
                    "Envelope",
                    vec![instance("Boxed", vec![named("Inner")])],
                ),
            ),
        ],
        ContractType::Void,
        vec![
            boxed_def(),
            envelope_def(),
            payload_def(),
            struct_def("Inner", &[], vec![field("x", ContractType::U8)]),
            // Not reachable: shaken out.
            struct_def("Unused", &[], vec![field("x", ContractType::U8)]),
        ],
    )
    .unwrap();
    assert_eq!(def_names(&spec), ["Boxed", "Envelope", "Inner", "Payload"]);
}

#[test]
fn missing_def_named_in_a_type_arg_is_rejected() {
    assert_eq!(
        canon_arg(
            instance("Boxed", vec![named("Missing")]),
            vec![boxed_def()]
        ),
        Err(SpecToolError::MissingTypeDef(id_str("Missing")))
    );
}

#[test]
fn defs_named_in_encoded_and_token_payloads_are_reachable() {
    let spec = canon_method(
        vec![
            field("packed", encoded(named("Payload"))),
            field("auth", token(named("Inner"))),
        ],
        ContractType::Void,
        vec![
            payload_def(),
            struct_def("Inner", &[], vec![field("x", ContractType::U8)]),
        ],
    )
    .unwrap();
    assert_eq!(def_names(&spec), ["Inner", "Payload"]);
}

// --- JSON rendering ----------------------------------------------------------

fn id_json(declared: &str) -> serde_json::Value {
    json!({
        "crate": "testcrate",
        "major": "0",
        "module_path": "testcrate",
        "declared": declared,
    })
}

#[test]
fn named_renders_args_only_when_present() {
    assert_eq!(
        type_to_json(&named("Payload")),
        json!({"kind": "named", "name": id_json("Payload")})
    );
    assert_eq!(
        type_to_json(&instance(
            "Pair",
            vec![ContractType::U32, named("Payload")]
        )),
        json!({
            "kind": "named",
            "name": id_json("Pair"),
            "args": [
                {"kind": "u32"},
                {"kind": "named", "name": id_json("Payload")},
            ],
        })
    );
}

#[test]
fn new_type_kinds_render() {
    assert_eq!(
        type_to_json(&token(named("Payload"))),
        json!({
            "kind": "signed_token",
            "payload": {"kind": "named", "name": id_json("Payload")},
        })
    );
    assert_eq!(
        type_to_json(&token(ContractType::Opaque)),
        json!({"kind": "signed_token", "payload": {"kind": "opaque"}})
    );
    assert_eq!(
        type_to_json(&encoded(ContractType::U64)),
        json!({"kind": "encoded", "inner": {"kind": "u64"}})
    );
    assert_eq!(
        type_to_json(&ContractType::Opaque),
        json!({"kind": "opaque"})
    );
    assert_eq!(
        type_to_json(&any_of(vec![ContractType::U32, ContractType::Bool])),
        json!({"kind": "any_of", "members": [{"kind": "u32"}, {"kind": "bool"}]})
    );
    assert_eq!(
        type_to_json(&param("T")),
        json!({"kind": "type_param", "name": "T"})
    );
}

#[test]
fn type_params_render_only_when_present() {
    assert_eq!(
        type_def_to_json(&boxed_def()),
        json!({
            "kind": "struct",
            "name": id_json("Boxed"),
            "type_params": ["T"],
            "fields": [
                {"name": "value", "type": {"kind": "type_param", "name": "T"}},
            ],
        })
    );
    assert_eq!(
        type_def_to_json(&union_def(
            "Either",
            &["L", "R"],
            vec![("Left", param("L"))]
        ))["type_params"],
        json!(["L", "R"])
    );

    let plain_struct = type_def_to_json(&payload_def());
    assert!(plain_struct.get("type_params").is_none(), "{plain_struct}");
    let plain_union = type_def_to_json(&union_def(
        "Choice",
        &[],
        vec![("A", ContractType::U8)],
    ));
    assert!(plain_union.get("type_params").is_none(), "{plain_union}");
}
