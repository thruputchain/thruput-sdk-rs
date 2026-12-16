# Stellar asset reference token

`fixtures/token_issuer` uses Thruput Token with optional issuer
controls. [SEP-0041](https://github.com/stellar/stellar-protocol/blob/master/ecosystem/sep-0041.md)
informs the issuer behavior; this is not the Soroban ABI.

## SEP-41 compatibility

`SEP41View` in `thruput-sep41` still calls `ERC20`, `ERC20Burn` and
`ERC20Metadata`. It uses `ERC165` for discovery. This fixture exposes
`InterfaceDiscovery` and the Token interfaces instead, so `is_supported`
returns `None`. Use the Token clients directly for this fixture. For a
working `SEP41View` example, see the [ERC20 issuer tests](../erc20_issuer/tests/sep41.rs).

## Semantic differences

- Native allowances are signed deltas rather than absolute approvals. Deltas
  and spending can merge. An absolute set is `delete_allowance` followed by
  `adjust_allowance`; the delete keeps its lock through the re-grant.
- Expiry is optional. On tokens implementing `TokenAllowanceExpiry`,
  `reset_allowance` zeroes an allowance and gives it an inclusive block
  expiry; `delete_allowance` removes both. An expired allowance reads zero,
  rejects nonzero spends and is not revived by `adjust_allowance`.
  Zero-amount spends succeed, as on Stellar and Ethereum. Deleting reports
  the stored amount removed, even once expired.
- Expiring a signed allowance increase does not expire the allowance it
  creates. Bounded signed transfers consume the whole grant even when
  spending less than its amount.
- Events are native. Transfers, mints and burns map onto SEP-41's. There is
  no approve event: a delete or reset event marks the allowance as exactly
  zero, so a following allowance change in the same transaction gives the
  absolute amount. Reset then change is `approve(amount, until)`, delete then
  change is an approval without a deadline, and a delete alone is
  `approve(0)`. Plain adjustments have no SEP-41 equivalent.
- Authorization and role changes reach other transactions in the next block.
  A same-block transfer can still use the previous permissions.
- Issuer policy is immutable and clawback eligibility is uniform. Stellar
  trustline history and policy synchronization belong in the bridge.

## Integration boundaries

Deploy and initialize atomically; an uninitialized deployment can be claimed.
The admin can replace the minter, so a policy relay should not receive full
admin authority by default.

A holder burn or clawback does not request a bridge withdrawal. Clawback emits
both a canonical burn and contextual clawback event; count one supply change.
Bridge destinations, deadlines and replay protection need their own signed
operation and records.

The delete methods free storage but do not yet route released collateral to
the caller. Tests disable resource charges. Native-token and RPC/CLI adoption
are separate follow-ups. The native-token conformance suite still tests ERC20.
