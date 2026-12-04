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
//! interface. A token or `Encoded` whose inner type is partly `Opaque`
//! records its inner type as `Opaque` (`ContractTypeView::as_bytes_payload`).
//!
//! For the same reason, a signature names `Self` only through the trait's
//! own associated types: anything else about `Self`, such as a supertrait's
//! associated type, is known only to an implementation.

use syn::fold::Fold;
use syn::parse::Result;
use syn::visit::Visit;
use syn::{parse_quote, parse_quote_spanned};

/// The trait's associated types, in declaration order. Each is one type for
/// every build and every caller: no default, no generics, no `#[cfg]`. Also
/// checks that the trait's signatures name `Self` only through them.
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
    reject_other_self_types(item, &idents)?;
    Ok(idents)
}

/// Rejects a type in a method signature that names `Self` other than as one
/// of this trait's associated types.
fn reject_other_self_types(
    item: &syn::ItemTrait,
    assoc_types: &[syn::Ident],
) -> Result<()> {
    struct Find<'a> {
        trait_ident: &'a syn::Ident,
        assoc_types: &'a [syn::Ident],
        found: Option<syn::Type>,
    }

    impl<'ast> Visit<'ast> for Find<'_> {
        fn visit_type(&mut self, ty: &'ast syn::Type) {
            if self.found.is_some()
                || is_assoc_type(ty, self.trait_ident, self.assoc_types)
            {
                return;
            }
            if names_self(ty) {
                self.found = Some(ty.clone());
                return;
            }
            syn::visit::visit_type(self, ty);
        }
    }

    let mut find = Find {
        trait_ident: &item.ident,
        assoc_types,
        found: None,
    };
    for trait_item in &item.items {
        if let syn::TraitItem::Fn(method) = trait_item {
            for input in &method.sig.inputs {
                if let syn::FnArg::Typed(arg) = input {
                    find.visit_type(&arg.ty);
                }
            }
            if let syn::ReturnType::Type(_, ty) = &method.sig.output {
                find.visit_type(ty);
            }
        }
    }
    match find.found {
        Some(ty) => Err(syn::Error::new_spanned(
            ty,
            "a #[contract] trait's signature can name `Self` only through \
             its own associated types, as `Self::X`: its client and its own \
             spec know no implementation",
        )),
        None => Ok(()),
    }
}

/// Whether `ty` is `Self` or a path through it.
fn names_self(ty: &syn::Type) -> bool {
    let syn::Type::Path(path) = ty else {
        return false;
    };
    match &path.qself {
        Some(qself) => matches!(
            &*qself.ty,
            syn::Type::Path(inner) if inner.qself.is_none() && inner.path.is_ident("Self")
        ),
        None => path
            .path
            .segments
            .first()
            .is_some_and(|segment| segment.ident == "Self"),
    }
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
    struct Erase<'a> {
        trait_ident: &'a syn::Ident,
        assoc_types: &'a [syn::Ident],
    }

    impl Fold for Erase<'_> {
        fn fold_type(&mut self, ty: syn::Type) -> syn::Type {
            if is_assoc_type(&ty, self.trait_ident, self.assoc_types) {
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

/// Whether `ty` is one of this trait's associated types: `Self::X`, or
/// `<Self as Trait>::X` where `Trait` is this trait.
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
            // `<Self as Trait>::X` is the path `Trait::X`, with the trait as
            // the segment before `qself.position`.
            let names_this_trait = qself.position > 0
                && path.path.segments[qself.position - 1].ident
                    == *trait_ident;
            if !names_self(ty) || !names_this_trait {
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
