//! The rules for generic types and for the `Encoded`, `Opaque`, `AnyOf` and
//! `TypeParam` kinds, checked at the end of canonicalization, and how those
//! kinds render as JSON.
//!
//! Every case canonicalizes against the same pool of fixture definitions in
//! crate `c` (so `Box` renders as `c::Box (c@0)`). Definitions a case does
//! not reach are shaken out before the rules run, so each case checks only
//! what it names.

use serde_json::json;
use thruput_contract_spec::ContractType::{Bool, Opaque, U8, U32, U64, Void};
use thruput_contract_spec::{
    ContractField, ContractNamedType, ContractSpec, ContractSpecId,
    ContractSpecInterface, ContractSpecMethod, ContractSpecString,
    ContractStructDef, ContractType, ContractTypeDef, ContractUnionCase,
    ContractUnionCaseType, ContractUnionDef, SpecFragment,
    SpecInterfaceAnchor, SpecInterfaceFragment, SpecMethodFragment,
};
use thruput_spec_tool::{
    SpecToolError, canonicalize_spec, check_spec_types, type_def_to_json,
    type_to_json,
};
use xdrs::VecM;

type Canonical = Result<ContractSpec, SpecToolError>;

fn s(value: &str) -> ContractSpecString {
    ContractSpecString::try_from(value).unwrap()
}

fn spec_id(krate: &str, major: &str, declared: &str) -> ContractSpecId {
    let (crate_name, major, declared) = (s(krate), s(major), s(declared));
    let module_path = crate_name.clone();
    ContractSpecId {
        crate_name,
        major,
        module_path,
        declared,
    }
}

// --- Type constructors -------------------------------------------------------

fn vec_m<T, const N: usize>(items: [T; N]) -> VecM<T> {
    Vec::from(items).try_into().unwrap()
}

fn named(declared: &str) -> ContractType {
    instance(declared, [])
}

fn instance<const N: usize>(
    declared: &str,
    args: [ContractType; N],
) -> ContractType {
    let name = spec_id("c", "0", declared);
    let args = vec_m(args);
    ContractType::Named {
        named: ContractNamedType { name, args },
    }
}

fn param(name: &str) -> ContractType {
    let type_param = s(name);
    ContractType::TypeParam { type_param }
}

fn token(payload: ContractType) -> ContractType {
    let signed_token_payload = Box::new(payload);
    ContractType::SignedToken {
        signed_token_payload,
    }
}

fn encoded(inner: ContractType) -> ContractType {
    let encoded_inner = Box::new(inner);
    ContractType::Encoded { encoded_inner }
}

fn option(inner: ContractType) -> ContractType {
    let option_inner = Box::new(inner);
    ContractType::Option { option_inner }
}

fn any_of<const N: usize>(members: [ContractType; N]) -> ContractType {
    let any_of = vec_m(members);
    ContractType::AnyOf { any_of }
}

fn tuple<const N: usize>(items: [ContractType; N]) -> ContractType {
    let tuple = vec_m(items);
    ContractType::Tuple { tuple }
}

