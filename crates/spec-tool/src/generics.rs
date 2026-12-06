//! The rules `contract_spec.x` sets for generic types and for the `Encoded`,
//! `Opaque`, `AnyOf` and `TypeParam` kinds.
//!
//! - A definition's `type_params` are non-empty names, with no name twice,
//!   and `TypeParam` names one of the enclosing definition's parameters.
//! - A `Named` type passes one argument per parameter of its definition.
//! - A generic definition does not refer to itself, directly or through
//!   other definitions, so substitution always ends.
//! - After substitution, `Opaque` appears only as the inner type of `Encoded`
//!   or as a token's payload type, and `AnyOf` only as a token's payload
//!   type: neither has a value encoding.
//! - `AnyOf` has two or more members, none listed twice, none `AnyOf` or
//!   `Opaque`.
//! - `Encoded`'s inner type reaches no auth token: a token's handle travels
//!   beside the call, not in its encoding, so it would not survive.
//!
//! Positions are checked after substitution: `Envelope<Opaque>` is valid
//! when `Envelope<T>` uses `T` only inside `Encoded`. So each instance of a
//! generic type that the spec uses is checked with its arguments in place.

use crate::{SpecToolError, spec_str_lossy};
use std::collections::{BTreeMap, BTreeSet};
use thruput_contract_spec::{
    ContractEventDef, ContractNamedType, ContractSpecId,
    ContractSpecInterface, ContractSpecString, ContractType, ContractTypeDef,
    ContractUnionCaseType, SpecFragment,
};

/// `fragment` with the members of each `AnyOf` sorted, at any depth. The
/// format compares an `AnyOf`'s members as a set, so two fragments that list
/// one set in different orders describe the same type, and must compare
/// equal when spec-tool merges them.
pub(crate) fn sort_any_of_members(fragment: &SpecFragment) -> SpecFragment {
    let mut fragment = fragment.clone();
    let types: Vec<&mut ContractType> = match &mut fragment {
        SpecFragment::SpecInterface { interface_fragment } => {
            interface_fragment
                .throws
                .0
                .iter_mut()
                .map(|exn| &mut exn.ty)
                .collect()
        }
        SpecFragment::SpecMethod { method_fragment } => {
            let method = &mut method_fragment.method;
            method
                .args
                .0
                .iter_mut()
                .map(|arg| &mut arg.ty)
                .chain(std::iter::once(&mut method.return_type))
                .collect()
        }
        SpecFragment::SpecTypeDef { type_def }
        | SpecFragment::ExportedSpecTypeDef { type_def } => match type_def {
            ContractTypeDef::TypeDefStruct { struct_def } => struct_def
                .fields
                .0
                .iter_mut()
                .map(|field| &mut field.ty)
                .collect(),
            ContractTypeDef::TypeDefUnion { union_def } => union_def
                .cases
                .0
                .iter_mut()
                .flat_map(|case| match &mut case.case_type {
                    ContractUnionCaseType::UnionCaseTuple { tuple } => {
                        tuple.0.iter_mut().collect::<Vec<_>>()
                    }
                    ContractUnionCaseType::UnionCaseStruct {
                        struct_fields,
                    } => struct_fields
                        .0
                        .iter_mut()
                        .map(|field| &mut field.ty)
                        .collect(),
                    _ => Vec::new(),
                })
                .collect(),
            _ => Vec::new(),
        },
        SpecFragment::SpecEvent { event_def }
        | SpecFragment::ExportedSpecEvent { event_def } => event_def
            .topics
            .0
            .iter_mut()
            .chain(event_def.fields.0.iter_mut())
            .map(|field| &mut field.ty)
            .collect(),
        _ => Vec::new(),
    };
    for ty in types {
        sort_type(ty);
    }
    fragment
}

fn sort_type(ty: &mut ContractType) {
    match ty {
        ContractType::AnyOf { any_of } => {
            any_of.0.iter_mut().for_each(sort_type);
            any_of.0.sort();
        }
        ContractType::Named { named } => {
            named.args.0.iter_mut().for_each(sort_type)
        }
        ContractType::Option { option_inner } => sort_type(option_inner),
        ContractType::Vector { vector } => sort_type(&mut vector.element),
        ContractType::Array { array } => sort_type(&mut array.element),
        ContractType::Tuple { tuple } => {
            tuple.0.iter_mut().for_each(sort_type)
        }
        ContractType::SignedToken {
            signed_token_payload,
        } => sort_type(signed_token_payload),
        ContractType::Encoded { encoded_inner } => sort_type(encoded_inner),
        _ => {}
    }
}

