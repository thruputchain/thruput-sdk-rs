//! Borrowed/const equivalents of the model types.
//!
//! View types use `&'a str` and `&'a [T]` instead of `String` and `Vec<T>`,
//! enabling compile-time spec generation via `const` evaluation.

#[cfg(feature = "owned-model")]
use crate::{
    ContractEnumDef, ContractEnumVariant, ContractEventDef,
    ContractExceptionType, ContractField, ContractNamedType, ContractSpec,
    ContractSpecId, ContractSpecInterface, ContractSpecMethod,
    ContractSpecString, ContractStructDef, ContractType, ContractTypeDef,
    ContractUnionCase, ContractUnionCaseType, ContractUnionDef, SpecFragment,
    SpecInterfaceAnchor, SpecInterfaceFragment, SpecMethodFragment,
};
#[cfg(feature = "owned-model")]
use alloc::{boxed::Box, vec::Vec};

use xdrs::*;

#[cfg(feature = "owned-model")]
fn to_spec_string(s: &str) -> ContractSpecString {
    ContractSpecString::try_from(s).expect("spec string conversion")
}

/// Const-friendly view of a [`ContractSpecId`]: what a user-defined type or
/// event is called in a spec.
///
/// The segments are carried apart because every segment is something the
/// declaring macro already holds whole, so nothing here is parsed out of
/// anything. Nor could a joined `CRATE@MAJOR::module::path::Name` form be
/// relied on to split back: the SDK's macros refuse `::` in `name = "..."`,
/// but nothing stops a hand-written `ContractTypeName` impl from putting one
/// in `declared`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    ConstWriteXDR,
    WriteXDR,
)]
pub struct ContractSpecIdView<'a> {
    /// Declaring crate, as Cargo names the package: hyphenated.
    pub crate_name: &'a str,
    /// Leftmost non-zero component of the declaring crate's semver, or of the
    /// item's own pinned `version = "..."`.
    pub major: &'a str,
    /// `module_path!()` at the declaration, verbatim, leading crate segment
    /// and all -- so its spelling of the crate is the underscored Rust ident,
    /// not `crate_name`'s.
    pub module_path: &'a str,
    /// The declared name, verbatim. The SDK's macros never put `::` in it,
    /// but a hand-written `ContractTypeName` impl may.
    pub declared: &'a str,
}

#[cfg(feature = "owned-model")]
impl From<ContractSpecIdView<'_>> for ContractSpecId {
    fn from(value: ContractSpecIdView<'_>) -> Self {
        Self {
            crate_name: to_spec_string(value.crate_name),
            major: to_spec_string(value.major),
            module_path: to_spec_string(value.module_path),
            declared: to_spec_string(value.declared),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct ContractSpecView<'a> {
    pub interfaces: &'a [ContractSpecInterfaceView<'a>],
    pub type_defs: &'a [ContractTypeDefView<'a>],
    pub events: &'a [ContractEventDefView<'a>],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct ContractSpecInterfaceView<'a> {
    pub name: &'a str,
    pub version: &'a str,
    pub throws: &'a [ContractExceptionTypeView<'a>],
    pub methods: &'a [ContractSpecMethodView<'a>],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct ContractSpecMethodView<'a> {
    pub name: &'a str,
    pub args: &'a [ContractFieldView<'a>],
    pub return_type: ContractTypeView<'a>,
    pub effect: Option<ContractMethodEffectView>,
}

/// Const-friendly author declaration; not a compiler or runtime guarantee.
/// Covers the complete invocation, including nested calls and event emission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
#[repr(i32)]
pub enum ContractMethodEffectView {
    /// Arguments and constants only, without state/context reads or effects.
    Pure = 1,
    /// May read state and execution context, without application effects.
    ReadOnly = 2,
    /// May produce application effects.
    StateChanging = 3,
}