fn names(names: &[&str]) -> VecM<ContractSpecString> {
    names
        .iter()
        .map(|name| s(name))
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

/// A struct def named `declared` with these type parameters and fields.
fn struct_def<const N: usize>(
    declared: &str,
    type_params: &[&str],
    fields: [(&str, ContractType); N],
) -> ContractTypeDef {
    let fields = fields.map(|(name, ty)| ContractField { name: s(name), ty });
    ContractTypeDef::TypeDefStruct {
        struct_def: ContractStructDef {
            name: spec_id("c", "0", declared),
            type_params: names(type_params),
            fields: vec_m(fields),
        },
    }
}

/// A union def named `declared` whose cases each carry one tuple item.
fn union_def<const N: usize>(
    declared: &str,
    type_params: &[&str],
    cases: [(&str, ContractType); N],
) -> ContractTypeDef {
    let case = |((name, ty), discriminant): ((&str, _), _)| {
        let tuple = vec_m([ty]);
        let case_type = ContractUnionCaseType::UnionCaseTuple { tuple };
        let name = s(name);
        ContractUnionCase {
            name,
            discriminant,
            case_type,
        }
    };
    let cases: Vec<_> = cases.into_iter().zip(0..).map(case).collect();
    ContractTypeDef::TypeDefUnion {
        union_def: ContractUnionDef {
            name: spec_id("c", "0", declared),
            type_params: names(type_params),
            cases: cases.try_into().unwrap(),
        },
    }
}

/// The fixture definitions, all in crate `c`.
fn fixtures() -> Vec<ContractTypeDef> {
    let (t, l, r) = (|| param("T"), param("L"), param("R"));
    let list_tail = option(instance("List", [t()]));
    let nest_inner = instance("Box", [instance("Nest", [t()])]);
    vec![
        // Valid definitions.
        struct_def("Payload", &[], [("amount", U64)]),
        struct_def("Inner", &[], [("x", U8)]),
        // `Node { v: u32, next: Option<Node> }`.
        struct_def("Node", &[], [("v", U32), ("next", option(named("Node")))]),
        // `Box<T> { value: T }`: uses `T` as a value.
        struct_def("Box", &["T"], [("value", t())]),
        // `Env<T> { body: Encoded<T> }`: uses `T` only in `Encoded`.
        struct_def("Env", &["T"], [("body", encoded(t()))]),
        // `Auth<T> { auth: Signed<T> }`: `T` only as a token payload.
        struct_def("Auth", &["T"], [("auth", token(t()))]),
        // `Wrap<T> { inner: Box<T> }` and `Seal<T> { inner: Env<T> }`.
        struct_def("Wrap", &["T"], [("inner", instance("Box", [t()]))]),
        struct_def("Seal", &["T"], [("inner", instance("Env", [t()]))]),
        union_def("Either", &["L", "R"], [("Left", l), ("Right", r)]),
        union_def("Maybe", &["T"], [("Just", t())]),
        // Broken definitions, each reached only by the case that names it:
        // `Empty<>` and `Twice<T, T>` (a struct) or `TwiceU<T, T>` (a union)
        // declare bad parameters, `Stray<T>` uses an undeclared `U`, and
        // each `Holds*` holds `T`, `Box`, `Opaque` or `Box<Opaque>`.
        struct_def("Empty", &[""], [("v", param(""))]),
        struct_def("Twice", &["T", "T"], [("v", t())]),
        union_def("TwiceU", &["T", "T"], [("Left", t())]),
        struct_def("Stray", &["T"], [("v", param("U"))]),
        struct_def("HoldsT", &[], [("v", t())]),
        struct_def("HoldsBox", &[], [("v", named("Box"))]),
        struct_def("HoldsOpaque", &[], [("v", Opaque)]),
        struct_def("HoldsBO", &[], [("v", instance("Box", [Opaque]))]),
        // `List<T> { head: T, tail: Option<List<T>> }`.
        struct_def("List", &["T"], [("head", t()), ("tail", list_tail)]),
        // `Tree<T> { node: TreeNode }`, `TreeNode { v: Option<Tree<u32>> }`.
        struct_def("Tree", &["T"], [("node", named("TreeNode"))]),
        struct_def("TreeNode", &[], [("v", option(instance("Tree", [U32])))]),
        // `Nest<T> { inner: Box<Nest<T>> }`.
        struct_def("Nest", &["T"], [("inner", nest_inner)]),
    ]
}

/// The declared name of `def`.
fn declared(def: &ContractTypeDef) -> String {
    let json = type_def_to_json(def);
    json["name"]["declared"].as_str().unwrap().to_owned()
}

/// The fixture definition named `name`.
fn fixture(name: &str) -> ContractTypeDef {
    fixtures()
        .into_iter()
        .find(|def| declared(def) == name)
        .unwrap()
}

// --- Canonicalization --------------------------------------------------------

/// Canonicalizes one anchored interface whose single method takes `arg` and
/// returns `ret`, plus every fixture definition.
fn canon(arg: ContractType, ret: ContractType) -> Canonical {
    canonicalize_spec(&fragments(arg, ret))
}

/// The fragments of an interface with one method, `run(arg) -> ret`, and
/// every fixture definition.
fn fragments(arg: ContractType, ret: ContractType) -> Vec<SpecFragment> {
    let (interface_name, interface_version) = (s("Demo"), s("0.1.0"));
    let declared_by = spec_id("test_if", "0.1", "Iface");
    let mut fragments = vec![
        SpecFragment::SpecInterface {
            interface_fragment: SpecInterfaceFragment {
                interface_name: interface_name.clone(),
                interface_version: interface_version.clone(),
                declared_by: declared_by.clone(),
                throws: vec_m([]),
                emits: vec_m([]),
            },
        },
        SpecFragment::SpecMethod {
            method_fragment: SpecMethodFragment {
                interface_name: interface_name.clone(),
                interface_version: interface_version.clone(),
                declared_by: declared_by.clone(),
                method: ContractSpecMethod {
                    effect: None,
                    name: s("run"),
                    args: vec_m([ContractField {
                        name: s("arg"),
                        ty: arg,
                    }]),
                    return_type: ret,
                },
            },
        },
        SpecFragment::InterfaceAnchor {
            interface_anchor: SpecInterfaceAnchor {
                interface_name,
                interface_version,
                declared_by,
            },
        },
    ];
    fragments.extend(
        fixtures()
            .into_iter()
            .map(|type_def| SpecFragment::SpecTypeDef { type_def }),
    );
    fragments
}

// --- Rules -------------------------------------------------------------------

const OPAQUE: &str =
    "`Opaque` appears only inside `Encoded` or as a token's payload type";
const ANY_OF: &str = "`AnyOf` appears only as a token's payload type";
const ANY_OF_SIZE: &str = "`AnyOf` has two or more members";
const ANY_OF_TWICE: &str = "`AnyOf` lists a member twice";
const TOKEN_IN_ENCODED: &str = "`Encoded` cannot hold an auth token: a token's handle is not part of its encoding";

fn undeclared(param: &str) -> String {
    format!(
        "type parameter `{param}` is used outside a definition that \
         declares it"
    )
}

fn twice(declared: &str) -> String {
    format!("c::{declared} (c@0): type parameter `T` is declared twice")
}

fn takes(declared: &str, wanted: usize, got: usize) -> String {
    format!("c::{declared} (c@0) takes {wanted} type arguments, not {got}")
}

fn recursive(declared: &str) -> String {
    format!(
        "generic type c::{declared} (c@0) refers to itself; a generic type \
         cannot be recursive"
    )
}

/// `detail`, found while checking the instance `c::{instance}`.
fn inside(instance: &str, detail: &str) -> String {
    format!("in c::{instance} (c@0): {detail}")
}

/// Asserts that `result` failed with exactly `InvalidType(detail)`, which
/// displays as `invalid type: {detail}`.
#[track_caller]
fn assert_invalid(label: &str, result: Canonical, detail: &str) {
    let err = result.expect_err(label);
    let expected = SpecToolError::InvalidType(detail.to_owned());
    assert_eq!(err, expected, "case: {label}");
    let message = format!("invalid type: {detail}");
    assert_eq!(err.to_string(), message, "case: {label}");
}

/// Each case breaks one rule: canonicalizing a method that takes the arg
/// must fail with exactly the message.
#[test]
fn rejected_specs() {
    let box_opaque = inside("Box<Opaque>", OPAQUE);
    let wrap_opaque = inside("Wrap<Opaque>", OPAQUE);
    let maybe_opaque = inside("Maybe<Opaque>", OPAQUE);
    let u32_u64 = || any_of([U32, U64]);
    let cases: &[(&str, ContractType, &str)] = &[
        // Type parameter declarations. The definition is checked before
        // any use of it, so a bare reference is enough.
        (
            "empty param name",
            named("Empty"),
            "c::Empty (c@0): a type parameter name is empty",
        ),
        ("param twice, struct", named("Twice"), &twice("Twice")),
        ("param twice, union", named("TwiceU"), &twice("TwiceU")),
        // TypeParam scope.
        ("param in a method", param("T"), &undeclared("T")),
        ("param in a plain def", named("HoldsT"), &undeclared("T")),
        ("param not declared", named("Stray"), &undeclared("U")),
        // Argument count.
        ("no args", named("Box"), &takes("Box", 1, 0)),
        ("2 args", instance("Box", [U32, U64]), &takes("Box", 1, 2)),
        (
            "args, not generic",
            instance("Payload", [U32]),
            &takes("Payload", 0, 1),
        ),
        ("no args in a def", named("HoldsBox"), &takes("Box", 1, 0)),
        // Recursion, also checked before any use.
        ("self", named("List"), &recursive("List")),
        ("self through a def", named("Tree"), &recursive("Tree")),
        ("self in its args", named("Nest"), &recursive("Nest")),
        // Opaque positions.
        ("opaque arg", Opaque, OPAQUE),
        ("opaque in an Option", option(Opaque), OPAQUE),
        ("opaque struct field", named("HoldsOpaque"), OPAQUE),
        // AnyOf.
        ("any_of arg", u32_u64(), ANY_OF),
        ("any_of in Encoded", encoded(u32_u64()), ANY_OF),
        ("any_of of one", token(any_of([U32])), ANY_OF_SIZE),
        ("any_of of none", token(any_of([])), ANY_OF_SIZE),
        ("any_of twice", token(any_of([U32, U64, U32])), ANY_OF_TWICE),
        ("nested any_of", token(any_of([Bool, u32_u64()])), ANY_OF),
        ("any_of with opaque", token(any_of([U32, Opaque])), OPAQUE),
        // A token's handle is not in its encoding.
        ("token in Encoded", encoded(token(U64)), TOKEN_IN_ENCODED),
        (
            "token in Encoded, through a def",
            encoded(instance("Auth", [U64])),
            TOKEN_IN_ENCODED,
        ),
        (
            "token in Encoded, through an arg",
            instance("Env", [token(U64)]),
            &inside("Env<Signed(u64)>", TOKEN_IN_ENCODED),
        ),
        // Generic instances: positions are checked after substitution.
        ("Box<Opaque>", instance("Box", [Opaque]), &box_opaque),
        (
            "Box<AnyOf>",
            instance("Box", [u32_u64()]),
            &inside("Box<AnyOf(u32, u64)>", ANY_OF),
        ),
        ("Wrap<Opaque>", instance("Wrap", [Opaque]), &wrap_opaque),
        ("Box<Opaque> in a def", named("HoldsBO"), &box_opaque),
        ("Maybe<Opaque>", instance("Maybe", [Opaque]), &maybe_opaque),
    ];
    for (label, arg, detail) in cases {
        assert_invalid(label, canon(arg.clone(), Void), detail);
    }
    assert_invalid("opaque return type", canon(U32, Opaque), OPAQUE);
}

/// Each case follows the rules: canonicalizing a method that takes the arg
/// must succeed, keep exactly the listed definitions (every other fixture is
/// shaken out), and keep each one unchanged, type parameters and all.
#[test]
fn accepted_specs() {
    let payload_u64 = || any_of([named("Payload"), U64]);
    let opaque_pair = tuple([encoded(Opaque), token(Opaque)]);
    let box_inner = instance("Box", [named("Inner")]);
    let box_payload = instance("Box", [named("Payload")]);
    let in_args = tuple([box_payload, instance("Env", [box_inner])]);
    let in_payloads =
        tuple([encoded(named("Payload")), token(named("Inner"))]);
    let cases: &[(&str, ContractType, &[&str])] = &[
        (
            "generic struct and union",
            tuple([
                instance("Box", [U32]),
                instance("Either", [U64, named("Payload")]),
            ]),
            &["Box", "Either", "Payload"],
        ),
        // `Box<T>` is checked only once `Wrap` has an argument.
        ("param passed on", instance("Wrap", [U32]), &["Box", "Wrap"]),
        ("recursive plain type", named("Node"), &["Node"]),
        ("opaque in Encoded and a token", opaque_pair, &[]),
        // A member's definition is reachable.
        ("any_of payload", token(payload_u64()), &["Payload"]),
        ("Env<Opaque>", instance("Env", [Opaque]), &["Env"]),
        (
            "Auth<AnyOf>",
            instance("Auth", [payload_u64()]),
            &["Auth", "Payload"],
        ),
        ("Auth<Opaque>", instance("Auth", [Opaque]), &["Auth"]),
        // `Seal<T> { inner: Env<T> }` reaches `Encoded`.
        ("Seal<Opaque>", instance("Seal", [Opaque]), &["Env", "Seal"]),
        ("Maybe<u32>", instance("Maybe", [U32]), &["Maybe"]),
        // `Payload` is named only as an argument of `Box`, `Inner` only
        // inside another argument.
        (
            "defs in type args",
            in_args,
            &["Box", "Env", "Inner", "Payload"],
        ),
        (
            "defs in Encoded and a token",
            in_payloads,
            &["Inner", "Payload"],
        ),
    ];
    let returns_opaque = canon(U32, option(encoded(Opaque)));
    let results = cases
        .iter()
        .map(|(label, arg, names)| (*label, canon(arg.clone(), Void), *names))
        .chain([("Encoded<Opaque> in the return", returns_opaque, &[][..])]);
    for (label, result, names) in results {
        let spec = result.unwrap_or_else(|err| panic!("case {label}: {err}"));
        let mut kept: Vec<_> = spec.type_defs.iter().map(declared).collect();
        kept.sort();
        assert_eq!(kept, names, "case: {label}");
        for def in spec.type_defs.iter() {
            assert_eq!(def, &fixture(&declared(def)), "case: {label}");
        }
        assert_eq!(check_spec_types(&spec), Ok(()), "case: {label}");
    }
}

/// A spec read from an artifact or chain was not built by canonicalization,
/// so the check itself rejects a type it does not define.
#[test]
fn checking_a_spec_rejects_a_missing_def() {
    let mut spec = canon(U32, Void).unwrap();
    spec.interfaces.0[0].methods.0[0].return_type = named("Missing");
    assert_eq!(
        check_spec_types(&spec),
        Err(SpecToolError::MissingTypeDef("c::Missing (c@0)".to_owned()))
    );
}

/// A spec of `D{i}<T> { next: D{i+1}<(T, T)> }` for `i` below `depth`,
/// ending in `D{depth}<T> { last: last }`, whose one method takes `arg`.
/// Each step doubles the argument, so instances grow far faster than the
/// spec.
fn doubling_spec(
    depth: usize,
    last: ContractType,
    arg: ContractType,
) -> ContractSpec {
    let def = |i: usize| {
        let (field, ty) = if i == depth {
            ("last", last.clone())
        } else {
            let pair = tuple([param("T"), param("T")]);
            ("next", instance(&format!("D{}", i + 1), [pair]))
        };
        struct_def(&format!("D{i}"), &["T"], [(field, ty)])
    };
    ContractSpec {
        interfaces: vec_m([ContractSpecInterface {
            name: s("Demo"),
            vers: s("0.1.0"),
            throws: vec_m([]),
            methods: vec_m([ContractSpecMethod {
                effect: None,
                name: s("run"),
                args: vec_m([ContractField {
                    name: s("arg"),
                    ty: instance("D0", [arg]),
                }]),
                return_type: Void,
            }]),
        }]),
        type_defs: (0..=depth)
            .map(def)
            .collect::<Vec<_>>()
            .try_into()
            .unwrap(),
        events: vec_m([]),
    }
}

/// A spec read from chain is untrusted, so the check stops once instances
/// outgrow it. An error names only the outermost instance, whose argument
/// the spec writes, not the inner ones, whose arguments have doubled at
/// each step.
#[test]
fn checking_instances_that_outgrow_the_spec_stops() {
    let too_big = doubling_spec(40, param("T"), U8);
    let steps = "checking the spec's types takes more than 1000000 steps";
    assert_eq!(
        check_spec_types(&too_big),
        Err(SpecToolError::InvalidType(inside("D0<u8>", steps)))
    );

    let token_deep_inside = doubling_spec(14, encoded(param("T")), token(U8));
    assert_eq!(
        check_spec_types(&token_deep_inside),
        Err(SpecToolError::InvalidType(inside(
            "D0<Signed(u8)>",
            TOKEN_IN_ENCODED
        )))
    );

    // A wide argument used in many places: the copy, not the check, would
    // outgrow memory, so building it takes steps too.
    let wide = |ty: ContractType| ContractType::Tuple {
        tuple: vec![ty; 10_000].try_into().unwrap(),
    };
    let wide_copies = doubling_spec(0, wide(param("T")), wide(U8));
    assert!(matches!(
        check_spec_types(&wide_copies),
        Err(SpecToolError::InvalidType(detail)) if detail.ends_with(steps)
    ));
}

#[test]
fn missing_def_named_in_a_type_arg_is_rejected() {
    assert_eq!(
        canon(instance("Box", [named("Missing")]), Void),
        Err(SpecToolError::MissingTypeDef("c::Missing (c@0)".to_owned()))
    );
}

/// `AnyOf` members are a set: two fragments that list one set in different
/// orders describe one method, and the spec lists the members sorted.
#[test]
fn any_of_member_order_does_not_matter() {
    let mut both = fragments(Void, token(any_of([U64, U32])));
    both.extend(
        fragments(Void, token(any_of([U32, U64])))
            .into_iter()
            .filter(|fragment| {
                matches!(fragment, SpecFragment::SpecMethod { .. })
            }),
    );
    let spec = canonicalize_spec(&both).unwrap();
    assert_eq!(
        spec.interfaces[0].methods[0].return_type,
        token(any_of([U32, U64]))
    );
}

// --- JSON rendering ----------------------------------------------------------

#[test]
fn types_and_type_params_render_as_json() {
    let id_json = |declared: &str| {
        let (krate, major) = ("c", "0");
        json!({"crate": krate, "major": major, "module_path": krate, "declared": declared})
    };
    let payload = json!({"kind": "named", "name": id_json("Payload")});
    let opaque = json!({"kind": "opaque"});
    let (u32_json, bool_json) =
        (json!({"kind": "u32"}), json!({"kind": "bool"}));
    let types = [
        // A non-generic `Named` has no `args`.
        (named("Payload"), payload.clone()),
        (
            instance("Pair", [U32, named("Payload")]),
            json!({
                "kind": "named",
                "name": id_json("Pair"),
                "args": [u32_json, payload],
            }),
        ),
        (
            token(named("Payload")),
            json!({"kind": "signed_token", "payload": payload}),
        ),
        (
            token(Opaque),
            json!({"kind": "signed_token", "payload": opaque}),
        ),
        (
            encoded(U64),
            json!({"kind": "encoded", "inner": {"kind": "u64"}}),
        ),
        (Opaque, opaque),
        (
            any_of([U32, Bool]),
            json!({"kind": "any_of", "members": [u32_json, bool_json]}),
        ),
        (param("T"), json!({"kind": "type_param", "name": "T"})),
    ];
    for (ty, expected) in types {
        assert_eq!(type_to_json(&ty), expected, "type: {ty:?}");
    }

    // `type_params` renders only for a generic definition.
    let t = json!({"kind": "type_param", "name": "T"});
    assert_eq!(
        type_def_to_json(&fixture("Box")),
        json!({
            "kind": "struct",
            "name": id_json("Box"),
            "type_params": ["T"],
            "fields": [{"name": "value", "type": t}],
        })
    );
    let either = type_def_to_json(&fixture("Either"));
    assert_eq!(either["type_params"], json!(["L", "R"]));
    for plain in [fixture("Payload"), union_def("Choice", &[], [("A", U8)])] {
        let rendered = type_def_to_json(&plain);
        assert!(rendered.get("type_params").is_none(), "{rendered}");
    }
}