/// What the wire carries where a type sits.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    /// A value, encoded in place.
    Value,
    /// The inner type of `Encoded`: bytes on the wire.
    EncodedInner,
    /// A token's payload type: no bytes on the wire.
    TokenPayload,
    /// A type argument. What it may be depends on where its definition uses
    /// the parameter, so it is checked again in each instance.
    TypeArgument,
}

/// Checks every type the spec uses: method signatures, exception payloads,
/// event fields and type definitions.
pub(crate) fn check_types(
    interfaces: &[ContractSpecInterface],
    type_defs: &[ContractTypeDef],
    events: &[ContractEventDef],
) -> Result<(), SpecToolError> {
    let mut checker = Checker::new(type_defs)?;
    for def in type_defs {
        checker.check_def(def)?;
    }
    for interface in interfaces {
        for exn in interface.throws.iter() {
            checker.check(&exn.ty, Position::Value, &[])?;
        }
        for method in interface.methods.iter() {
            for arg in method.args.iter() {
                checker.check(&arg.ty, Position::Value, &[])?;
            }
            checker.check(&method.return_type, Position::Value, &[])?;
        }
    }
    for event in events {
        for field in event.topics.iter().chain(event.fields.iter()) {
            checker.check(&field.ty, Position::Value, &[])?;
        }
    }
    Ok(())
}

/// The most steps the check takes. A type argument is copied into each
/// place its parameter appears, so an instance can be much larger than the
/// spec that declares it, and a spec read from chain is untrusted. A real
/// spec takes far fewer.
const MAX_CHECK_STEPS: usize = 1_000_000;

struct Checker<'a> {
    defs: BTreeMap<&'a ContractSpecId, &'a ContractTypeDef>,
    /// Instances of generic types already checked with their arguments.
    checked: BTreeSet<ContractNamedType>,
    /// Definitions an `Encoded` check has walked. None reaches an auth token
    /// through its own fields: a walk that found one failed the check.
    token_free: BTreeSet<ContractSpecId>,
    /// Steps left before the check gives up.
    steps: usize,
    /// How many generic instances the check is inside.
    nesting: usize,
}

fn invalid(detail: String) -> SpecToolError {
    SpecToolError::InvalidType(detail)
}

impl<'a> Checker<'a> {
    fn new(type_defs: &'a [ContractTypeDef]) -> Result<Self, SpecToolError> {
        let defs = type_defs
            .iter()
            .filter_map(|def| def_name(def).map(|name| (name, def)))
            .collect();
        let mut checker = Self {
            defs,
            checked: BTreeSet::new(),
            token_free: BTreeSet::new(),
            steps: MAX_CHECK_STEPS,
            nesting: 0,
        };
        for def in type_defs {
            checker.reject_self_reference(def)?;
        }
        Ok(checker)
    }

    /// A definition's own body: its parameters, and each field type with
    /// those parameters in scope.
    fn check_def(
        &mut self,
        def: &ContractTypeDef,
    ) -> Result<(), SpecToolError> {
        let params = type_params(def);
        let mut seen = BTreeSet::new();
        for param in params {
            if param.is_empty() {
                return Err(invalid(format!(
                    "{}: a type parameter name is empty",
                    def_display(def)
                )));
            }
            if !seen.insert(param) {
                return Err(invalid(format!(
                    "{}: type parameter `{}` is declared twice",
                    def_display(def),
                    spec_str_lossy(param)
                )));
            }
        }
        for ty in def_field_types(def) {
            self.check(ty, Position::Value, params)?;
        }
        Ok(())
    }

