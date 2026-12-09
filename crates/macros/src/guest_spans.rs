//! Guest-only macro output must not carry source spans.
//!
//! rust-analyzer shows an item behind a cfg that is off on the host as
//! inactive code at the source spans of its tokens. If such an item carries
//! the contract author's tokens, the editor fades the author's code. See
//! `common::util::relocate_to_call_site`.
//!
//! These tests parse the input from a string, so its tokens have source
//! text (with the `span-locations` feature of proc-macro2). Tokens that
//! `quote!` makes, and tokens with the call-site span, have none.

use crate::common::config::Config;
use darling::FromMeta;
use darling::ast::NestedMeta;
use proc_macro2::{Delimiter, TokenStream, TokenTree};

fn parse_config(attrs: &str) -> Config {
    let tokens: TokenStream = attrs.parse().unwrap();
    Config::from_list(&NestedMeta::parse_meta_list(tokens).unwrap()).unwrap()
}

fn parse<T: syn::parse::Parse>(source: &str) -> T {
    syn::parse_str(source).unwrap()
}

/// Whether the cfg predicate holds on a host build without the
/// `entrypoints` feature, or `None` if this test does not know.
fn holds_on_host(meta: &syn::Meta) -> Option<bool> {
    let list_args = |list: &syn::MetaList| {
        list.parse_args_with(
            syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
        )
        .unwrap()
        .iter()
        .map(holds_on_host)
        .collect::<Vec<_>>()
    };
    match meta {
        syn::Meta::NameValue(nv) => {
            let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(value),
                ..
            }) = &nv.value
            else {
                return None;
            };
            let value = value.value();
            if nv.path.is_ident("target_arch") {
                Some(value != "riscv32")
            } else if nv.path.is_ident("feature") && value == "entrypoints" {
                Some(false)
            } else {
                None
            }
        }
        syn::Meta::List(list) if list.path.is_ident("not") => {
            holds_on_host(&list.parse_args().unwrap()).map(|holds| !holds)
        }
        syn::Meta::List(list) if list.path.is_ident("all") => {
            let args = list_args(list);
            if args.contains(&Some(false)) {
                Some(false)
            } else if args.iter().all(|arg| *arg == Some(true)) {
                Some(true)
            } else {
                None
            }
        }
        syn::Meta::List(list) if list.path.is_ident("any") => {
            let args = list_args(list);
            if args.contains(&Some(true)) {
                Some(true)
            } else if args.iter().all(|arg| *arg == Some(false)) {
                Some(false)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Whether `attr` is the bracket group of a `#[cfg(..)]` that is off on
/// the host.
fn is_host_off_cfg(attr: &TokenTree) -> bool {
    let TokenTree::Group(group) = attr else {
        return false;
    };
    if group.delimiter() != Delimiter::Bracket {
        return false;
    }
    match syn::parse2::<syn::Meta>(group.stream()) {
        Ok(syn::Meta::List(list)) if list.path.is_ident("cfg") => {
            holds_on_host(&list.parse_args().unwrap()) == Some(false)
        }
        _ => false,
    }
}

/// Collects every item or statement behind a host-off `#[cfg]`, at any
/// depth. An item ends at its first top-level `;`, or at a brace group,
/// together with a `;` that follows it.
fn host_off_items(tokens: TokenStream, out: &mut Vec<TokenStream>) {
    let trees: Vec<TokenTree> = tokens.into_iter().collect();
    let mut i = 0;
    while i < trees.len() {
        let is_pound =
            matches!(&trees[i], TokenTree::Punct(p) if p.as_char() == '#');
        if is_pound && trees.get(i + 1).is_some_and(is_host_off_cfg) {
            let start = i;
            i += 2;
            while i < trees.len() {
                match &trees[i] {
                    TokenTree::Punct(p) if p.as_char() == ';' => break,
                    TokenTree::Group(g)
                        if g.delimiter() == Delimiter::Brace =>
                    {
                        if matches!(
                            trees.get(i + 1),
                            Some(TokenTree::Punct(p)) if p.as_char() == ';'
                        ) {
                            i += 1;
                        }
                        break;
                    }
                    _ => i += 1,
                }
            }
            out.push(
                trees[start..=i.min(trees.len() - 1)]
                    .iter()
                    .cloned()
                    .collect(),
            );
        } else if let TokenTree::Group(group) = &trees[i] {
            host_off_items(group.stream(), out);
        }
        i += 1;
    }
}

/// Returns the text of every token in `tokens` that has a source span.
fn source_spanned(tokens: TokenStream) -> Vec<String> {
    let mut found = Vec::new();
    for tree in tokens {
        if tree.span().source_text().is_some() {
            found.push(tree.to_string());
        }
        if let TokenTree::Group(group) = tree {
            found.extend(source_spanned(group.stream()));
        }
    }
    found
}

/// Checks that `output` has host-off items and that none of them carries a
/// source span.
fn assert_host_off_items_respanned(output: TokenStream) {
    let mut items = Vec::new();
    host_off_items(output, &mut items);
    assert!(!items.is_empty(), "the output has no host-off items");
    for item in items {
        let found = source_spanned(item.clone());
        assert!(
            found.is_empty(),
            "host-off item has source spans on {found:?}:\n{item}"
        );
    }
}

fn contract(attrs: &str, source: &str) -> TokenStream {
    let item: syn::Item = parse(source);
    crate::contract::apply_with_config(&item, &parse_config(attrs)).unwrap()
}

#[test]
fn source_spans_are_detected() {
    // Guards the other tests against a parse that loses locations.
    let item: syn::Item = parse("impl Iface for Contract {}");
    let mut tokens = proc_macro2::TokenStream::new();
    quote::ToTokens::to_tokens(&item, &mut tokens);
    assert!(!source_spanned(tokens).is_empty());
}

#[test]
fn relocate_to_call_site_clears_nested_spans() {
    let tokens: TokenStream = "a (b [c { d }])".parse().unwrap();
    assert_eq!(source_spanned(tokens.clone()).len(), 7);
    let respanned = crate::common::util::relocate_to_call_site(tokens.clone());
    assert!(source_spanned(respanned.clone()).is_empty());
    assert_eq!(respanned.to_string(), tokens.to_string());
}

/// Returns the argument of the first `__interface_record!` call in `tokens`.
/// The macro puts its argument into an rv32-only static, which this test
/// cannot see in the `#[contract]` output.
fn interface_record_arg(tokens: TokenStream) -> Option<TokenStream> {
    let trees: Vec<TokenTree> = tokens.into_iter().collect();
    trees.iter().enumerate().find_map(|(i, tree)| match tree {
        TokenTree::Ident(ident) if ident == "__interface_record" => {
            match trees.get(i + 2) {
                Some(TokenTree::Group(group)) => Some(group.stream()),
                _ => None,
            }
        }
        TokenTree::Group(group) => interface_record_arg(group.stream()),
        _ => None,
    })
}

#[test]
fn trait_impl_contract() {
    let output = contract(
        "",
        "impl Counter for Contract { fn increment(by: u32) -> u32 { by } }",
    );
    let record = interface_record_arg(output.clone()).unwrap();
    assert_eq!(source_spanned(record), Vec::<String>::new());
    assert_host_off_items_respanned(output);
}

#[test]
fn bare_impl_contract() {
    assert_host_off_items_respanned(contract(
        "emits(Transfer), throws(CounterError)",
        "impl Contract { pub fn increment(by: u32) -> u32 { by } }",
    ));
}

/// Returns the value of each `const METHOD` item in `tokens`, at any depth.
fn method_consts(tokens: TokenStream, out: &mut Vec<TokenStream>) {
    let trees: Vec<TokenTree> = tokens.into_iter().collect();
    for (i, tree) in trees.iter().enumerate() {
        match tree {
            TokenTree::Ident(ident)
                if ident == "METHOD"
                    && matches!(
                        trees.get(i.wrapping_sub(1)),
                        Some(TokenTree::Ident(kw)) if kw == "const"
                    ) =>
            {
                out.push(
                    trees[i..]
                        .iter()
                        .skip_while(
                            |t| !matches!(t, TokenTree::Punct(p) if p.as_char() == '='),
                        )
                        .skip(1)
                        .take_while(
                            |t| !matches!(t, TokenTree::Punct(p) if p.as_char() == ';'),
                        )
                        .cloned()
                        .collect(),
                );
            }
            TokenTree::Group(group) => method_consts(group.stream(), out),
            _ => {}
        }
    }
}

#[test]
fn method_spec_keeps_signature_locations() {
    // `line!()` expands at its token's location, so the spec must see the
    // same location as the signature, or it advertises another array length.
    let output = contract(
        "",
        "impl Contract {\n pub fn take(data: [u8; line!() as usize]) {}\n}",
    );
    let mut consts = Vec::new();
    method_consts(output.clone(), &mut consts);
    assert_eq!(consts.len(), 1, "{output}");
    assert!(
        source_spanned(consts.remove(0)).contains(&"line".to_string()),
        "the method spec lost the signature's locations"
    );
    assert_host_off_items_respanned(output);
}

#[test]
fn free_function_contract() {
    assert_host_off_items_respanned(contract(
        r#"interface = "Counter""#,
        "fn increment(by: u32) -> u32 { by }",
    ));
}

#[test]
fn trait_contract() {
    assert_host_off_items_respanned(contract(
        "emits(Transfer), throws(CounterError)",
        "pub trait Counter { fn increment(by: u32) -> u32; }",
    ));
}

#[test]
fn exported_interface_spec() {
    assert_host_off_items_respanned(
        crate::common::spec_reg::generate_interface_anchor_for_trait(&parse(
            "counter_if::Counter",
        )),
    );
}

#[test]
fn derive_event() {
    assert_host_off_items_respanned(
        crate::derive_event::expand(&parse(
            "#[event_spec(export)] struct Transfer { #[topic] to: Address, amount: Amount }",
        ))
        .unwrap(),
    );
}

#[test]
fn derive_contract_type_spec() {
    assert_host_off_items_respanned(
        crate::derive_contract_type_spec::expand(&parse(
            "#[contract_type_spec(export)] struct Receipt { amount: Amount, payer: Address }",
        ))
        .unwrap(),
    );
}
