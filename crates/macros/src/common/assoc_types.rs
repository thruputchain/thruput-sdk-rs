//! Associated types of a `#[contract]` trait: types that each implementation
//! chooses, such as `SignedOp`'s `Request` and `Grant`.
//!
//! A trait's method specs are associated consts with default values, and an
//! impl's spec reads them as `<Impl as Trait>::__THRUPUT_IFACE_METHODS`. Rust
//! evaluates a default once for each impl, so where the trait's signatures
//! name `Self::Request`, each contract's spec records the type it chose, in
//! any position.
//!
//! The trait's own spec (`export_interface_spec!`) and its client know no
//! implementation, so they use `Opaque` for every associated type. `Opaque`
//! has no value encoding, so the client compiles only where each associated
//! type sits inside `Encoded<..>` or `Signed<..>`, which are bytes on the
//! wire: a caller that knows no implementation can always call the
//! interface.

use syn::fold::Fold;
use syn::parse::Result;
use syn::{parse_quote, parse_quote_spanned};

/// The trait's associated types, in declaration order. Each is one type for
/// every build and every caller: no default, no generics, no `#[cfg]`.
pub fn trait_assoc_types(item: &syn::ItemTrait) -> Result<Vec<syn::Ident>> {
    let mut idents = Vec::new();
    for trait_item in &item.items {
        let syn::TraitItem::Type(assoc) = trait_item else {
            continue;
        };
        if let Some(cfg) = assoc.attrs.iter().find(|attr| {
            attr.path().is_ident("cfg") || attr.path().is_ident("cfg_attr")
        }) {
            return Err(syn::Error::new_spanned(
                cfg,
                "a #[contract] trait's associated type cannot be \
                 conditional: the interface's spec is the same in every build",
            ));
        }
        if let Some((_, default)) = &assoc.default {
            return Err(syn::Error::new_spanned(
                default,
                "a #[contract] trait's associated type cannot have a \
                 default: each implementation chooses it",
            ));
        }
        if !assoc.generics.params.is_empty()
            || assoc.generics.where_clause.is_some()
        {
            return Err(syn::Error::new_spanned(
                &assoc.generics,
                "a #[contract] trait's associated type cannot be generic",
            ));
        }
        idents.push(assoc.ident.clone());
    }
    Ok(idents)
}

/// Bounds each associated type by `ContractTypeRefSpec`, which the trait's
/// method specs need to name it.
pub fn add_spec_bounds(item: &mut syn::ItemTrait) {
    for trait_item in &mut item.items {
        if let syn::TraitItem::Type(assoc) = trait_item {
            assoc.bounds.push(parse_quote! {
                ::thruput_sdk::__contract_spec::ContractTypeRefSpec
            });
        }
    }
}

/// `item` with every associated type in its method signatures replaced by
/// `Opaque`: the trait as a caller that knows no implementation sees it.
///
/// Inside `Signed<..>` or `Encoded<..>`, where the wire carries bytes, a type
/// that names an associated type anywhere is not known as a whole, so the
/// whole inner type becomes `Opaque`: `Signed<Option<Self::Grant>>` is
/// `Signed<Opaque>`.
pub fn with_opaque(
    item: &syn::ItemTrait,
    assoc_types: &[syn::Ident],
) -> syn::ItemTrait {
    struct Erase<'a> {
        trait_ident: &'a syn::Ident,
        assoc_types: &'a [syn::Ident],
    }

    impl Erase<'_> {
        fn is_assoc_type(&self, ty: &syn::Type) -> bool {
            is_assoc_type(ty, self.trait_ident, self.assoc_types)
        }

        /// Whether `ty` names an associated type anywhere inside it.
        fn names_assoc_type(&self, ty: &syn::Type) -> bool {
            struct Find<'a, 'b>(&'a Erase<'b>, bool);
            impl<'ast> syn::visit::Visit<'ast> for Find<'_, '_> {
                fn visit_type(&mut self, ty: &'ast syn::Type) {
                    self.1 |= self.0.is_assoc_type(ty);
                    syn::visit::visit_type(self, ty);
                }
            }
            let mut find = Find(self, false);
            syn::visit::Visit::visit_type(&mut find, ty);
            find.1
        }
    }

    impl Fold for Erase<'_> {
        fn fold_type(&mut self, mut ty: syn::Type) -> syn::Type {
            if self.is_assoc_type(&ty) {
                return opaque(&ty);
            }
            if let Some(inner) = bytes_payload(&mut ty)
                && self.names_assoc_type(inner)
            {
                *inner = opaque(inner);
                return ty;
            }
            syn::fold::fold_type(self, ty)
        }
    }

    if assoc_types.is_empty() {
        return item.clone();
    }
    let mut erase = Erase {
        trait_ident: &item.ident,
        assoc_types,
    };
    let mut item = item.clone();
    for trait_item in &mut item.items {
        if let syn::TraitItem::Fn(method) = trait_item {
            method.sig = erase.fold_signature(method.sig.clone());
        }
    }
    item
}