    /// `ty` at `position`, where `params` are the type parameters in scope.
    fn check(
        &mut self,
        ty: &ContractType,
        position: Position,
        params: &[ContractSpecString],
    ) -> Result<(), SpecToolError> {
        self.step()?;
        match ty {
            ContractType::Opaque => {
                if !matches!(
                    position,
                    Position::EncodedInner
                        | Position::TokenPayload
                        | Position::TypeArgument
                ) {
                    return Err(invalid(
                        "`Opaque` appears only inside `Encoded` or as a \
                         token's payload type"
                            .to_string(),
                    ));
                }
            }
            ContractType::AnyOf { any_of } => {
                if !matches!(
                    position,
                    Position::TokenPayload | Position::TypeArgument
                ) {
                    return Err(invalid(
                        "`AnyOf` appears only as a token's payload type"
                            .to_string(),
                    ));
                }
                if any_of.len() < 2 {
                    return Err(invalid(
                        "`AnyOf` has two or more members".to_string(),
                    ));
                }
                let distinct: BTreeSet<_> = any_of.iter().collect();
                if distinct.len() != any_of.len() {
                    return Err(invalid(
                        "`AnyOf` lists a member twice".to_string(),
                    ));
                }
                // Each member is a value type: `Value` rejects a nested
                // `AnyOf` or an `Opaque` member.
                for member in any_of.iter() {
                    self.check(member, Position::Value, params)?;
                }
            }
            ContractType::Encoded { encoded_inner } => {
                if crate::type_reaches_auth_token(
                    encoded_inner,
                    &self.defs,
                    &mut self.token_free,
                ) {
                    return Err(invalid(
                        "`Encoded` cannot hold an auth token: a token's \
                         handle is not part of its encoding"
                            .to_string(),
                    ));
                }
                self.check(encoded_inner, Position::EncodedInner, params)?;
            }
            ContractType::SignedToken {
                signed_token_payload,
            } => {
                self.check(
                    signed_token_payload,
                    Position::TokenPayload,
                    params,
                )?;
            }
            ContractType::Option { option_inner } => {
                self.check(option_inner, Position::Value, params)?;
            }
            ContractType::Vector { vector } => {
                self.check(&vector.element, Position::Value, params)?;
            }
            ContractType::Array { array } => {
                self.check(&array.element, Position::Value, params)?;
            }
            ContractType::Tuple { tuple } => {
                for item in tuple.iter() {
                    self.check(item, Position::Value, params)?;
                }
            }
            ContractType::TypeParam { type_param } => {
                if !params.contains(type_param) {
                    return Err(invalid(format!(
                        "type parameter `{}` is used outside a definition \
                         that declares it",
                        spec_str_lossy(type_param)
                    )));
                }
            }
            ContractType::Named { named } => {
                self.check_named(named, params)?
            }
            _ => {}
        }
        Ok(())
    }

    fn check_named(
        &mut self,
        named: &ContractNamedType,
        params: &[ContractSpecString],
    ) -> Result<(), SpecToolError> {
        let Some(def) = self.defs.get(&named.name).copied() else {
            return Err(SpecToolError::MissingTypeDef(named.name.to_string()));
        };
        let def_params = type_params(def);
        if named.args.len() != def_params.len() {
            return Err(invalid(format!(
                "{} takes {} type arguments, not {}",
                named.name,
                def_params.len(),
                named.args.len()
            )));
        }
        for arg in named.args.iter() {
            self.check(arg, Position::TypeArgument, params)?;
        }
        // An instance whose arguments name no parameter in scope is
        // complete: check its body with the arguments in place. One that
        // does is checked when the enclosing definition is instantiated.
        if named.args.is_empty()
            || named.args.iter().any(uses_type_param)
            || !self.checked.insert(named.clone())
        {
            return Ok(());
        }
        self.nesting += 1;
        let result = def_field_types(def).try_for_each(|ty| {
            let ty = self.substitute(ty, def_params, &named.args)?;
            self.check(&ty, Position::Value, &[])
        });
        self.nesting -= 1;
        // Only the outermost instance names itself in an error. Its arguments
        // are written in the spec; an inner one's can be far larger.
        match result {
            Err(SpecToolError::InvalidType(detail)) if self.nesting == 0 => {
                Err(invalid(format!(
                    "in {}: {detail}",
                    instance_display(named)
                )))
            }
            other => other,
        }
    }

    /// Rejects a generic definition that reaches itself.
    fn reject_self_reference(
        &mut self,
        def: &'a ContractTypeDef,
    ) -> Result<(), SpecToolError> {
        let Some(name) = def_name(def) else {
            return Ok(());
        };
        if type_params(def).is_empty() {
            return Ok(());
        }
        let mut visited = BTreeSet::new();
        let mut pending: Vec<&ContractType> = def_field_types(def).collect();
        while let Some(ty) = pending.pop() {
            self.step()?;
            for referenced in named_types_in(ty) {
                if &referenced.name == name {
                    return Err(invalid(format!(
                        "generic type {name} refers to itself; a generic \
                         type cannot be recursive"
                    )));
                }
                if visited.insert(&referenced.name)
                    && let Some(def) = self.defs.get(&referenced.name)
                {
                    pending.extend(def_field_types(def));
                }
            }
        }
        Ok(())
    }