#[cfg(feature = "owned-model")]
impl From<ContractMethodEffectView> for crate::ContractMethodEffect {
    fn from(value: ContractMethodEffectView) -> Self {
        Self(value as i32)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct ContractFieldView<'a> {
    pub name: &'a str,
    pub ty: ContractTypeView<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
#[repr(i32)]
pub enum ContractTypeView<'a> {
    Void = 0,
    Bool = 1,
    U32 = 2,
    I32 = 3,
    U64 = 4,
    I64 = 5,
    U128 = 6,
    I128 = 7,
    String = 8,
    Bytes = 9,
    Address = 10,
    Option(&'a ContractTypeView<'a>) = 11,
    Vector(ContractVectorTypeView<'a>) = 12,
    Tuple(&'a [ContractTypeView<'a>]) = 13,
    Named(ContractNamedTypeView<'a>) = 14,
    U8 = 15,
    Array(ContractArrayTypeView<'a>) = 16,
    /// A signed auth token whose payload has the referenced type: one type,
    /// [`AnyOf`](Self::AnyOf), or [`Opaque`](Self::Opaque). Consumes no
    /// calldata bytes; the token handle arrives out of band.
    SignedToken(&'a ContractTypeView<'a>) = 17,
    U256 = 18,
    I256 = 19,
    /// A value of the referenced type, carried on the wire as its encoding
    /// inside `Bytes`.
    Encoded(&'a ContractTypeView<'a>) = 20,
    /// A type the spec does not know: only inside [`Encoded`](Self::Encoded)
    /// or as a token's payload type.
    Opaque = 21,
    /// One of two or more types, only as a token's payload type.
    AnyOf(&'a [ContractTypeView<'a>]) = 22,
    /// A type parameter of the enclosing generic type definition.
    TypeParam(&'a str) = 23,
}

impl<'a> ContractTypeView<'a> {
    /// A reference to the user-defined type `name`, which is not generic.
    pub const fn named(name: ContractSpecIdView<'a>) -> Self {
        Self::Named(ContractNamedTypeView { name, args: &[] })
    }

    /// What a token or `Encoded` records as the type it holds: `self`, or
    /// `Opaque` if `self` contains `Opaque` anywhere. A type that is partly
    /// not known is not known: `Signed<Option<Opaque>>` records
    /// `SignedToken(Opaque)`.
    pub const fn as_bytes_payload(&'a self) -> &'a Self {
        if self.contains_opaque() {
            &Self::Opaque
        } else {
            self
        }
    }

    const fn contains_opaque(&self) -> bool {
        match self {
            Self::Opaque => true,
            Self::Option(inner)
            | Self::SignedToken(inner)
            | Self::Encoded(inner) => inner.contains_opaque(),
            Self::Vector(vector) => vector.element.contains_opaque(),
            Self::Array(array) => array.element.contains_opaque(),
            Self::Tuple(types) | Self::AnyOf(types) => {
                any_contains_opaque(types)
            }
            Self::Named(named) => any_contains_opaque(named.args),
            _ => false,
        }
    }
}

const fn any_contains_opaque(types: &[ContractTypeView<'_>]) -> bool {
    let mut i = 0;
    while i < types.len() {
        if types[i].contains_opaque() {
            return true;
        }
        i += 1;
    }
    false
}

/// A reference to a user-defined type, with one argument per type parameter
/// of its definition. `args` is empty for a type that is not generic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct ContractNamedTypeView<'a> {
    pub name: ContractSpecIdView<'a>,
    pub args: &'a [ContractTypeView<'a>],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct ContractExceptionTypeView<'a> {
    pub selector: u64,
    pub ty: ContractTypeView<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct ContractArrayTypeView<'a> {
    pub element: &'a ContractTypeView<'a>,
    pub len: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct ContractVectorTypeView<'a> {
    pub element: &'a ContractTypeView<'a>,
    pub max_len: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
#[repr(i32)]
pub enum ContractTypeDefView<'a> {
    Struct(ContractStructDefView<'a>) = 0,
    Enum(ContractEnumDefView<'a>) = 1,
    Union(ContractUnionDefView<'a>) = 2,
}

impl<'a> ContractTypeDefView<'a> {
    pub const fn symbol(self) -> ContractSpecIdView<'a> {
        match self {
            Self::Struct(def) => def.name,
            Self::Enum(def) => def.name,
            Self::Union(def) => def.name,
        }
    }

    /// The reference to this definition, for a definition that is not
    /// generic.
    pub const fn type_ref(self) -> ContractTypeView<'a> {
        ContractTypeView::named(self.symbol())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct ContractStructDefView<'a> {
    pub name: ContractSpecIdView<'a>,
    /// Type parameter names, which fields reach through
    /// [`ContractTypeView::TypeParam`]. Empty for a type that is not generic.
    pub type_params: &'a [&'a str],
    pub fields: &'a [ContractFieldView<'a>],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct ContractEnumDefView<'a> {
    pub name: ContractSpecIdView<'a>,
    pub variants: &'a [ContractEnumVariantView<'a>],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct ContractEnumVariantView<'a> {
    pub name: &'a str,
    pub value: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct ContractUnionDefView<'a> {
    pub name: ContractSpecIdView<'a>,
    /// As for [`ContractStructDefView::type_params`].
    pub type_params: &'a [&'a str],
    pub cases: &'a [ContractUnionCaseView<'a>],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct ContractUnionCaseView<'a> {
    pub name: &'a str,
    pub discriminant: i32,
    pub case_type: ContractUnionCaseTypeView<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
#[repr(i32)]
pub enum ContractUnionCaseTypeView<'a> {
    Void = 0,
    Tuple(&'a [ContractTypeView<'a>]) = 1,
    Struct(&'a [ContractFieldView<'a>]) = 2,
}

