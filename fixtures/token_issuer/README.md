# Token issuer reference

Thruput Token with optional issuer controls in `thruput-token-controls-if`.
Deploy and initialize atomically with `IssuerInitClient::initialize`: its caller
becomes admin, and the supplied address becomes minter. See the
[Stellar integration notes](stellar-integration.md) for policy and
bridge boundaries. `SEP41View` still requires the ERC interfaces and cannot
call this fixture.

Run from `fixtures/`:

```sh
cargo test -p token_issuer --locked
thruput build -p token_issuer -- --locked -Zbuild-std=core,alloc
ISSUER_TOKEN_RV32_ARTIFACT="$PWD/../target/thruput/token_issuer.rv32a" \
TOKEN_PERMIT_RV32_ARTIFACT="$PWD/../target/thruput/token_issuer.rv32a" \
  cargo test -p token_issuer --locked
```

Both artifact variables are needed: the policy and shared permit suites select
their guests separately. Tests disable resource charges; wallets run natively.

To export events for CLI tests, set `ISSUER_TOKEN_CLI_EVENTS_OUT=/tmp/events.json`
and run `cargo test -p token_issuer --locked export_cli_event_fixture -- --ignored`.
Add `ISSUER_TOKEN_RV32_ARTIFACT` to export guest events.
