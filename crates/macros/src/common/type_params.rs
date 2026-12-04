//! Type parameters of a generic contract type.
//!
//! A generic `#[contract_type]` has one spec definition, whatever its type
//! arguments are. Its fields reach a parameter through
//! `ContractTypeView::TypeParam`, and each use of the type passes its
//! arguments in `ContractTypeView::Named`.
//!
//! The macros build that definition by evaluating each field's spec with
//! every parameter replaced by a marker type whose spec is `TypeParam("T")`.
//! The definition then depends on no parameter, so it is one constant, and
//! one raw fragment, as for a type that is not generic.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::fold::Fold;
use syn::visit::Visit;

/// The type parameters of a contract type, each with the marker type that
/// stands for it in the type's spec definition. Empty for a type that is not
/// generic.
pub struct TypeParams {
    params: Vec<(syn::Ident, syn::Ident)>,
}

impl TypeParams {
    /// Checks that `generics` are type parameters only, with no bounds, no
    /// defaults and no where clause. The macros add the bounds that each
    /// impl needs, on the field types, so a parameter itself needs none.
    pub fn new(
        ident: &syn::Ident,
        generics: &syn::Generics,
    ) -> syn::Result<Self> {
        if let Some(where_clause) = &generics.where_clause {
            return Err(syn::Error::new_spanned(
                where_clause,
                "a contract type takes no where clause; the impls bound \
                 the field types that use a type parameter",
            ));
        }
        let params = generics
            .params
            .iter()
            .map(|param| match param {
                syn::GenericParam::Type(param)
                    if param.bounds.is_empty() && param.default.is_none() =>
                {
                    let marker = format_ident!(
                        "__ThruputTypeParam_{}_{}",
                        ident,
                        param.ident
                    );
                    Ok((param.ident.clone(), marker))
                }
                syn::GenericParam::Type(param) => {
                    Err(syn::Error::new_spanned(
                        param,
                        "a contract type's type parameter takes no bounds or \
                     default; the impls bound the field types that use it",
                    ))
                }
                other => Err(syn::Error::new_spanned(
                    other,
                    "a contract type takes type parameters only, not \
                     lifetime or const parameters",
                )),
            })
            .collect::<syn::Result<_>>()?;
        Ok(Self { params })
    }

    pub fn is_empty(&self) -> bool {
        self.params.is_empty()
    }

    /// The parameter names, as the spec definition's `type_params`.
    pub fn names(&self) -> Vec<String> {
        self.params
            .iter()
            .map(|(param, _)| param.to_string())
            .collect()
    }

    pub fn idents(&self) -> impl Iterator<Item = &syn::Ident> {
        self.params.iter().map(|(param, _)| param)
    }

    /// `ident` with each parameter replaced by its marker, such as
    /// `Operation<__ThruputTypeParam_Operation_T>`. Its spec definition is
    /// the generic type's.
    pub fn marker_instance(&self, ident: &syn::Ident) -> TokenStream {
        if self.is_empty() {
            return quote! { #ident };
        }
        let markers = self.params.iter().map(|(_, marker)| marker);
        quote! { #ident<#(#markers),*> }
    }

    /// `ty` with each parameter replaced by its marker.
    pub fn substitute(&self, ty: &syn::Type) -> syn::Type {
        struct Substitute<'a>(&'a [(syn::Ident, syn::Ident)]);

        impl Fold for Substitute<'_> {
            fn fold_type_path(
                &mut self,
                path: syn::TypePath,
            ) -> syn::TypePath {
                if let Some(marker) = param_of(self.0, &path) {
                    return syn::parse_quote! { #marker };
                }
                syn::fold::fold_type_path(self, path)
            }
        }

        Substitute(&self.params).fold_type(ty.clone())
    }

    /// Whether `ty` uses a type parameter.
    pub fn used_in(&self, ty: &syn::Type) -> bool {
        struct Find<'a> {
            params: &'a [(syn::Ident, syn::Ident)],
            found: bool,
        }

        impl<'ast> Visit<'ast> for Find<'_> {
            fn visit_type_path(&mut self, path: &'ast syn::TypePath) {
                if param_of(self.params, path).is_some() {
                    self.found = true;
                }
                syn::visit::visit_type_path(self, path);
            }
        }

