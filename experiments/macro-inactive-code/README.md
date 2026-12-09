# rust-analyzer inactive code in macro output

Checks whether rust-analyzer fades active code when a proc macro copies
input tokens into an item behind a disabled `#[cfg]`.

The SDK's contract and spec macros do this. They emit guest-only items behind
`target_arch = "riscv32"` and `feature = "entrypoints"`, and some of those
items reuse the author's tokens, such as method names. rust-analyzer may map
the inactive item back through those tokens' spans and fade the author's code.
Some reports say it fades every line between the first and the last copied
token. This repro checks which rust-analyzer versions do that, and which
workarounds help.

This workspace has no dependencies. It does not use the SDK.

[BACKGROUND.md](BACKGROUND.md) lists related rust-analyzer issues and the
`allow` workaround.

## Layout

- `span-macros` holds three attribute macros for an `impl` block. Each macro
  returns the block unchanged. It also adds an item behind
  `#[cfg(target_arch = "riscv32")]` that copies the method names.
- `span-user/src/lib.rs` applies each macro to an `impl` block with three
  methods. All code in that file is active on the host except
  `Control::inactive`.

| Case | Inactive item |
| --- | --- |
| `Control` | A hand-written `#[cfg(target_arch = "riscv32")]` method |
| `AuthorSpans` | Copied method names keep their source spans |
| `CallSiteSpans` | Copied method names get `Span::call_site()` |
| `AllowInactive` | As `AuthorSpans`, plus `#[allow(rust_analyzer::inactive_code)]` |

## Check your setup

1. Open this directory in your editor, so that rust-analyzer loads this
   workspace, not the SDK workspace.
2. Wait for rust-analyzer to finish loading and expanding proc macros.
3. Open `span-user/src/lib.rs`.
4. Note which lines are faded or marked as inactive code.

`Control::inactive` should be faded. If it is not, your editor does not show
inactive code, and the other cases say nothing.

Please report:

- your editor and its version
- the rust-analyzer version (in VS Code, run **rust-analyzer: Show RA
  Version**)
- the faded lines in `AuthorSpans`, `CallSiteSpans` and `AllowInactive`

## Command-line check

The rust-analyzer CLI reports the same diagnostic without an editor:

```sh
cd experiments/macro-inactive-code
rust-analyzer diagnostics . 2>/dev/null | tr '\b' '\n' | grep -E '"inactive.code"'
```

Line and column numbers in the output start at 0.

## Results

| rust-analyzer | Control | AuthorSpans | CallSiteSpans | AllowInactive |
| --- | --- | --- | --- | --- |
| 1.98.0-nightly (f46ec52 2026-06-30), CLI | flagged | not flagged | not flagged | not flagged |
| 1.100.0-nightly (f7575a9 2026-09-24), CLI | flagged | flagged | not flagged | not flagged |

## Build

The pinned toolchain in the repository root applies here. Both targets must
build, so that `#[allow(rust_analyzer::inactive_code)]` is also checked on an
active item:

```sh
cargo build
cargo build -p span-user --target riscv32im-unknown-none-elf
```