    /// `ty` with each `TypeParam` replaced by its argument. Each type the
    /// copy builds, including each part of a copied argument, takes a step,
    /// so a large argument used in many places cannot grow the copy past the
    /// budget.
    fn substitute(
        &mut self,
        ty: &ContractType,
        params: &[ContractSpecString],
        args: &[ContractType],
    ) -> Result<ContractType, SpecToolError> {
        self.step()?;
        let mut sub = |ty: &ContractType| -> Result<Box<ContractType>, _> {
            Ok(Box::new(self.substitute(ty, params, args)?))
        };
        Ok(match ty {
            ContractType::TypeParam { type_param } => {
                match params.iter().position(|param| param == type_param) {
                    // An empty scope copies the argument a step at a time.
                    Some(index) => self.substitute(&args[index], &[], &[])?,
                    None => ty.clone(),
                }
            }
            ContractType::Named { named } => ContractType::Named {
                named: ContractNamedType {
                    name: named.name.clone(),
                    args: self.substitute_list(&named.args, params, args)?,
                },
            },
            ContractType::Option { option_inner } => ContractType::Option {
                option_inner: sub(option_inner)?,
            },
            ContractType::Vector { vector } => {
                let mut vector = vector.clone();
                vector.element = sub(&vector.element)?;
                ContractType::Vector { vector }
            }
            ContractType::Array { array } => {
                let mut array = array.clone();
                array.element = sub(&array.element)?;
                ContractType::Array { array }
            }
            ContractType::SignedToken {
                signed_token_payload,
            } => ContractType::SignedToken {
                signed_token_payload: sub(signed_token_payload)?,
            },
            ContractType::Encoded { encoded_inner } => ContractType::Encoded {
                encoded_inner: sub(encoded_inner)?,
            },
            ContractType::Tuple { tuple } => ContractType::Tuple {
                tuple: self.substitute_list(tuple, params, args)?,
            },
            ContractType::AnyOf { any_of } => ContractType::AnyOf {
                any_of: self.substitute_list(any_of, params, args)?,
            },
            other => other.clone(),
        })
    }

    fn substitute_list(
        &mut self,
        types: &[ContractType],
        params: &[ContractSpecString],
        args: &[ContractType],
    ) -> Result<xdrs::VecM<ContractType>, SpecToolError> {
        let types = types
            .iter()
            .map(|ty| self.substitute(ty, params, args))
            .collect::<Result<Vec<_>, _>>()?;
        // The list is no longer than the one it copies.
        Ok(types.try_into().unwrap())
    }

    /// Takes one step, or fails once the check has taken too many.
    fn step(&mut self) -> Result<(), SpecToolError> {
        self.steps = self.steps.checked_sub(1).ok_or_else(|| {
            invalid(format!(
                "checking the spec's types takes more than \
                 {MAX_CHECK_STEPS} steps"
            ))
        })?;
        Ok(())
    }
}

fn def_name(def: &ContractTypeDef) -> Option<&ContractSpecId> {
    match def {
        ContractTypeDef::TypeDefStruct { struct_def } => {
            Some(&struct_def.name)
        }
        ContractTypeDef::TypeDefEnum { enum_def } => Some(&enum_def.name),
        ContractTypeDef::TypeDefUnion { union_def } => Some(&union_def.name),
        _ => None,
    }
}

fn def_display(def: &ContractTypeDef) -> String {
    def_name(def).map_or_else(|| "a type".to_string(), ToString::to_string)
}

fn type_params(def: &ContractTypeDef) -> &[ContractSpecString] {
    match def {
        ContractTypeDef::TypeDefStruct { struct_def } => {
            &struct_def.type_params
        }
        ContractTypeDef::TypeDefUnion { union_def } => &union_def.type_params,
        _ => &[],
    }
}

