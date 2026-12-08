use crate::common::type_params::TypeParams;
use darling::FromMeta;
use darling::util::SpannedValue;
use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::Item;

#[derive(Debug, Default, FromMeta)]
pub struct ContractTypeArgs {
    pub name: Option<SpannedValue<String>>,
    pub export: Option<bool>,
    /// `mint = false`: no preimage mirror and no `Mintable` impls, for a
    /// type that is never a token payload, such as a call result that holds
    /// a `Signed<Opaque>`.
    pub mint: Option<bool>,
}

pub fn expand(args: ContractTypeArgs, item: Item) -> TokenStream {
    if let Some(name) = &args.name
        && let Err(err) =
            crate::common::util::validate_spec_name(name.span(), name)
    {
        return err.into_compile_error();
    }

    match item {
        Item::Enum(item) => {
            if let Err(err) = crate::check_enum_discriminants(&item.variants) {
                return err.into_compile_error();
            }
            let shape = match Shape::new(
                &item.ident,
                &item.generics,
                item.variants.iter().flat_map(|variant| &variant.fields),
            ) {
                Ok(shape) => shape,
                Err(err) => return err.into_compile_error(),
            };
            let ident = &item.ident;
            let name = expand_contract_type_name(ident, &item.generics, &args);
            let collect_auth =
                expand_auth_handles_enum(&item, &shape, AuthWalk::Collect);
            let receive_auth =
                expand_auth_handles_enum(&item, &shape, AuthWalk::Receive);
            let export_attr = if args.export == Some(true) {
                quote! { #[contract_type_spec(export)] }
            } else {
                quote! {}
            };
            let (preimage_mod, mintable_enum) = if args.mint == Some(false) {
                (quote! {}, quote! {})
            } else {
                match generate_preimage_and_mintable_enum(&item, &shape) {
                    Ok(pair) => pair,
                    Err(err) => return err.into_compile_error(),
                }
            };
            let xdr_bound = shape.xdr_bound_attr(|ty| quote! { #ty });
            let owned_ref_arg = shape.owned_ref_arg(ident);
            quote! {
                #[derive(::thruput_sdk::ReadXDR, ::thruput_sdk::WriteXDR, ::thruput_sdk::ContractTypeSpec)]
                #[xdrs(crate = "::thruput_sdk::__xdrs")]
                #xdr_bound
                #[repr(i32)]
                #export_attr
                #item

                #preimage_mod

                #name

                #collect_auth

                #receive_auth

                #owned_ref_arg

                #mintable_enum
            }
        }
        Item::Struct(item) => {
            let shape =
                match Shape::new(&item.ident, &item.generics, &item.fields) {
                    Ok(shape) => shape,
                    Err(err) => return err.into_compile_error(),
                };
            let ident = &item.ident;
            let name = expand_contract_type_name(ident, &item.generics, &args);
            let collect_auth =
                expand_auth_handles_struct(&item, &shape, AuthWalk::Collect);
            let receive_auth =
                expand_auth_handles_struct(&item, &shape, AuthWalk::Receive);
            let (preimage_mod, mintable) = if args.mint == Some(false) {
                (quote! {}, quote! {})
            } else {
                match generate_preimage_and_mintable(&item, &shape) {
                    Ok(pair) => pair,
                    Err(err) => return err.into_compile_error(),
                }
            };
            let export_attr = if args.export == Some(true) {
                quote! { #[contract_type_spec(export)] }
            } else {
                quote! {}
            };

            let spec_input =
                derive_input_from_item_struct(&item, &export_attr);
            let spec_tokens =
                match crate::derive_contract_type_spec::expand(&spec_input) {
                    Ok(tokens) => tokens,
                    Err(err) => return err.into_compile_error(),
                };

            // Reconstruct the struct from parts to avoid duplicating the
            // #[contract_type] attribute that syn already consumed.
            let user_attrs: Vec<_> = item.attrs.iter().collect();
            let vis = &item.vis;
            let generics = &item.generics;
            let fields = &item.fields;
            let semi = item.semi_token.map(|s| quote! { #s });

            let original_struct = match fields {
                syn::Fields::Named(_) => quote! {
                    #(#user_attrs)*
                    #vis struct #ident #generics #fields
                },
                syn::Fields::Unnamed(_) => quote! {
                    #(#user_attrs)*
                    #vis struct #ident #generics #fields #semi
                },
                syn::Fields::Unit => quote! {
                    #(#user_attrs)*
                    #vis struct #ident #generics #semi
                },
            };

            let xdr_bound = shape.xdr_bound_attr(|ty| quote! { #ty });
            let owned_ref_arg = shape.owned_ref_arg(ident);
            quote! {
                #[derive(::thruput_sdk::ReadXDR, ::thruput_sdk::WriteXDR)]
                #[xdrs(crate = "::thruput_sdk::__xdrs")]
                #xdr_bound
                #original_struct

                #preimage_mod

                #name

                #spec_tokens

                #collect_auth

                #receive_auth

                #owned_ref_arg

                #mintable
            }
        }
        other => syn::Error::new_spanned(
            other,
            "#[contract_type] is only supported on enums and structs",
        )
        .into_compile_error(),
    }
}

/// Build a synthetic `DeriveInput` from the `ItemStruct` so that
/// `ContractTypeSpec` derive logic can run on the concrete field types.
fn derive_input_from_item_struct(
    item: &syn::ItemStruct,
    export_attr: &TokenStream,
) -> syn::DeriveInput {
    let mut attrs = item.attrs.clone();
    // Add the export attribute if present so the derive picks it up.
    if !export_attr.is_empty() {
        attrs.push(syn::parse_quote!(#[contract_type_spec(export)]));
    }
    syn::DeriveInput {
        attrs,
        vis: item.vis.clone(),
        ident: item.ident.clone(),
        generics: item.generics.clone(),
        data: syn::Data::Struct(syn::DataStruct {
            struct_token: item.struct_token,
            fields: item.fields.clone(),
            semi_token: item.semi_token,
        }),
    }
}

fn expand_contract_type_name(
    ident: &syn::Ident,
    generics: &syn::Generics,
    args: &ContractTypeArgs,
) -> TokenStream {
    crate::contract_type_name_impl(
        &crate::common::contract::sdk_crate_path(),
        ident,
        generics,
        args.name.as_ref().map(|name| name.as_str()),
        // `#[contract_type]` declares no version of its own; the crate's it is.
        None,
    )
}

/// Which auth-handle walker trait to generate. Collect and Receive
/// differ only in trait path, method signature, and per-field call —
/// parameterized here so the struct/enum field-walking logic exists
/// once.
#[derive(Clone, Copy)]
enum AuthWalk {
    Collect,
    Receive,
}

impl AuthWalk {
    fn call_on(self, target: TokenStream) -> TokenStream {
        match self {
            AuthWalk::Collect => {
                quote! { #target.collect_auth_handles(out)?; }
            }
            AuthWalk::Receive => {
                quote! { #target.receive_auth_handles(handles)?; }
            }
        }
    }

    fn impl_block(
        self,
        ident: &syn::Ident,
        shape: &Shape<'_>,
        body: TokenStream,
    ) -> TokenStream {
        let trait_path = match self {
            AuthWalk::Collect => quote! { ::thruput_sdk::CollectAuthHandles },
            AuthWalk::Receive => quote! { ::thruput_sdk::ReceiveAuthHandles },
        };
        let header = shape.impl_header(
            &trait_path,
            ident,
            |ty| quote! { #ty: #trait_path },
        );
        match self {
            AuthWalk::Collect => quote! {
                #header {
                    fn collect_auth_handles(
                        &self,
                        out: &mut ::thruput_sdk::AuthHandleBuf,
                    ) -> Result<(), ::thruput_sdk::FaultString> {
                        #body
                        Ok(())
                    }
                }
            },
            AuthWalk::Receive => quote! {
                #header {
                    fn receive_auth_handles(
                        &mut self,
                        handles: &mut impl ::core::iter::Iterator<Item = u32>,
                    ) -> Result<(), ::thruput_sdk::AuthTokenError> {
                        #body
                        Ok(())
                    }
                }
            },
        }
    }
}

fn expand_auth_handles_struct(
    item: &syn::ItemStruct,
    shape: &Shape<'_>,
    walk: AuthWalk,
) -> TokenStream {
    let field_calls: Vec<TokenStream> = match &item.fields {
        syn::Fields::Named(fields) => fields
            .named
            .iter()
            .map(|f| {
                let name = &f.ident;
                walk.call_on(quote! { self.#name })
            })
            .collect(),
        syn::Fields::Unnamed(fields) => fields
            .unnamed
            .iter()
            .enumerate()
            .map(|(i, _)| {
                let idx = syn::Index::from(i);
                walk.call_on(quote! { self.#idx })
            })
            .collect(),
        syn::Fields::Unit => vec![],
    };

    walk.impl_block(&item.ident, shape, quote! { #(#field_calls)* })
}

fn expand_auth_handles_enum(
    item: &syn::ItemEnum,
    shape: &Shape<'_>,
    walk: AuthWalk,
) -> TokenStream {
    let arms: Vec<TokenStream> = item
        .variants
        .iter()
        .map(|variant| {
            let vident = &variant.ident;
            match &variant.fields {
                syn::Fields::Named(fields) => {
                    let bindings: Vec<syn::Ident> = fields
                        .named
                        .iter()
                        .map(|f| {
                            format_ident!(
                                "__field_{}",
                                f.ident.as_ref().expect("named field has ident")
                            )
                        })
                        .collect();
                    let pattern_fields: Vec<TokenStream> = fields
                        .named
                        .iter()
                        .zip(&bindings)
                        .map(|(f, b)| {
                            let name = &f.ident;
                            quote! { #name: #b }
                        })
                        .collect();
                    let calls: Vec<TokenStream> = bindings
                        .iter()
                        .map(|b| walk.call_on(quote! { #b }))
                        .collect();
                    quote! {
                        Self::#vident { #(#pattern_fields),* } => { #(#calls)* }
                    }
                }
                syn::Fields::Unnamed(fields) => {
                    let bindings: Vec<syn::Ident> = (0..fields.unnamed.len())
                        .map(|i| quote::format_ident!("f{}", i))
                        .collect();
                    let calls: Vec<TokenStream> = bindings
                        .iter()
                        .map(|b| walk.call_on(quote! { #b }))
                        .collect();
                    quote! {
                        Self::#vident(#(#bindings),*) => { #(#calls)* }
                    }
                }
                syn::Fields::Unit => {
                    quote! { Self::#vident => {} }
                }
            }
        })
        .collect();

    let ident = &item.ident;
    walk.impl_block(
        ident,
        shape,
        quote! {
            match self {
                #(#arms,)*
            }
        },
    )
}

/// Generate a `#[doc(hidden)]` companion module containing a `Preimage`
/// struct, plus `MintableType` and `Mintable` impls for the original struct.
///
/// Each field `T` in the Preimage becomes
/// `<T as ::thruput_sdk::mintable::MintableType>::Preimage`.
///
/// Returns `(preimage_mod_tokens, mintable_impl_tokens)`.
fn generate_preimage_and_mintable(
    item: &syn::ItemStruct,
    shape: &Shape<'_>,
) -> syn::Result<(TokenStream, TokenStream)> {
    let ident = &item.ident;
    let vis = &item.vis;
    let mod_name = format_ident!("__preimage_{}", ident);
    let Mirror {
        generics,
        where_clause,
        xdr_bound,
        mintable_type,
        mintable,
        ty_generics,
    } = shape.mirror(ident);

    match &item.fields {
        syn::Fields::Named(fields) => {
            let preimage_fields: Vec<TokenStream> = fields
                .named
                .iter()
                .map(|f| {
                    let field_vis = &f.vis;
                    let name = &f.ident;
                    let ty = &f.ty;
                    quote! {
                        #field_vis #name: <#ty as ::thruput_sdk::mintable::MintableType>::Preimage
                    }
                })
                .collect();

            let preimage_mod = quote! {
                #[doc(hidden)]
                #[allow(non_snake_case)]
                #vis mod #mod_name {
                    use super::*;

                    #[derive(::thruput_sdk::ReadXDR, ::thruput_sdk::WriteXDR)]
                    #[xdrs(crate = "::thruput_sdk::__xdrs")]
                    #xdr_bound
                    pub struct Preimage #generics #where_clause {
                        #(#preimage_fields,)*
                    }
                }
            };

            let mint_fields: Vec<TokenStream> = fields
                .named
                .iter()
                .map(|f| {
                    let name = &f.ident;
                    let ty = &f.ty;
                    quote! {
                        #name: <#ty as ::thruput_sdk::Mintable>::mint_into_parent(
                            preimage.#name, children,
                        )
                    }
                })
                .collect();

            let mintable_impl: TokenStream = quote! {
                #mintable_type {
                    type Preimage = #mod_name::Preimage #ty_generics;
                }

                #mintable {
                    fn mint_into_parent(
                        preimage: Self::Preimage,
                        children: &mut ::thruput_sdk::mintable::ChildNodeBuf,
                    ) -> Self {
                        Self {
                            #(#mint_fields,)*
                        }
                    }
                }
            };

            Ok((preimage_mod, mintable_impl))
        }
        syn::Fields::Unnamed(fields) => {
            let preimage_fields: Vec<TokenStream> = fields
                .unnamed
                .iter()
                .map(|f| {
                    let field_vis = &f.vis;
                    let ty = &f.ty;
                    quote! {
                        #field_vis <#ty as ::thruput_sdk::mintable::MintableType>::Preimage
                    }
                })
                .collect();

            let preimage_mod = quote! {
                #[doc(hidden)]
                #[allow(non_snake_case)]
                #vis mod #mod_name {
                    use super::*;

                    #[derive(::thruput_sdk::ReadXDR, ::thruput_sdk::WriteXDR)]
                    #[xdrs(crate = "::thruput_sdk::__xdrs")]
                    #xdr_bound
                    pub struct Preimage #generics (
                        #(#preimage_fields,)*
                    ) #where_clause;
                }
            };

            let mint_fields: Vec<TokenStream> = fields
                .unnamed
                .iter()
                .enumerate()
                .map(|(i, f)| {
                    let idx = syn::Index::from(i);
                    let ty = &f.ty;
                    quote! {
                        <#ty as ::thruput_sdk::Mintable>::mint_into_parent(
                            preimage.#idx, children,
                        )
                    }
                })
                .collect();

            let mintable_impl = quote! {
                #mintable_type {
                    type Preimage = #mod_name::Preimage #ty_generics;
                }

                #mintable {
                    fn mint_into_parent(
                        preimage: Self::Preimage,
                        children: &mut ::thruput_sdk::mintable::ChildNodeBuf,
                    ) -> Self {
                        Self(
                            #(#mint_fields,)*
                        )
                    }
                }
            };

            Ok((preimage_mod, mintable_impl))
        }
        syn::Fields::Unit => {
            let preimage_mod = quote! {
                #[doc(hidden)]
                #[allow(non_snake_case)]
                #vis mod #mod_name {
                    #[derive(::thruput_sdk::ReadXDR, ::thruput_sdk::WriteXDR)]
                    #[xdrs(crate = "::thruput_sdk::__xdrs")]
                    pub struct Preimage;
                }
            };

            let mintable_impl = quote! {
                #mintable_type {
                    type Preimage = #mod_name::Preimage #ty_generics;
                }

                #mintable {
                    fn mint_into_parent(
                        _preimage: Self::Preimage,
                        _children: &mut ::thruput_sdk::mintable::ChildNodeBuf,
                    ) -> Self {
                        Self
                    }
                }
            };

            Ok((preimage_mod, mintable_impl))
        }
    }
}

/// Enum counterpart of [`generate_preimage_and_mintable`]: a mirrored
/// `Preimage` enum (same variants, same explicit discriminants, every
/// field type `T` replaced by `<T as MintableType>::Preimage`) plus
/// `MintableType`/`Mintable` impls whose `mint_into_parent` recurses
/// into each variant's fields, so `Signed` fields in enum payloads mint
/// child auth-token nodes exactly like struct fields do.
fn generate_preimage_and_mintable_enum(
    item: &syn::ItemEnum,
    shape: &Shape<'_>,
) -> syn::Result<(TokenStream, TokenStream)> {
    let ident = &item.ident;
    let vis = &item.vis;
    let mod_name = format_ident!("__preimage_{}", ident);
    let Mirror {
        generics,
        where_clause,
        xdr_bound,
        mintable_type,
        mintable,
        ty_generics,
    } = shape.mirror(ident);

    let mut preimage_variants: Vec<TokenStream> = Vec::new();
    let mut mint_arms: Vec<TokenStream> = Vec::new();

    for variant in &item.variants {
        let vident = &variant.ident;
        let Some((_, disc)) = variant.discriminant.as_ref() else {
            return Err(syn::Error::new_spanned(
                variant,
                "enum variants must use explicit discriminants for contract specs",
            ));
        };

        match &variant.fields {
            syn::Fields::Named(fields) => {
                let pre_fields: Vec<TokenStream> = fields
                    .named
                    .iter()
                    .map(|f| {
                        let name = &f.ident;
                        let ty = &f.ty;
                        quote! {
                            #name: <#ty as ::thruput_sdk::mintable::MintableType>::Preimage
                        }
                    })
                    .collect();
                preimage_variants.push(quote! {
                    #vident { #(#pre_fields),* } = #disc
                });

                let bindings: Vec<syn::Ident> = fields
                    .named
                    .iter()
                    .map(|f| {
                        format_ident!(
                            "__field_{}",
                            f.ident.as_ref().expect("named field has ident")
                        )
                    })
                    .collect();
                let pattern_fields: Vec<TokenStream> = fields
                    .named
                    .iter()
                    .zip(&bindings)
                    .map(|(f, b)| {
                        let name = &f.ident;
                        quote! { #name: #b }
                    })
                    .collect();
                let mints: Vec<TokenStream> = fields
                    .named
                    .iter()
                    .zip(&bindings)
                    .map(|(f, b)| {
                        let name = &f.ident;
                        let ty = &f.ty;
                        quote! {
                            #name: <#ty as ::thruput_sdk::Mintable>::mint_into_parent(
                                #b, children,
                            )
                        }
                    })
                    .collect();
                mint_arms.push(quote! {
                    #mod_name::Preimage::#vident { #(#pattern_fields),* } =>
                        Self::#vident { #(#mints),* }
                });
            }
            syn::Fields::Unnamed(fields) => {
                let pre_fields: Vec<TokenStream> = fields
                    .unnamed
                    .iter()
                    .map(|f| {
                        let ty = &f.ty;
                        quote! {
                            <#ty as ::thruput_sdk::mintable::MintableType>::Preimage
                        }
                    })
                    .collect();
                preimage_variants.push(quote! {
                    #vident(#(#pre_fields),*) = #disc
                });

                let bindings: Vec<syn::Ident> = (0..fields.unnamed.len())
                    .map(|i| format_ident!("f{}", i))
                    .collect();
                let mints: Vec<TokenStream> = fields
                    .unnamed
                    .iter()
                    .zip(&bindings)
                    .map(|(f, b)| {
                        let ty = &f.ty;
                        quote! {
                            <#ty as ::thruput_sdk::Mintable>::mint_into_parent(
                                #b, children,
                            )
                        }
                    })
                    .collect();
                mint_arms.push(quote! {
                    #mod_name::Preimage::#vident(#(#bindings),*) =>
                        Self::#vident(#(#mints),*)
                });
            }
            syn::Fields::Unit => {
                preimage_variants.push(quote! { #vident = #disc });
                mint_arms.push(quote! {
                    #mod_name::Preimage::#vident => Self::#vident
                });
            }
        }
    }

    let preimage_mod = quote! {
        #[doc(hidden)]
        #[allow(non_snake_case)]
        #vis mod #mod_name {
            use super::*;

            #[derive(::thruput_sdk::ReadXDR, ::thruput_sdk::WriteXDR)]
            #[xdrs(crate = "::thruput_sdk::__xdrs")]
            #xdr_bound
            #[repr(i32)]
            pub enum Preimage #generics #where_clause {
                #(#preimage_variants,)*
            }
        }
    };

    let mintable_impl = quote! {
        #mintable_type {
            type Preimage = #mod_name::Preimage #ty_generics;
        }

        #mintable {
            fn mint_into_parent(
                preimage: Self::Preimage,
                children: &mut ::thruput_sdk::mintable::ChildNodeBuf,
            ) -> Self {
                match preimage {
                    #(#mint_arms,)*
                }
            }
        }
    };

    Ok((preimage_mod, mintable_impl))
}

/// A contract type's generics and field types: what the impls it gets are
/// generic over, and which field types those impls bound.
///
/// Every impl a generic type gets bounds the field types that use a type
/// parameter, not the parameter, so `Envelope<Opaque>` encodes: its
/// `Encoded<Opaque>` field is bytes, though `Opaque` has no encoding. For a
/// type that is not generic, every bound list is empty and every impl is the
/// plain `impl Trait for Type`.
struct Shape<'a> {
    params: TypeParams,
    generics: &'a syn::Generics,
    /// Field types that use a type parameter, without repeats.
    generic_fields: Vec<&'a syn::Type>,
}

/// The pieces of a preimage mirror and its `Mintable` impls that depend on
/// the type's generics.
struct Mirror {
    /// The mirror's generics: the type's own.
    generics: TokenStream,
    /// Each generic field type is `MintableType`, so its `Preimage`
    /// projection is well formed.
    where_clause: TokenStream,
    /// The mirror's encoding bounds: each generic field's preimage encodes.
    xdr_bound: TokenStream,
    /// `impl<..> MintableType for Type<..> where ..`
    mintable_type: TokenStream,
    /// `impl<..> Mintable for Type<..> where ..`
    mintable: TokenStream,
    /// The mirror's arguments, as `Preimage<..>`.
    ty_generics: TokenStream,
}

impl<'a> Shape<'a> {
    fn new(
        ident: &syn::Ident,
        generics: &'a syn::Generics,
        fields: impl IntoIterator<Item = &'a syn::Field>,
    ) -> syn::Result<Self> {
        let params = TypeParams::new(ident, generics)?;
        let generic_fields = params
            .field_types_using(fields.into_iter().map(|field| &field.ty));
        Ok(Self {
            params,
            generics,
            generic_fields,
        })
    }

    /// `impl<..> #trait_path for #ident<..> where #predicates`, with one
    /// predicate per generic field type from `predicate`.
    fn impl_header(
        &self,
        trait_path: &TokenStream,
        ident: &syn::Ident,
        predicate: impl Fn(&syn::Type) -> TokenStream,
    ) -> TokenStream {
        let (impl_generics, ty_generics, _) = self.generics.split_for_impl();
        let predicates: Vec<_> =
            self.generic_fields.iter().map(|ty| predicate(ty)).collect();
        let where_clause = where_clause(&predicates);
        quote! { impl #impl_generics #trait_path for #ident #ty_generics #where_clause }
    }

    fn owned_ref_arg(&self, ident: &syn::Ident) -> TokenStream {
        let (impl_generics, ty_generics, _) = self.generics.split_for_impl();
        quote! { impl #impl_generics ::thruput_sdk::call::OwnedRefArg for #ident #ty_generics {} }
    }

    /// `#[xdr(bound(..))]` for the encoding derives: each generic field
    /// type, as `subject(ty)`, encodes and decodes. Empty for a type that is
    /// not generic.
    fn xdr_bound_attr(
        &self,
        subject: impl Fn(&syn::Type) -> TokenStream,
    ) -> TokenStream {
        if self.params.is_empty() {
            return quote! {};
        }
        let join = |bound: TokenStream| {
            self.generic_fields
                .iter()
                .map(|ty| {
                    let subject = subject(ty);
                    quote! { #subject: #bound }.to_string()
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let write = join(quote! { ::thruput_sdk::WriteXDR });
        let read = join(quote! { ::thruput_sdk::ReadXDR<'_r> });
        quote! { #[xdr(bound(write = #write, read = #read))] }
    }

    fn mirror(&self, ident: &syn::Ident) -> Mirror {
        let generics = self.generics;
        let (_, ty_generics, _) = generics.split_for_impl();
        let mintable_type_bounds: Vec<_> = self
            .generic_fields
            .iter()
            .map(|ty| quote! { #ty: ::thruput_sdk::mintable::MintableType })
            .collect();
        Mirror {
            generics: quote! { #generics },
            where_clause: where_clause(&mintable_type_bounds),
            xdr_bound: self.xdr_bound_attr(preimage_of),
            mintable_type: self.impl_header(
                &quote! { ::thruput_sdk::mintable::MintableType },
                ident,
                |ty| quote! { #ty: ::thruput_sdk::mintable::MintableType },
            ),
            mintable: self.impl_header(
                &quote! { ::thruput_sdk::Mintable },
                ident,
                |ty| {
                    let preimage = preimage_of(ty);
                    quote! {
                        #ty: ::thruput_sdk::Mintable,
                        #preimage: ::thruput_sdk::WriteXDR + for<'r> ::thruput_sdk::ReadXDR<'r>
                    }
                },
            ),
            ty_generics: quote! { #ty_generics },
        }
    }
}

fn where_clause(predicates: &[TokenStream]) -> TokenStream {
    if predicates.is_empty() {
        quote! {}
    } else {
        quote! { where #(#predicates),* }
    }
}

/// `<ty as MintableType>::Preimage`: a field's type in the preimage mirror.
fn preimage_of(ty: &syn::Type) -> TokenStream {
    quote! { <#ty as ::thruput_sdk::mintable::MintableType>::Preimage }
}
