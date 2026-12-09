# Background: rust-analyzer issues and workarounds

No open rust-analyzer issue tracks this exact behavior, but there are closely
related threads. These summaries come from web search results, not from
reading the pages themselves, so check current status before citing them.

## rust-analyzer

- [rust-analyzer#22984](https://github.com/rust-lang/rust-analyzer/issues/22984)
  is the closest match. A proc macro attribute copied item names into a
  `#[cfg(feature = "client")]` module, and active code got grayed out. It was
  reportedly closed as not planned.
- [rust-analyzer PR #23472](https://github.com/rust-lang/rust-analyzer/pull/23472),
  "Don't mark active code as inactive in macro inputs", is an open fix. It
  maps each token separately and ignores input tokens that the expansion also
  uses outside the inactive item. That would fix the SDK macros' case. Its
  description reportedly says the patch is AI-generated and not reviewed by
  its author, so it is unclear whether it will land.
- [`inactive_code.rs`](https://github.com/rust-lang/rust-analyzer/blob/master/crates/ide-diagnostics/src/handlers/inactive_code.rs)
  is the diagnostic itself. The reported cause is that it takes the union of
  the spans of all input tokens in an inactive item. That would explain the
  fading of author code, and also why `Span::located_at` faded unrelated
  lines.
- [rust-analyzer#9753](https://github.com/rust-lang/rust-analyzer/issues/9753)
  is an older report about inactive-code diagnostics being mapped onto macro
  invocations.
- [rust-analyzer PR #22306](https://github.com/rust-lang/rust-analyzer/pull/22306),
  "Support inactive-code diagnostic in macros", added the diagnostic for code
  inside macros. rust-analyzer 1.98.0-nightly (2026-06-30) reports no
  inactive code in this repro's macro cases, so that version may predate it.

## Another project's workaround

Another project hit the same problem and chose a different workaround.
[anchor#5316](https://github.com/otter-sec/anchor/issues/5316) and
[anchor PR #5326](https://github.com/otter-sec/anchor/pull/5326) emit
`#[allow(rust_analyzer::inactive_code)]` next to the generated `#[cfg]`. That
issue reportedly says a rust-analyzer maintainer considers the behavior
working as intended and said the macro is the place to fix it. That makes an
upstream change less likely soon.

The `allow` approach leaves spans alone. It would avoid the hygiene limits of
giving copied tokens the call-site span (`$crate`, `line!()` and split local
bindings), and it would be removed by deleting one attribute per item.

rustc accepts the attribute on an active item with `#![deny(warnings)]`, on
both the host and `riscv32im-unknown-none-elf`, with the pinned nightly. That
matters because the gated items are active in RV32 builds. Whether the
attribute removes the fading in an editor is still untested; the
`AllowInactive` case in this repro checks that.