        let mut find = Find {
            params: &self.params,
            found: false,
        };
        find.visit_type(ty);
        find.found
    }

    /// The field types that use a type parameter, without repeats, in
    /// declaration order. An impl for a generic type bounds these, not its
    /// parameters, so that `Operation<Opaque>` encodes: its `Encoded<Opaque>`
    /// field encodes, though `Opaque` does not.
    pub fn field_types_using<'a>(
        &self,
        field_types: impl IntoIterator<Item = &'a syn::Type>,
    ) -> Vec<&'a syn::Type> {
        let mut found: Vec<&syn::Type> = Vec::new();
        for ty in field_types {
            if self.used_in(ty) && !found.contains(&ty) {
                found.push(ty);
            }
        }
        found
    }

    /// The marker types, each recording its parameter in the spec.
    pub fn marker_items(&self, krate: &syn::Path) -> TokenStream {
        let items = self.params.iter().map(|(param, marker)| {
            let name = param.to_string();
            quote! {
                #[doc(hidden)]
                #[allow(non_camel_case_types)]
                struct #marker;

                impl #krate::__contract_spec::ContractTypeRefSpec for #marker {
                    const INFO: #krate::__contract_spec::ContractTypeInfo<'static> =
                        #krate::__contract_spec::ContractTypeInfo {
                            ty: #krate::__contract_spec::ContractTypeView::TypeParam(#name),
                        };
                }
            }
        });
        quote! { #(#items)* }
    }
}

/// The marker for `path`, if `path` is one of the type parameters.
fn param_of<'a>(
    params: &'a [(syn::Ident, syn::Ident)],
    path: &syn::TypePath,
) -> Option<&'a syn::Ident> {
    if path.qself.is_some() {
        return None;
    }
    let ident = path.path.get_ident()?;
    params
        .iter()
        .find(|(param, _)| param == ident)
        .map(|(_, marker)| marker)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(generics: syn::Generics) -> syn::Result<TypeParams> {
        TypeParams::new(&syn::parse_quote!(Operation), &generics)
    }

    #[test]
    fn substitutes_each_use_of_a_parameter() {
        let params = params(syn::parse_quote!(<T, U>)).unwrap();
        let ty: syn::Type =
            syn::parse_quote!(Vec<(Encoded<T>, Option<U>, u32)>);
        let substituted = params.substitute(&ty);
        let expected: syn::Type = syn::parse_quote!(
            Vec<(
                Encoded<__ThruputTypeParam_Operation_T>,
                Option<__ThruputTypeParam_Operation_U>,
                u32
            )>
        );
        assert_eq!(substituted, expected);
    }

    #[test]
    fn a_path_through_a_parameter_is_not_the_parameter() {
        let params = params(syn::parse_quote!(<T>)).unwrap();
        // `T::Item` and `other::T` are not `T`; neither is replaced.
        let ty: syn::Type = syn::parse_quote!((other::T, T::Item));
        assert!(!params.used_in(&ty));
    }

    #[test]
    fn lists_each_field_type_that_uses_a_parameter_once() {
        let params = params(syn::parse_quote!(<T>)).unwrap();
        let fields: [syn::Type; 3] = [
            syn::parse_quote!(u64),
            syn::parse_quote!(Encoded<T>),
            syn::parse_quote!(Encoded<T>),
        ];
        let using: Vec<_> = params
            .field_types_using(&fields)
            .into_iter()
            .map(|ty| quote!(#ty).to_string())
            .collect();
        assert_eq!(using, ["Encoded < T >"]);
    }

    #[test]
    fn rejects_bounds_defaults_lifetimes_const_parameters_and_where_clauses() {
        for generics in [
            syn::parse_quote!(<T: Clone>),
            syn::parse_quote!(<T = u32>),
            syn::parse_quote!(<'a>),
            syn::parse_quote!(<const N: usize>),
        ] {
            assert!(params(generics).is_err());
        }
        let mut generics: syn::Generics = syn::parse_quote!(<T>);
        generics.where_clause = Some(syn::parse_quote!(where T: Clone));
        assert!(params(generics).is_err());
    }
}