/// `Opaque`, at `ty`'s span, so an error about it points at the type in the
/// trait.
fn opaque(ty: &syn::Type) -> syn::Type {
    let span = syn::spanned::Spanned::span(ty);
    parse_quote_spanned! {span=> ::thruput_sdk::signer::Opaque }
}

/// The type argument of `Signed<T>` or `Encoded<T>`.
fn bytes_payload(ty: &mut syn::Type) -> Option<&mut syn::Type> {
    let syn::Type::Path(path) = ty else {
        return None;
    };
    let last = path.path.segments.last_mut()?;
    if last.ident != "Signed" && last.ident != "Encoded" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(args) = &mut last.arguments else {
        return None;
    };
    if args.args.len() != 1 {
        return None;
    }
    match args.args.first_mut()? {
        syn::GenericArgument::Type(inner) => Some(inner),
        _ => None,
    }
}

/// Whether `ty` is one of this trait's associated types: `Self::X`, or
/// `<Self as Trait>::X` where `Trait` is this trait. A projection through
/// another trait, such as a supertrait's `<Self as Policy>::X`, is that
/// trait's type, not this one's.
fn is_assoc_type(
    ty: &syn::Type,
    trait_ident: &syn::Ident,
    assoc_types: &[syn::Ident],
) -> bool {
    let syn::Type::Path(path) = ty else {
        return false;
    };
    let last = match &path.qself {
        Some(qself) => {
            let is_self = matches!(
                &*qself.ty,
                syn::Type::Path(inner) if inner.qself.is_none() && inner.path.is_ident("Self")
            );
            // `<Self as Trait>::X` is the path `Trait::X`, with the trait as
            // the segment before `qself.position`.
            let names_this_trait = qself.position > 0
                && path.path.segments[qself.position - 1].ident
                    == *trait_ident;
            if !is_self || !names_this_trait {
                return false;
            }
            path.path.segments.last()
        }
        None => {
            let segments = &path.path.segments;
            if segments.len() != 2 || segments[0].ident != "Self" {
                return false;
            }
            segments.last()
        }
    };
    last.is_some_and(|segment| {
        segment.arguments.is_none() && assoc_types.contains(&segment.ident)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use quote::ToTokens;

    fn signed_op() -> syn::ItemTrait {
        parse_quote! {
            pub trait SignedOp {
                type Request;
                type Grant;
                fn execute_signed_op(
                    &mut self,
                    op: Operation<Self::Request>,
                    signature: &Signature,
                ) -> Signed<<Self as SignedOp>::Grant>;
                fn maybe(&self) -> Signed<Option<Self::Grant>>;
                fn policy(&self) -> Encoded<<Self as Policy>::Grant>;
            }
        }
    }

    #[test]
    fn opaque_replaces_each_associated_type_in_any_position() {
        let item = signed_op();
        let assoc = trait_assoc_types(&item).unwrap();
        let opaque = with_opaque(&item, &assoc).to_token_stream().to_string();
        assert!(
            opaque.contains(
                "op : Operation < :: thruput_sdk :: signer :: Opaque >"
            ),
            "{opaque}"
        );
        assert!(
            opaque.contains("Signed < :: thruput_sdk :: signer :: Opaque >"),
            "{opaque}"
        );
        // A payload that names an associated type is not known as a whole.
        assert!(
            opaque.contains(
                "fn maybe (& self) -> Signed < :: thruput_sdk :: signer :: Opaque >"
            ),
            "{opaque}"
        );
        // Another trait's associated type is that trait's: it stays.
        assert!(
            opaque.contains("Encoded < < Self as Policy > :: Grant >"),
            "{opaque}"
        );
    }

    #[test]
    fn spec_bounds_are_added_to_each_associated_type() {
        let mut item = signed_op();
        add_spec_bounds(&mut item);
        let tokens = item.to_token_stream().to_string();
        assert_eq!(
            tokens.matches("ContractTypeRefSpec").count(),
            2,
            "{tokens}"
        );
    }

    #[test]
    fn rejects_defaults_generics_and_cfg() {
        for item in [
            parse_quote! { trait T { type X = u32; } },
            parse_quote! { trait T { type X<A>; } },
            parse_quote! { trait T { #[cfg(test)] type X; } },
        ] {
            assert!(trait_assoc_types(&item).is_err());
        }
    }
}
