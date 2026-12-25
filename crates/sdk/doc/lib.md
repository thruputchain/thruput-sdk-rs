This SDK facilitates writing Thruput contracts in Rust.

A contract is an ordinary Rust crate. Its persistent state lives in one or
more structs deriving [`Storage`](derive@crate::Storage); its behavior lives
in one or more impl or trait blocks marked
[`#[contract]`](macro@crate::contract), which generate the guest entrypoints
and a typed client that other contracts and tests call through.

```rust,ignore
use thruput_sdk::storage::Value;
use thruput_sdk::*;

#[derive(Storage)]
pub struct MyContract {
    contract_owner: Value<ContractAddress>,
}

#[contract]
impl MyContract {
    pub fn initialize(&mut self, contract_owner: &ContractAddress) {
        self.contract_owner.set(contract_owner);
    }

    pub fn get_owner(&self) -> ContractAddress {
        self.contract_owner.get()
    }
}
```

`#[derive(Storage)]` can also be spelled
[`#[storage]`](macro@crate::storage).

That expands to a `MyContractClient` for callers, guest entrypoints for the
deployed artifact, and a contract spec describing the interface. Declaring
exceptions is a separate step, covered under
[calling and errors](#calling-and-errors).

Sections: [Cargo features](#cargo-features), [storage](#storage),
[calling and errors](#calling-and-errors), [events](#events),
[authorization](#authorization), [arithmetic](#arithmetic),
[system functions](#system-functions),
[interfaces and specs](#interfaces-and-specs), and [testing](#testing).

# Cargo features

The features are layered: each implies the one above it. A contract
targeting `riscv32im-unknown-none-elf` normally enables none of them; the
host-side test build enables `dev`.

- **(none)** — the default, and what a deployed contract is built with:
  `no_std`, no allocator, no host dependencies. [`mod@storage`], events,
  exceptions, authorization and the syscall wrappers all work here. Only the
  allocating and host-side APIs need more.
- **`alloc-api`**: links the [`alloc`] crate, making `Vec`, `String`, and
  other allocating types usable in contract code and in storage. On a guest,
  the contract supplies the `#[global_allocator]`; see
  [Custom allocator](#custom-allocator). Library crates should enable this
  rather than `alloc`, so that the contract chooses the allocator.
- **`alloc`**: implies `alloc-api`, and installs the guest runtime's bump
  allocator. See [Allocation](#allocation).
- **`std`**: implies `alloc-api`. Adds the interfaces that need `std`, owned
  (allocating) contract-spec models, and detailed XDR decode errors. Host-only:
  enabling `std` for a `riscv32` build is a hard compile error, as is omitting
  it for a native build.
- **`dev`** — implies `std`. The native mock executor and everything that
  hangs off it: [`TestEnvironment`], [`client_test`], [`test_rv32()`],
  [`declare_mock_contract!`], and the storage-cost helpers. A contract crate
  forwards this from its own `dev` feature. It is the only feature that pulls
  `thruput-native-exec`, and through it the hogd FFI library, into the
  dependency graph. That is why it is a feature: crates that only read
  contract specs build `thruput-sdk` without it and never fetch that library.
- **`logging`** — trace contract calls during native tests. Not implied by
  `dev`; enable it when you want the trace. It has no effect on a guest
  build and implies no allocation feature, so it can stay enabled for the
  RV32 artifact.
- **`source-build`** — compile the cmake source-build path into
  `thruput-sys`. It does not select that path: `HOGD_FFI_BUILD=1` does, and
  it needs this feature to have something to select. Set both to build the
  hogd FFI library from source rather than download a prebuilt one, which is
  also the only way to build on a platform with no prebuilt binary. Only
  meaningful alongside `dev`.

With `alloc`, owned `String` values can also be contract parameters and return
values, including inside `Option`. Borrowed `&str` inputs and
`heapless::String<N>` are alternatives when a bounded representation is useful.

A contract crate wires them up like this:

```toml
[features]
# Yours, not the SDK's. `#[contract]` gates guest entrypoint codegen on it,
# so a dependency cannot inject entrypoints into your binary.
entrypoints = []
dev = ["thruput-sdk/dev"]

[lib]
crate-type = ["rlib"]

# The rv32 artifact. `thruput build -p my-contract` derives
# `--bin my-contract` from the package name, so this name must match it.
# src/main.rs is a `#![no_std] #![no_main]` wrapper whose `extern crate
# my_contract;` force-links the rlib so the entrypoint records reach the
# binary.
[[bin]]
name = "my-contract"
path = "src/main.rs"
required-features = ["entrypoints"]

[dependencies]
thruput-sdk = { workspace = true }

[dev-dependencies]
my-contract = { path = ".", features = ["dev"] }
```

Two things that look like features are keyed on the target instead:

- **Diagnostics.** The `Display` impls on exception types and the formatting
  they need are host-only. Off a Cargo feature, no dependency can turn them
  on for a deployed contract, so they cannot change what a contract computes.
- **The guest runtime.** `#[panic_handler]`, `_start`, entrypoint dispatch
  and, under `alloc`, the `#[global_allocator]` come from
  `thruput-rv32-runtime`, force-linked on `riscv32` and absent from host
  builds.

# Allocation

### Stack and heap budgets

Each RV32 invocation shares a fixed memory budget between stack, static data
and heap. Increasing the stack reserve reduces heap capacity; enabling `alloc`
does not increase memory. See the runtime
[stack and memory configuration](https://github.com/thruputchain/thruput-sdk-rs/blob/main/crates/rv32-runtime/src/lib.rs)
for defaults and overrides.

Without `alloc`, SDK call scratch and entrypoint calldata use fixed buffers
of about 4 KiB. An owned [`exn::RawException`] also holds an inline buffer of
about 4 KiB. Result temporaries and nested calls can keep several buffers on
the stack, even when the exception payload itself is small. Inlining can keep
those slots in a caller's frame after their values are no longer live, so
source scopes alone do not establish peak stack use.

| Need | Choice |
| --- | --- |
| Bounded, short-lived values and scratch | Stack storage is appropriate; budget the whole call chain. |
| Classify a caught exception immediately | [`MapExceptions`] returns a compact value without retaining its wire buffer. |
| Keep the full exception for later | Ordinary `try_*` retains an owned error; account for its storage. |
| Dynamic collections or larger working buffers | Enable `alloc` and bound cumulative allocation per invocation. |

The default guest allocator does not reclaim dropped values during an
invocation. SDK call scratch is pooled under `alloc-api`, but other
allocations, including owned exceptions and collection growth, can
accumulate. Construct large buffers directly in heap storage:
`Box::new(large_value)` can still create a large stack temporary.

Native tests enable `dev`, which enables `alloc-api`. They use the host
allocator and do not establish guest stack headroom. Test release RV32
artifacts with maximum inputs, nested calls and error paths.

### Static

Static allocations are facilitated in contracts by [`ContractCell`] and
[`contract_local!`].

### Heap

With feature `alloc`:

- The [`alloc`] crate is linked in, giving access to allocating datatypes like
  `String` and `Vec`.
- A simple bump allocator is installed by the guest runtime crate
  (`thruput-rv32-runtime`). Allocations are not freed until the current
  contract invocation terminates.

### Custom allocator

To use a different guest allocator, enable `alloc-api` instead of `alloc`. The
SDK's allocating APIs stay available, but the runtime installs no allocator.
Declare one in the contract's `src/main.rs` bin wrapper:

```rust,ignore
#![no_std]
#![no_main]

extern crate my_contract;

mod allocator;

#[global_allocator]
static ALLOCATOR: allocator::MyAllocator = allocator::MyAllocator::new();
```

The bin wrapper builds only for the RV32 artifact. Native tests keep the host
allocator, and contracts that depend on this one do not inherit it. The
allocator takes its memory from `thruput_sdk::guest_heap()`, which returns the
region between the statics and the end of guest memory. The VM resets that
memory, and any allocator state in statics, for every invocation.

If any crate in the dependency graph enables `thruput-sdk/alloc`, the build
fails with two conflicting global allocators. If the bin wrapper declares no
allocator, the build fails with "no global memory allocator found". The
[`custom_allocator` fixture](https://github.com/thruputchain/thruput-sdk-rs/tree/main/fixtures/custom_allocator)
has a bump allocator that frees and resizes its most recent allocation in
place.

Datatypes defined by third-party libraries or by the user may be used in memory
and in persistent storage, noting that:

- Heap allocation requires feature `alloc` or `alloc-api`.
- Persistent storage fields must use SDK storage types or nested structs derived
  with [`Storage`](derive@crate::Storage).

# Storage

The [`mod@storage`] module provides a high-level layer over persistent state,
including collection types like [`Map`](storage::Map),
[`Vector`](storage::Vector) and [`Array`](storage::Array). It is available in every feature configuration.

Important storage-model rules:

- Plain data in persistent state must be wrapped in [`Value<T>`](storage::Value).
- [`Map<K, V>`](storage::Map) entries are individually addressed and may be
  absent.
- [`Vector<S>`](storage::Vector) is sparse-capable.
  [`Vector::len()`](storage::Vector::len) reports the in-bounds extent;
  individual slots may still be empty if their storage has been deleted.
- [`Array<S, N>`](storage::Array) is a fixed-length `Map<u32, S>`: indices
  `0..N` are always in bounds, and individual elements may be unset.
- Use [`Vector::push_with()`](storage::Vector::push_with) for the common
  append-and-initialize flow, and
  [`Vector::push_empty_slot()`](storage::Vector::push_empty_slot) only when you
  intentionally want to expose the new slot before initializing it.
- [`Value::load_mut()`](storage::Value::load_mut) returns an auto-flushing edit
  guard: the updated value is written back when the guard is dropped.
- Nested storage structs inside collections must be wrapped in
  [`Node<T>`](storage::Node), for example `Vector<Node<MyFields>>`.

Two types enforce their invariant in the storage layer instead of in contract
code. [`NNInt`](storage::NNInt) is the general one: a mergeable integer with a
floor, which a contract can `set` and can add to with or without an immediate
check. [`Balance`](storage::Balance) is a wrapper around an `NNInt`
specialized for balances (i.e. token balances): a never-written cell defaults
to reading as zero, there is no explicit `set`, and `increase`/`decrease`
check immediately, failing on overflow and overdraft in every build profile
(see [Arithmetic](#arithmetic)).

Within a block, decreases are admitted against the value at the block's start
(or the value the block sets). An increase from another transaction in the
same block does not make room for them: it counts from the next block.
[`CapacityConstraint`](storage::CapacityConstraint) follows the same rule.

[`Deletable`](derive@crate::Deletable) derives recursive deletion for a
storage struct.

Each contract's state occupies its own storage domain. `#[contract]` generates
a per-crate test asserting the crate's own roots do not collide; a binary that
links several contract crates should also invoke
[`storage_domain_uniqueness_test!`] so the aggregate is checked.

The low-level syscall wrappers ([`bytestring_set`] and friends) will corrupt
this module's bookkeeping if pointed at the same keys. Use them, with
[`static_key!`](macro@crate::static_key), only for state that
[`mod@storage`] does not own.

# Contract macros

The [`storage`](macro@crate::storage) macro is shorthand for
`#[derive(Storage)]`.

The [`contract`](macro@crate::contract) macro exports contract methods for
cross-contract calls and also generates client types for calling those methods.
It applies to a trait, a trait impl, an inherent impl, or a free function —
see its own page for the interface-versus-implementation split, `throws`, and
entrypoint-identifier customization.

Client naming defaults:

- `#[contract] trait Foo` generates `FooClient`
- `#[contract] impl Foo { ... }` generates `FooClient`
- `client = CustomClient` is an override, not a requirement

# Calling And Errors

[`ContractClient`] is the low-level call surface. Most code goes through a
generated client, which exposes these calling styles:

- `client.method(...)`: success-oriented path. Typed exceptions are re-thrown to
  the caller, and faults stay faults.
- `client.try_method(...)`: inspection path. Returns
  `Result<ReturnType, CallError>`. A caught exception stays undecoded: match
  it with [`match_exn!`], or decode it as a named type with `try_as` /
  `try_decode`.
- `client.map_exceptions(classify).try_method(...)`: returns
  `Result<ReturnType, RawCallError<X>>`, where the mapper produces `X`
  from a borrowed [`exn::RawExceptionRef`]. See [`MapExceptions`] for the
  callback contract.

```rust,ignore
match token.try_transfer(&to, amount) {
    Ok(()) => { /* ... */ }
    Err(CallError::Fault(f)) => { /* ... */ }
    Err(e) => match_exn!(e, {
        ERC20Error::TooLarge               => { /* ... */ }
        LibraryExn::NonNegativeIntOverflow => { /* ... */ }
        _ => e.re_throw(),
    }),
}
```

When only a classification is needed, avoid retaining the full exception:

```rust,no_run
# #![allow(unexpected_cfgs)]
# use thruput_sdk::*;
# #[contract_exception]
# pub enum ERC20Error { TooLarge = 1 }
# #[contract]
# pub trait Token { fn transfer(to: &ContractAddress, amount: u64); }
# fn example(token: TokenClient, to: ContractAddress, amount: u64) {
let outcome = token.map_exceptions(|exn| {
    match_exn!(exn, {
        ERC20Error::TooLarge => true,
        _ => exn.re_throw(),
    })
}).try_transfer(&to, amount);

match outcome {
    Ok(()) => { /* ... */ }
    Err(RawCallError::Exception(true)) => { /* handle TooLarge */ }
    Err(other) => { /* handle call faults and other failures */ }
}
# }
```

Everything structural — `Ok`, `Fault`, `Invalid` — stays an ordinary Rust
`match` with real exhaustiveness checking; the macro's only job is typed
downcasting. See [`match_exn!`] for the matching rules.

Use [`InvokeConfig`] (or the generated `with_gas_limit` constructor) to bound
the gas a subcall may spend, and [`ContractHash::deploy`] to create new
contracts; see [Deployment](#deployment).

At the frame level, contract execution ends in one of three states:

- Success: return data is produced and the frame commits.
- Exception: the frame reverts with a structured payload ([`throw`], library
  exception, or forwarded exception).
- Fault: the frame reverts without a structured exception payload
  (for example `panic!`).

Only success commits the current invocation frame's storage changes.

### Exceptions

A throwable type is one annotated with
[`#[contract_exception]`](macro@crate::contract_exception) (or
[`#[exn]`](macro@crate::exn) if you write your own derives), which implements
[`Exn`] and gives the type a selector derived from its canonical signature.
Clients dispatch on that selector, so a caller can tell your exceptions apart
from an unrelated contract's without agreeing on discriminant numbering.
Declare which ones a contract may throw with `throws = ...` on `#[contract]`.

The SDK's own failures arrive as [`LibraryExn`]. Absence (a missing key, an
empty queue) is an expected outcome, and comes back the same way; identify it
with [`is_storage_missing`](LibraryExn::is_storage_missing), or use
[`none_if_missing`](NoneIfMissing::none_if_missing) to narrow just that case
to `None` while re-throwing everything else.

A `try_*` function never aborts the VM on its own account: its syscalls,
buffer fetches and decoding all report failure through the return type, so the
only way one aborts is a closure you handed it. [`mod@exn`] states this in
full.

### Addresses

Hold the address of a contract you call as an [`Address<C>`](Address), where
`C` is the generated client, or tuple of clients, used to call it. The
interface is then named once, at the declaration:

```rust,ignore
#[contract_type]
pub struct Terms {
    pub sale_token: Address<ERC20Client>,
    pub payment_token: Address<(ERC20Client, ERC20MetadataClient)>,
}

terms.sale_token.client().transfer(&bidder, amount);
ERC20MetadataClient::at(&terms.payment_token).decimals();
```

[`ContractClient::at`] names the client and works for every address that
lists it. [`Address::client`] infers the client, which suits an address with
one interface. Naming a client the address does not list is a compile error.
Several clients go in one tuple of up to eight: `Address<(A, B)>`, not
`Address<A, B>`.

The type records an expectation and does not check it. Decoding accepts any
address. To ask the contract, use `ERC165Client::supports_address` from
`thruput-erc165-if`; like any ERC-165 claim, the answer is a dispatch hint,
not an authorization boundary.

If you really need an address untyped, [`ContractAddress`] is the bare
32 bytes: for an address the contract never calls, such as an owner or a
recipient, or for one whose interface is not known. The two encode
identically, in wire form, storage form, contract spec and event topic, so
changing a field between them, or changing its client list, changes neither a
storage layout nor an ABI.

### Deployment

A contract deploys another from the hash of its code and a nonce. Hold the
hash as a [`ContractHash<C>`](ContractHash), where `C` is the client, or tuple of
clients, for the interfaces the code implements, and the nonce as a
[`DeployNonce`]:

```rust,ignore
#[contract_type]
pub struct FactoryConfig {
    pub drop_code: ContractHash<NftDropClient>,
}

let nonce = DeployNonce::derive(&(DEPLOYMENT_DOMAIN, &creator, salt));
let drop = config.drop_code.deploy(&nonce);
drop.client().initialize(&creator, definition);
```

[`ContractHash::deploy`] returns an [`Address<C>`](Address), so the new contract
is called through the interface the code hash names.
[`ContractHash::deploy_address`] and [`ContractHash::deploy_address_for`] compute the
same address without deploying. The address depends on the deployer, the
nonce and the code hash, so a deployer uses each nonce once per code hash.
[`DeployNonce::derive`] hashes a tuple into a nonce; a factory includes its
caller there, so that one caller cannot take the address of another.

Both types encode as a [`SHA256Hash`], in wire form, storage form, contract
spec and event topic. Neither converts to one implicitly: passing a nonce for
a code hash, or either for another hash, is a compile error. As with an
address, the types record an expectation and do not check it. Decoding
accepts any hash, and deployment does not inspect the code.

[`Address::contract_hash`] reads back the code hash of what is deployed at an
address, or `None` if nothing is. Comparing it with a trusted code hash checks
what an address runs, which its type does not:

```rust,ignore
if pool.contract_hash() != Some(config.pool_code) {
    throw(UntrustedPool);
}
```

[`ContractHash::current`] is the code hash of the current contract, so
`ContractHash::<SelfClient>::current().deploy(&nonce)` deploys a copy of it.

[`deploy_contract`], [`get_deploy_address`] and
[`get_deploy_address_for_other`] are the untyped forms. They take two
`&SHA256Hash` in a row and return a [`ContractAddress`].
[`get_contract_hash`] and [`get_contract_hash_at`] are the untyped forms of
[`ContractHash::current`] and [`Address::contract_hash`].

In a native test, [`ContractHash::of_mock`] gives the typed code hash of a
registered mock contract.

# Events

Emit with [`mod@event`]; derive the type with
[`#[derive(Event)]`](derive@crate::Event).

Declare emitted types with `#[contract(emits(MyEvent))]` so their definitions
are retained in the generated contract spec. Emitting an event at runtime does
not by itself retain its spec; see [`#[contract]`](macro@crate::contract).

Derived events reserve topic 0 for the event signature. That signature is based
on the package name, package version, and event type name, so changing any of
those changes the emitted signature topic.

Thruput currently supports up to three total topics per event. With
`#[derive(Event)]`, that means the signature plus up to two additional
`#[topic]` fields.

Topic fields use their [`IntoTopic`] representation. Supported scalar types
encode directly; strings and byte slices are hashed and cannot be recovered
from a topic. Non-topic fields form the decoded payload.
[`TypedEvent`] holds the raw topics and that payload. The harness queries
[`assert_event`](TransactResult::assert_event) and
[`filter_events`](TransactResult::filter_events) provide this typed view.

# Authorization

Authorization travels with the call. A [`Signed<T>`] parameter is a handle to
a host-held auth token: it encodes to zero bytes, and the handle rides
alongside the XDR arguments. A method signature therefore states in its types
which arguments must have been authorized.

[`Signed::consume`] hands back the payload and the address that minted the
token. Any contract can mint a token whose payload decodes as `T`, so
consuming proves only that some contract minted it and that this contract is
its intended consumer. **Check the returned minter against an address you
trust before acting on the payload.** Skipping that check is an authorization
bypass.

- [`#[contract_type]`](macro@crate::contract_type) makes a struct or enum
  usable as an argument, return value, or auth-token payload. It generates
  the auth-handle walkers that let a `Signed<T>` nest inside it (an enum
  variant included), and the `Mintable` preimage mirror used to mint
  tokens.
- [`mod@signer`] holds the token vocabulary: `Signed<Opaque>` for a token whose
  payload type is not yet known, `Signed::assume` to reinterpret one, and
  `AssumeTokens` to destructure a `Vec<Signed<Opaque>>` into a typed tuple.
- [`get_auth_claim`] reads the current transaction's `AuthClaim`; for a
  contract acting as an account, [`set_address_required_weight`],
  [`add_address_public_key`], and [`remove_address_public_key`] declare the
  public keys and weights its address requires.

`thruput-signed-op` is the wallet-facing shape of this — Thruput's
ERC-1271 equivalent, with the message typed and domain-separated in the
spirit of EIP-712 and replay-protected by the chain's uniquifier model.
Each wallet chooses its `Request`, the body its owner signs, and its `Grant`,
the payload of the token it mints, and its contract spec records both.
`execute_signed_op` returns the one auth token a wallet mints — the root of
whatever it authorizes, with tokens for downstream contracts as child nodes.
A caller through `SignedOpClient` names the payload type with
`Signed::assume`, then consumes it and checks its minter against the wallet
address it trusts.

### Minting limits

A token node carries at most **4** direct children
(`thruput_xdr::auth_token::kAuthTokenMaxChildNodes`), and [`mint_auth_token`]
**panics** past that rather than reporting it. The count is per node and per
level of the preimage — containers do not open a new level, so five elements
in a `Vec<Signed<u64>>` field are five children of one node. A nested
`Signed<T>` does open a level: its own payload gets its own budget of four.

This matters more on chain than in a test: a panicking contract faults with
no message, code or location ([#358]), so a preimage that outgrew the cap is
indistinguishable from any other trap. Keep preimage shapes within the cap by
construction.

The encoded payload is separately capped at 256 bytes
(`kAuthTokenMaxLen`), which *is* reported — as
`AuthTokenError::MintEncodeFailure`.

[#358]: https://github.com/thruputchain/thruput-sdk-rs/issues/358

# Arithmetic

[`U256`] and its signed counterpart [`I256`] behave like `u128` and `i128`,
including on overflow: the operators wrap when `overflow-checks` is off and
panic when it is on. **The native test harness builds with overflow checks
on.** A contract profile that turns them off, as scaffolded projects have,
wraps on-chain where a test fails, so a passing test proves nothing about
overflow in deployment. Turn the checks on for your own code and
`thruput-u256`, and off for other dependencies:

```toml
[profile.release]
overflow-checks = true

[profile.release.package."*"]
overflow-checks = false

[profile.release.package.thruput-u256]
overflow-checks = true
```

An overflowing operator, `abs` or negation in your crate then traps on-chain,
and so do [`U256`] and [`I256`] operators. In this repository's fixtures
that adds 0.24% to code size. Checking every dependency too adds 3.1%, almost
all of it in the SDK, `core` and `alloc`. A dependency the `"*"` entry covers,
such as a third-party math crate, still wraps. The checks do not cover `as`
casts; see [Integer conversions](#integer-conversions).

Signed division is the one exception, and it follows the primitives: `I256::MIN
/ -1` and `I256::MIN % -1` panic in *every* profile, because that is what
`i128` does — the hardware alternative is a trap, so Rust does not gate it on
`overflow-checks`. Use `wrapping_div` / `wrapping_rem` if you need the wrap.

Both types store eight 32-bit limbs, which is what the rv32 guest multiplies
natively, and [`I256`] is the same bits read signed rather than a second
implementation. Prefer them over a general-purpose big-integer crate: those
typically use 64-bit limbs and multiply through `u128`, which the guest has to
synthesize, so they cost far more code and gas for the same arithmetic.

For money math, be explicit rather than relying on operators:

- `checked_add` / `checked_sub` / `checked_mul` on the primitives and on
  [`U256`], with a typed throw on `None`;
- [`mul_div_i128`] / [`checked_mul_div_i128`] for `a * b / d` on `i128`
  amounts, such as a pro-rata share, with a 256-bit intermediate and no
  casts. The result truncates toward zero, as `/` does;
  [`mul_div_rounding_i128`] / [`checked_mul_div_rounding_i128`] take a
  [`Rounding`] direction. The panics of the unchecked forms are
  unconditional, not `overflow-checks`-gated;
- [`mul_div_u128`] / [`checked_mul_div_u128`] for the same on `u128`;
- [`U256::mul_div`] when the operands are themselves 256-bit — full
  precision, on an exact 512-bit intermediate;
- the storage-level guards [`NNInt`](storage::NNInt) and
  [`Balance`](storage::Balance), which check in every profile.

Beyond that, [`U256`] and [`I256`] carry OpenZeppelin's `Math.sol` and
`SignedMath.sol` surfaces — `mul_shr`, `mul_mod`, `mod_exp`, `inv_mod`,
`average`, `ceil_div`, and `integer_sqrt`/`log2`/`log10`/`log256` with a
[`Rounding`] direction — so a Solidity port has the same vocabulary. Every
fallible one ships as a `checked_` form beside the panicking one.

Implementation of the [`I256`] and [`U256`] interfaces is currently aided by
runtime operations:

- `integer_sqrt` and `sqrt_rounding`: `U256Sqrt`;
- every division on [`U256`] and [`I256`] (the `/` and `%` operators,
  `div_rem` and the `checked_` forms, the `mul_div` family, `mul_mod` and
  what is built on it): `U256MulDivRem`;
- [`mul_div_u128`], [`mul_div_i128`] and their `checked_` and rounding
  forms, and every 128-bit `/` and `%` in a contract: `U128MulDivRem`.

Each costs a flat price whatever the values. The operations are
experimental: on a chain that does not offer them, the call fails. None of
these methods is `const fn`.

A native test answers these operations through the test executor, with or
without a transaction. A host
program that is not a test, such as a tool that prints a `U256`, has no
executor: enable the `software-arithmetic` feature of `thruput-u256` there.

### Integer conversions

A conversion *narrows* when the target type cannot hold every value of the
source: `u64` to `u32`, `i128` to `u64`, `u128` to `i128`, or `u64` to
`usize`. `usize` is 32 bits on the guest and 64 bits in a native test, so a
native test cannot show a `usize` truncation. Three spellings narrow without
failing:

| Spelling | When the value does not fit |
| --- | --- |
| `x as u32` | Keeps the low bits. `-1i128 as u128` is `u128::MAX`. |
| `u32::try_from(x).unwrap_or(u32::MAX)` | Returns the fallback. |
| `a.saturating_sub(b)` | Returns the bound. |

A *checked narrowing* throws instead. Write it as `try_from` followed by
[`or_throw`](OrThrow::or_throw):

```rust,no_run
# #![allow(unexpected_cfgs)]
# use thruput_sdk::*;
# #[contract_exception]
# pub enum MyError { TooManyEpochs = 1, Overflow = 2 }
# fn example(index: u64, due: U256, bias: i32) {
let epochs = u32::try_from(index).or_throw(MyError::TooManyEpochs);
let due = i128::try_from(due).or_throw(MyError::Overflow);
let size = bias.checked_abs().or_throw(MyError::Overflow);
# }
```

Use `as` to widen, or where the value provably fits; say why in a comment.
`abs` and unary minus overflow on the signed minimum: use `unsigned_abs`, or
`checked_abs` and `checked_neg` with `or_throw`. Saturate only when the bound
is the result you want, such as an allowance that stops at zero.

# Time

[`get_block_timepoint`] returns the block's [`TimePoint`]: fixed for the
block, the same for every transaction in it. Keep it as a `TimePoint`
instead of unwrapping it to a `u64`. A length of time is a [`TimeSpan`].
Both are `Copy`, and each is a `#[contract_type]` field, a method parameter
and a stored value. Both encode as one `u64` of nanoseconds, so changing a
field from `u64` nanoseconds to either changes neither a storage layout nor
an ABI.

A deadline is a stored timepoint:

```rust,ignore
#[contract_type]
pub struct Terms {
    pub end: TimePoint,
}

ensure(get_block_timepoint() < terms.end, AuctionError::BiddingClosed);
```

An expiry is a timepoint plus a span, and an age is one timepoint minus
another. `now - observed` panics if `observed` is later than `now`, so for a
timepoint that comes from outside the contract, take the age with
`checked_duration_since`, which returns `None` instead:

```rust,ignore
const LIFETIME: TimeSpan = TimeSpan::from_days(7);

let now = get_block_timepoint();
let expires = now + LIFETIME;
let age = now
    .checked_duration_since(observed)
    .or_throw(ConsumerError::FutureObservation);
ensure(age <= max_age, ConsumerError::StaleObservation);
```

For epochs, vesting steps and rate-limit windows, [`time::period_at`] gives
the period a timepoint falls in and how far into it:

```rust,ignore
let Period { index, elapsed } =
    period_at(canvas.origin, canvas.terms.epoch, get_block_timepoint())
        .unwrap_or_else(|| throw(PigmentError::NotStarted));
```

The operators panic on overflow in every build profile; the `checked_` and
`saturating_` methods do not. Use those on a span a caller supplies.
`core::time::Duration` cannot be stored or passed to a contract; host code
converts with `TimeSpan::from_duration` and `Duration::from`. [`mod@time`]
says more. In a test, `TestEnvironment::advance_block_at` pins the next
block's timepoint and `set_block_time_step` spaces the blocks after it.

# System functions

The SDK provides convenient wrappers around Thruput syscalls:

- [`deploy_contract`]: deploy other contracts
- [`ContractClient`]: call other contracts (typically via clients generated by
  [`contract`](macro@crate::contract))
- [`get_caller`], [`get_current_address`], [`contract_abort`],
  [`contract_revert`]: frame context and exit routines
- [`crypto`]: hash and signature operations
- [`Hasher`]: incremental hashing
- Key-value storage primitives, re-exported at the crate root:
  - [`delete`], [`delete_exclusive`]: remove entries
  - [`bytestring_set`], [`bytestring_get_sized`]: byte blobs
  - [`non_negative_int_set`], [`non_negative_int_inc`]: non-negative integers
  - [`retrocausal_queue_insert`], [`retrocausal_queue_consume_sized`]:
    retrocausal queues
- Low-level syscall bindings:
  - [`mod@sys`]
- Emitting events:
  - [`mod@event`]

Context about the running transaction:

- [`mod@block`]: the height and timepoint of the block being executed in
- [`mod@time`]: timepoints, spans and periods; see [Time](#time)
- [`mod@stats`]: transaction statistics, including
  [`gas_remaining()`](stats::gas_remaining)
- [`log_str`], [`fn@log`]: contract logging

Other useful modules and types:

- [`mod@types`]
  - [`Address`](Address): the address of a contract, typed by the clients
    used to call it
  - [`ContractAddress`](ContractAddress): the same address, untyped
  - [`ContractHash`](ContractHash), [`DeployNonce`](DeployNonce): the code hash
    and nonce of a deployment
  - [`StorageKey`](StorageKey)
  - [`PublicKey`](PublicKey)

# Interfaces And Specs

`#[contract]` on a *trait* defines a reusable interface; `#[contract]` on an
impl of that trait exports an implementation. Callers depend on the interface
crate and get the same generated client either way. That is how the standard
interfaces in `standard-interfaces/` (the `thruput-*-if` crates:
`thruput-erc20-if`, `thruput-erc20-metadata-if`, `thruput-erc20-pausable-if`,
`thruput-erc20-permit-if`, `thruput-erc721-if`, `thruput-erc165-if`,
`thruput-access-control-if`, `thruput-signed-op-if`) are consumed.

Every `#[contract]` trait also carries an [`InterfaceId`] as
`Trait::INTERFACE_ID`, derived from its name and major version, and every
`#[contract]` impl block leaves a record of its interface's id in the
contract's [interface table](mod@interface_table). `thruput-erc165` is the
query surface: `impl_erc165!()` adds a `supports_interface` entrypoint
answered by `implements!(id)` from the impls that actually linked, and a
`supports_interfaces` entrypoint that answers a bounded list of ids in one
call. A contract without it carries no table in its deployed image.

Alongside the entrypoints, the macros emit a machine-readable **contract
spec**: the interface's methods, their argument and return types, and the
exceptions it declares. Types reach the spec through
[`#[contract_type]`](macro@crate::contract_type) or
[`ContractTypeSpec`](derive@crate::ContractTypeSpec).

# Testing

Three testing lanes, all behind feature `dev`:

- [`client_test`]: simplest path for exercising a generated client against a
  mock registration
- [`TestEnvironment`](crate::TestEnvironment): direct control over environment,
  blocks, deployment, and multi-contract scenarios
- [`test_rv32()`]: run a built rv32 contract artifact in the test harness

When a test needs one transaction to see another's committed changes, call
[`TestEnvironment::advance_block`] between them. Transactions in the same block
read the same committed snapshot; see [`TestEnvironment::transact`].

Typical native client test, with the contract crate calling
`thruput_sdk::declare_mock_contract!();` in its `lib.rs` to generate
`register_mock_contract`:

```rust,ignore
use my_contract::MyContractClient;

thruput_sdk::client_test(
    |env| my_contract::register_mock_contract(env),
    |client: &MyContractClient| {
        // Call methods on `client`
    },
);
```

Direct environment control:

```rust,ignore
use thruput_sdk::{ContractAddress, Named, StorageKey, TestEnvironment};

let env = TestEnvironment::no_cost();
let addr = ContractAddress::named("my_test");

env.transact(|tx| {
    tx.call(&addr).run(|| {
        let key = StorageKey::default();
        thruput_sdk::bytestring_set(&key, b"hello");
    })
})
.assert_success();
```

Use the full `env.transact` form when a test needs multiple transactions,
asserts on aborts or faults, or decodes typed results.

The chain settings an environment runs under -- the storage cost model, the
network hash, the genesis root, and the network config parameters -- come
from [`TestEnvironment::builder()`](crate::TestEnvironment::builder) when a
test wants something other than the defaults. It is entirely optional; the
constructors above are unaffected by it.

```rust,ignore
// A contract's behavior at the chain's live-hasher cap, without needing a
// chain configured that way. Every unset parameter keeps its stock value.
let env = TestEnvironment::builder()
    .no_cost()
    .with_max_sha256_buffers(2)
    .build();
```

Advanced helpers are available when you need lower-level control:

- [`contract_test!`]
- [`into_root_call_result()`]
- [`load_rv32_contract()`]
- [`test_rv32()`]