/// The type of every field of a struct, and of every union case's payload.
fn def_field_types(
    def: &ContractTypeDef,
) -> impl Iterator<Item = &ContractType> {
    let (fields, cases) = match def {
        ContractTypeDef::TypeDefStruct { struct_def } => {
            (&struct_def.fields[..], &[][..])
        }
        ContractTypeDef::TypeDefUnion { union_def } => {
            (&[][..], &union_def.cases[..])
        }
        _ => (&[][..], &[][..]),
    };
    let case_types = cases.iter().flat_map(
        |case| -> Box<dyn Iterator<Item = &ContractType>> {
            match &case.case_type {
                ContractUnionCaseType::UnionCaseTuple { tuple } => {
                    Box::new(tuple.iter())
                }
                ContractUnionCaseType::UnionCaseStruct { struct_fields } => {
                    Box::new(struct_fields.iter().map(|field| &field.ty))
                }
                _ => Box::new(std::iter::empty()),
            }
        },
    );
    fields.iter().map(|field| &field.ty).chain(case_types)
}

/// Every `Named` type that `ty` contains, at any depth, including in type
/// arguments.
fn named_types_in(ty: &ContractType) -> Vec<&ContractNamedType> {
    let mut found = Vec::new();
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        match ty {
            ContractType::Named { named } => {
                found.push(named);
                pending.extend(named.args.iter());
            }
            other => pending.extend(inner_types(other)),
        }
    }
    found
}

/// The types directly inside `ty`, other than a `Named` type's arguments.
fn inner_types(ty: &ContractType) -> Vec<&ContractType> {
    match ty {
        ContractType::Option { option_inner } => vec![option_inner],
        ContractType::Vector { vector } => vec![&vector.element],
        ContractType::Array { array } => vec![&array.element],
        ContractType::Tuple { tuple } => tuple.iter().collect(),
        ContractType::SignedToken {
            signed_token_payload,
        } => vec![signed_token_payload],
        ContractType::Encoded { encoded_inner } => vec![encoded_inner],
        ContractType::AnyOf { any_of } => any_of.iter().collect(),
        _ => vec![],
    }
}

fn uses_type_param(ty: &ContractType) -> bool {
    match ty {
        ContractType::TypeParam { .. } => true,
        ContractType::Named { named } => {
            named.args.iter().any(uses_type_param)
        }
        other => inner_types(other).into_iter().any(uses_type_param),
    }
}

/// An instance as `module::Name<Args> (crate@major)`: how an id displays,
/// with the arguments after the name.
fn instance_display(named: &ContractNamedType) -> String {
    let id = &named.name;
    format!(
        "{}::{}{} ({}@{})",
        spec_str_lossy(&id.module_path),
        spec_str_lossy(&id.declared),
        args_display(&named.args),
        spec_str_lossy(&id.crate_name),
        spec_str_lossy(&id.major)
    )
}

fn args_display(args: &[ContractType]) -> String {
    let args: Vec<_> = args.iter().map(type_display).collect();
    format!("<{}>", args.join(", "))
}

fn type_display(ty: &ContractType) -> String {
    let list = |types: &[ContractType]| {
        types
            .iter()
            .map(type_display)
            .collect::<Vec<_>>()
            .join(", ")
    };
    match ty {
        ContractType::Named { named } if named.args.is_empty() => {
            spec_str_lossy(&named.name.declared).into_owned()
        }
        ContractType::Named { named } => format!(
            "{}{}",
            spec_str_lossy(&named.name.declared),
            args_display(&named.args)
        ),
        ContractType::TypeParam { type_param } => {
            spec_str_lossy(type_param).into_owned()
        }
        ContractType::Opaque => "Opaque".to_string(),
        ContractType::AnyOf { any_of } => format!("AnyOf({})", list(any_of)),
        ContractType::Encoded { encoded_inner } => {
            format!("Encoded({})", type_display(encoded_inner))
        }
        ContractType::SignedToken {
            signed_token_payload,
        } => format!("Signed({})", type_display(signed_token_payload)),
        ContractType::Option { option_inner } => {
            format!("Option({})", type_display(option_inner))
        }
        ContractType::Vector { vector } => {
            format!("Vec({})", type_display(&vector.element))
        }
        ContractType::Array { array } => {
            format!("[{}; {}]", type_display(&array.element), array.len)
        }
        ContractType::Tuple { tuple } => format!("({})", list(tuple)),
        // A primitive: its JSON kind, such as `u64`.
        other => crate::type_to_json(other)["kind"]
            .as_str()
            .unwrap_or("?")
            .to_string(),
    }
}
