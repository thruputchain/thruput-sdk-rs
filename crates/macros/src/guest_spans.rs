//! Guest-only macro output must not carry source spans; see
//! `common::util::relocate_to_call_site`.
//!
//! The tests parse author input from strings, starting on line 2. With the
//! `span-locations` feature of proc-macro2, author tokens then have line 2
//! or later. Generated tokens have the call-site span, or, for literals that
//! `quote!` parses from text, line 1.

use crate::common::config::Config;
use darling::FromMeta;
use darling::ast::NestedMeta;
use proc_macro2::{Delimiter, TokenStream, TokenTree};

/// Parses author input so that it starts on line 2.
fn input(source: &str) -> TokenStream {
    format!("\n{source}").parse().unwrap()
}

fn parse_config(attrs: &str) -> Config {
    Config::from_list(&NestedMeta::parse_meta_list(input(attrs)).unwrap())
        .unwrap()
}

fn parse<T: syn::parse::Parse>(source: &str) -> T {
    syn::parse2(input(source)).unwrap()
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

/// Returns the text of every token in `tokens` with a span in author input.
fn source_spanned(tokens: TokenStream) -> Vec<String> {
    let mut found = Vec::new();
    for tree in tokens {
        if tree.span().start().line >= 2 {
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
    let tokens = input("a (b [c { d }])");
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

#[test]
fn macro_invocations_keep_their_spans() {
    // `line!()` expands at its own location, so the spec must see the
    // signature's location, or it advertises another array length.
    let output = contract(
        "",
        "impl Contract {\n pub fn take(data: [u8; ::core::line!() as usize]) {}\n}",
    );
    let mut items = Vec::new();
    host_off_items(output, &mut items);
    let spanned: Vec<String> =
        items.into_iter().flat_map(source_spanned).collect();
    // Each copy of the call keeps the span of every token, and nothing else
    // does.
    let call = [":", ":", "core", ":", ":", "line", "!", "()"];
    assert!(!spanned.is_empty(), "the guest items lost the call's spans");
    for copy in spanned.chunks(call.len()) {
        assert_eq!(copy, call);
    }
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
            "#[contract_type_spec(export, crate = \"::thruput_sdk\")] struct Receipt { amount: Amount, payer: Address }",
        ))
        .unwrap(),
    );
}
