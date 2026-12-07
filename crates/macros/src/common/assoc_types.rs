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
//! implementation, so they use `Opaque` for every associated type. Both must
//! still be valid with `Opaque` in place: the client must compile (a value
//! that cannot be sent fails with `CallArg`'s or `CallReturn`'s message),
//! and the spec must follow the format's rules for `Opaque`, which spec-tool
//! checks when the interface is built. In practice, an associated type sits
//! directly inside `Signed<..>` or `Encoded<..>`, or is a type argument that
//! lands there, as in `Operation<Self::Request>`.
//!
//! A signature names `Self` only as `Self::X`, for one of the trait's own
//! associated types. Anything else about `Self`, such as a supertrait's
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
        assoc_types: &'a [syn::Ident],
        found: Option<syn::Type>,
    }

    impl<'ast> Visit<'ast> for Find<'_> {
        fn visit_type(&mut self, ty: &'ast syn::Type) {
            if self.found.is_some() || is_assoc_type(ty, self.assoc_types) {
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
            "a #[contract] trait's signature can name `Self` only as \
             `Self::X`, for one of its own associated types: its client and \
             its own spec know no implementation",
        )),
        None => Ok(()),
    }
}

/// Whether `ty` is `Self`, a path through it, or a qualified path whose
/// `<.. as Trait>` part names `Self` anywhere, as `<Self::X as Trait>::Y`
/// does: an implementation's associated type projected through a trait.
fn names_self(ty: &syn::Type) -> bool {
    let syn::Type::Path(path) = ty else {
        return false;
    };
    match &path.qself {
        Some(qself) => mentions_self(&qself.ty),
        None => path
            .path
            .segments
            .first()
            .is_some_and(|segment| segment.ident == "Self"),
    }
}

/// Whether any path in `ty` is, or starts with, `Self`.
fn mentions_self(ty: &syn::Type) -> bool {
    struct Find(bool);

    impl<'ast> Visit<'ast> for Find {
        fn visit_path(&mut self, path: &'ast syn::Path) {
            if path.segments.first().is_some_and(|s| s.ident == "Self") {
                self.0 = true;
            }
            syn::visit::visit_path(self, path);
        }
    }

    let mut find = Find(false);
    find.visit_type(ty);
    find.0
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
        assoc_types: &'a [syn::Ident],
    }

    impl Fold for Erase<'_> {
        fn fold_type(&mut self, ty: syn::Type) -> syn::Type {
            if is_assoc_type(&ty, self.assoc_types) {
                // Keep the span, so an error about `Opaque` points at the
                // associated type in the trait.
                let span = syn::spanned::Spanned::span(&ty);
                return parse_quote_spanned! {span=> ::thruput_sdk::signer::Opaque };
            }
            syn::fold::fold_type(self, ty)
        }
    }

    let mut erase = Erase { assoc_types };
    let mut item = item.clone();
    for trait_item in &mut item.items {
        if let syn::TraitItem::Fn(method) = trait_item {
            method.sig = erase.fold_signature(method.sig.clone());
        }
    }
    item
}

/// Whether `ty` is `Self::X` for one of this trait's associated types.
/// A qualified path such as `<Self as Trait>::X` is not accepted: whether it
/// names this trait's type cannot be told reliably from the path alone.
fn is_assoc_type(ty: &syn::Type, assoc_types: &[syn::Ident]) -> bool {
    let syn::Type::Path(path) = ty else {
        return false;
    };
    let segments = &path.path.segments;
    path.qself.is_none()
        && segments.len() == 2
        && segments[0].ident == "Self"
        && segments[0].arguments.is_none()
        && segments[1].arguments.is_none()
        && assoc_types.contains(&segments[1].ident)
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
                ) -> Signed<Self::Grant>;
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
