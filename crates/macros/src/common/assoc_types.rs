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
pub fn with_opaque(
    item: &syn::ItemTrait,
    assoc_types: &[syn::Ident],
) -> syn::ItemTrait {
    struct Opaque<'a>(&'a [syn::Ident]);

    impl Fold for Opaque<'_> {
        fn fold_type(&mut self, ty: syn::Type) -> syn::Type {
            if is_assoc_type(&ty, self.0) {
                // Keep the span, so an error about `Opaque` points at the
                // associated type in the trait.
                let span = syn::spanned::Spanned::span(&ty);
                return parse_quote_spanned! {span=> ::thruput_sdk::signer::Opaque };
            }
            syn::fold::fold_type(self, ty)
        }
    }

    if assoc_types.is_empty() {
        return item.clone();
    }
    let mut item = item.clone();
    for trait_item in &mut item.items {
        if let syn::TraitItem::Fn(method) = trait_item {
            method.sig =
                Opaque(assoc_types).fold_signature(method.sig.clone());
        }
    }
    item
}

/// Whether `ty` is one of the associated types: `Self::X`, or
/// `<Self as Trait>::X`.
fn is_assoc_type(ty: &syn::Type, assoc_types: &[syn::Ident]) -> bool {
    let syn::Type::Path(path) = ty else {
        return false;
    };
    let last = match &path.qself {
        Some(qself) => {
            let is_self = matches!(
                &*qself.ty,
                syn::Type::Path(inner) if inner.qself.is_none() && inner.path.is_ident("Self")
            );
            if !is_self {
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
        assert!(!opaque.contains("Self ::"), "{opaque}");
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
