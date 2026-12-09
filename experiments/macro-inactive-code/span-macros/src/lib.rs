//! Attribute macros for an `impl` block. Each one returns the block unchanged
//! and adds an item behind `#[cfg(target_arch = "riscv32")]` that copies the
//! method names. That cfg is off on host builds, so the added item is
//! inactive. The macros differ only in the spans and attributes of that item.

use proc_macro::{Delimiter, Group, Ident, Span, TokenStream, TokenTree};

/// The copied names keep the spans of the author's method names.
#[proc_macro_attribute]
pub fn author_spans(_attr: TokenStream, item: TokenStream) -> TokenStream {
    expand(item, Mode::AuthorSpans)
}

/// The copied names get the call-site span.
#[proc_macro_attribute]
pub fn call_site_spans(_attr: TokenStream, item: TokenStream) -> TokenStream {
    expand(item, Mode::CallSiteSpans)
}

/// The copied names keep their spans, and the inactive item carries
/// `#[allow(rust_analyzer::inactive_code)]`.
#[proc_macro_attribute]
pub fn allow_inactive(_attr: TokenStream, item: TokenStream) -> TokenStream {
    expand(item, Mode::AllowInactive)
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    AuthorSpans,
    CallSiteSpans,
    AllowInactive,
}

fn expand(item: TokenStream, mode: Mode) -> TokenStream {
    let mut methods = TokenStream::new();
    for mut name in method_names(&item) {
        if mode == Mode::CallSiteSpans {
            name.set_span(Span::call_site());
        }
        methods.extend(parse("fn"));
        methods.extend([TokenTree::Ident(name)]);
        methods.extend(parse("() {}"));
    }

    // const _: () = { struct Gated; impl Gated { <methods> } };
    let mut body = parse("struct Gated; impl Gated");
    body.extend([group(Delimiter::Brace, methods)]);

    let mut out = TokenStream::new();
    if mode == Mode::AllowInactive {
        out.extend(parse("#[allow(rust_analyzer::inactive_code)]"));
    }
    out.extend(parse(
        "#[cfg(target_arch = \"riscv32\")] #[allow(dead_code)] const _: () =",
    ));
    out.extend([group(Delimiter::Brace, body)]);
    out.extend(parse(";"));
    out.extend(item);
    out
}

/// The name after each `fn` in the item's last top-level brace group, which
/// is the body of an `impl` block.
fn method_names(item: &TokenStream) -> Vec<Ident> {
    let body = item
        .clone()
        .into_iter()
        .filter_map(|tree| match tree {
            TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => {
                Some(g)
            }
            _ => None,
        })
        .last()
        .expect("expected an impl block");

    let mut names = Vec::new();
    let mut trees = body.stream().into_iter();
    while let Some(tree) = trees.next() {
        if let TokenTree::Ident(ident) = &tree
            && ident.to_string() == "fn"
            && let Some(TokenTree::Ident(name)) = trees.next()
        {
            names.push(name);
        }
    }
    names
}

fn parse(source: &str) -> TokenStream {
    source.parse().unwrap()
}

fn group(delimiter: Delimiter, stream: TokenStream) -> TokenTree {
    TokenTree::Group(Group::new(delimiter, stream))
}