/// Describes an event emitted via the `LogEvent` syscall. Mirrors the owned
/// `ContractEventDef`: `signature` is topic 0, `topics` are the indexed
/// fields (topics 1..), and `fields` form the XDR-encoded payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct ContractEventDefView<'a> {
    pub name: ContractSpecIdView<'a>,
    pub signature: [u8; 32],
    pub topics: &'a [ContractFieldView<'a>],
    pub fields: &'a [ContractFieldView<'a>],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
#[repr(i32)]
pub enum SpecFragmentView<'a> {
    Interface(SpecInterfaceFragmentView<'a>) = 0,
    Method(SpecMethodFragmentView<'a>) = 1,
    TypeDef(ContractTypeDefView<'a>) = 2,
    ExportedTypeDef(ContractTypeDefView<'a>) = 3,
    Event(ContractEventDefView<'a>) = 4,
    ExportedEvent(ContractEventDefView<'a>) = 5,
    InterfaceAnchor(SpecInterfaceAnchorView<'a>) = 6,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct SpecInterfaceFragmentView<'a> {
    pub interface_name: &'a str,
    pub interface_version: &'a str,
    pub declared_by: ContractSpecIdView<'a>,
    pub throws: &'a [ContractExceptionTypeView<'a>],
    /// Names of the events this interface declares via `emits(...)`.
    /// References into the artifact's event-def pool; the post-processor
    /// retains only event defs referenced by a surviving interface (or
    /// force-exported via `#[event_spec(export)]`).
    pub emits: &'a [ContractSpecIdView<'a>],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct SpecMethodFragmentView<'a> {
    pub interface_name: &'a str,
    pub interface_version: &'a str,
    pub declared_by: ContractSpecIdView<'a>,
    pub method: ContractSpecMethodView<'a>,
}

/// The "include this interface" marker an impl emits so the post-processor
/// retains a trait's (otherwise candidate) interface spec. Mirrors
/// `thruput_spec::SpecInterfaceAnchor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ConstWriteXDR, WriteXDR)]
pub struct SpecInterfaceAnchorView<'a> {
    pub interface_name: &'a str,
    pub interface_version: &'a str,
    pub declared_by: ContractSpecIdView<'a>,
}

#[cfg(feature = "owned-model")]
impl From<ContractSpecView<'_>> for ContractSpec {
    fn from(value: ContractSpecView<'_>) -> Self {
        Self {
            interfaces: value
                .interfaces
                .iter()
                .copied()
                .map(Into::into)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
            type_defs: value
                .type_defs
                .iter()
                .copied()
                .map(Into::into)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
            events: value
                .events
                .iter()
                .copied()
                .map(Into::into)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<ContractEventDefView<'_>> for ContractEventDef {
    fn from(value: ContractEventDefView<'_>) -> Self {
        Self {
            name: value.name.into(),
            signature: value.signature.into(),
            topics: value
                .topics
                .iter()
                .copied()
                .map(Into::into)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
            fields: value
                .fields
                .iter()
                .copied()
                .map(Into::into)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<ContractExceptionTypeView<'_>> for ContractExceptionType {
    fn from(value: ContractExceptionTypeView<'_>) -> Self {
        Self {
            selector: value.selector,
            ty: value.ty.into(),
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<ContractSpecInterfaceView<'_>> for ContractSpecInterface {
    fn from(value: ContractSpecInterfaceView<'_>) -> Self {
        Self {
            name: to_spec_string(value.name),
            vers: to_spec_string(value.version),
            throws: value
                .throws
                .iter()
                .copied()
                .map(Into::into)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
            methods: value
                .methods
                .iter()
                .copied()
                .map(Into::into)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<ContractSpecMethodView<'_>> for ContractSpecMethod {
    fn from(value: ContractSpecMethodView<'_>) -> Self {
        Self {
            name: to_spec_string(value.name),
            args: value
                .args
                .iter()
                .copied()
                .map(Into::into)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
            return_type: value.return_type.into(),
            effect: value.effect.map(Into::into),
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<ContractFieldView<'_>> for ContractField {
    fn from(value: ContractFieldView<'_>) -> Self {
        Self {
            name: to_spec_string(value.name),
            ty: value.ty.into(),
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<ContractTypeView<'_>> for ContractType {
    fn from(value: ContractTypeView<'_>) -> Self {
        match value {
            ContractTypeView::Void => ContractType::Void,
            ContractTypeView::Bool => ContractType::Bool,
            ContractTypeView::U32 => ContractType::U32,
            ContractTypeView::I32 => ContractType::I32,
            ContractTypeView::U64 => ContractType::U64,
            ContractTypeView::I64 => ContractType::I64,
            ContractTypeView::U128 => ContractType::U128,
            ContractTypeView::I128 => ContractType::I128,
            ContractTypeView::String => ContractType::String,
            ContractTypeView::Bytes => ContractType::Bytes,
            ContractTypeView::Address => ContractType::Address,
            ContractTypeView::Option(inner) => ContractType::Option {
                option_inner: Box::new((*inner).into()),
            },
            ContractTypeView::Vector(inner) => ContractType::Vector {
                vector: inner.into(),
            },
            ContractTypeView::Tuple(items) => ContractType::Tuple {
                tuple: to_types(items),
            },
            ContractTypeView::Named(named) => ContractType::Named {
                named: named.into(),
            },
            ContractTypeView::U8 => ContractType::U8,
            ContractTypeView::Array(array) => ContractType::Array {
                array: array.into(),
            },
            ContractTypeView::SignedToken(payload) => {
                ContractType::SignedToken {
                    signed_token_payload: Box::new((*payload).into()),
                }
            }
            ContractTypeView::U256 => ContractType::U256,
            ContractTypeView::I256 => ContractType::I256,
            ContractTypeView::Encoded(inner) => ContractType::Encoded {
                encoded_inner: Box::new((*inner).into()),
            },
            ContractTypeView::Opaque => ContractType::Opaque,
            ContractTypeView::AnyOf(members) => ContractType::AnyOf {
                any_of: to_types(members),
            },
            ContractTypeView::TypeParam(name) => ContractType::TypeParam {
                type_param: to_spec_string(name),
            },
        }
    }
}

#[cfg(feature = "owned-model")]
fn to_types(types: &[ContractTypeView<'_>]) -> VecM<ContractType> {
    types
        .iter()
        .copied()
        .map(Into::into)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

#[cfg(feature = "owned-model")]
fn to_spec_strings(strings: &[&str]) -> VecM<ContractSpecString> {
    strings
        .iter()
        .copied()
        .map(to_spec_string)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

#[cfg(feature = "owned-model")]
impl From<ContractNamedTypeView<'_>> for ContractNamedType {
    fn from(value: ContractNamedTypeView<'_>) -> Self {
        Self {
            name: value.name.into(),
            args: to_types(value.args),
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<ContractArrayTypeView<'_>> for crate::ContractArrayType {
    fn from(value: ContractArrayTypeView<'_>) -> Self {
        Self {
            element: Box::new((*value.element).into()),
            len: value.len,
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<ContractVectorTypeView<'_>> for crate::ContractVectorType {
    fn from(value: ContractVectorTypeView<'_>) -> Self {
        Self {
            element: Box::new((*value.element).into()),
            max_len: value.max_len,
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<ContractTypeDefView<'_>> for ContractTypeDef {
    fn from(value: ContractTypeDefView<'_>) -> Self {
        match value {
            ContractTypeDefView::Struct(def) => {
                ContractTypeDef::TypeDefStruct {
                    struct_def: def.into(),
                }
            }
            ContractTypeDefView::Enum(def) => ContractTypeDef::TypeDefEnum {
                enum_def: def.into(),
            },
            ContractTypeDefView::Union(def) => ContractTypeDef::TypeDefUnion {
                union_def: def.into(),
            },
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<ContractStructDefView<'_>> for ContractStructDef {
    fn from(value: ContractStructDefView<'_>) -> Self {
        Self {
            name: value.name.into(),
            type_params: to_spec_strings(value.type_params),
            fields: value
                .fields
                .iter()
                .copied()
                .map(Into::into)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<ContractEnumDefView<'_>> for ContractEnumDef {
    fn from(value: ContractEnumDefView<'_>) -> Self {
        Self {
            name: value.name.into(),
            variants: value
                .variants
                .iter()
                .copied()
                .map(Into::into)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<ContractEnumVariantView<'_>> for ContractEnumVariant {
    fn from(value: ContractEnumVariantView<'_>) -> Self {
        Self {
            name: to_spec_string(value.name),
            value: value.value,
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<ContractUnionDefView<'_>> for ContractUnionDef {
    fn from(value: ContractUnionDefView<'_>) -> Self {
        Self {
            name: value.name.into(),
            type_params: to_spec_strings(value.type_params),
            cases: value
                .cases
                .iter()
                .copied()
                .map(Into::into)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<ContractUnionCaseView<'_>> for ContractUnionCase {
    fn from(value: ContractUnionCaseView<'_>) -> Self {
        Self {
            name: to_spec_string(value.name),
            discriminant: value.discriminant,
            case_type: value.case_type.into(),
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<ContractUnionCaseTypeView<'_>> for ContractUnionCaseType {
    fn from(value: ContractUnionCaseTypeView<'_>) -> Self {
        match value {
            ContractUnionCaseTypeView::Void => {
                ContractUnionCaseType::UnionCaseVoid
            }
            ContractUnionCaseTypeView::Tuple(types) => {
                ContractUnionCaseType::UnionCaseTuple {
                    tuple: types
                        .iter()
                        .copied()
                        .map(Into::into)
                        .collect::<Vec<_>>()
                        .try_into()
                        .unwrap(),
                }
            }
            ContractUnionCaseTypeView::Struct(fields) => {
                ContractUnionCaseType::UnionCaseStruct {
                    struct_fields: fields
                        .iter()
                        .copied()
                        .map(Into::into)
                        .collect::<Vec<_>>()
                        .try_into()
                        .unwrap(),
                }
            }
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<SpecFragmentView<'_>> for SpecFragment {
    fn from(value: SpecFragmentView<'_>) -> Self {
        match value {
            SpecFragmentView::Interface(fragment) => {
                SpecFragment::SpecInterface {
                    interface_fragment: fragment.into(),
                }
            }
            SpecFragmentView::Method(fragment) => SpecFragment::SpecMethod {
                method_fragment: fragment.into(),
            },
            SpecFragmentView::TypeDef(def) => SpecFragment::SpecTypeDef {
                type_def: def.into(),
            },
            SpecFragmentView::ExportedTypeDef(def) => {
                SpecFragment::ExportedSpecTypeDef {
                    type_def: def.into(),
                }
            }
            SpecFragmentView::Event(def) => SpecFragment::SpecEvent {
                event_def: def.into(),
            },
            SpecFragmentView::ExportedEvent(def) => {
                SpecFragment::ExportedSpecEvent {
                    event_def: def.into(),
                }
            }
            SpecFragmentView::InterfaceAnchor(anchor) => {
                SpecFragment::InterfaceAnchor {
                    interface_anchor: anchor.into(),
                }
            }
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<SpecInterfaceAnchorView<'_>> for SpecInterfaceAnchor {
    fn from(value: SpecInterfaceAnchorView<'_>) -> Self {
        Self {
            interface_name: to_spec_string(value.interface_name),
            interface_version: to_spec_string(value.interface_version),
            declared_by: value.declared_by.into(),
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<SpecInterfaceFragmentView<'_>> for SpecInterfaceFragment {
    fn from(value: SpecInterfaceFragmentView<'_>) -> Self {
        Self {
            interface_name: to_spec_string(value.interface_name),
            interface_version: to_spec_string(value.interface_version),
            declared_by: value.declared_by.into(),
            throws: value
                .throws
                .iter()
                .copied()
                .map(Into::into)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
            emits: value
                .emits
                .iter()
                .copied()
                .map(Into::into)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap(),
        }
    }
}

#[cfg(feature = "owned-model")]
impl From<SpecMethodFragmentView<'_>> for SpecMethodFragment {
    fn from(value: SpecMethodFragmentView<'_>) -> Self {
        Self {
            interface_name: to_spec_string(value.interface_name),
            interface_version: to_spec_string(value.interface_version),
            declared_by: value.declared_by.into(),
            method: value.method.into(),
        }
    }
}
