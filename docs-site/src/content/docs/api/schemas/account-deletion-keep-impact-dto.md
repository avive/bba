---
title: "AccountDeletionKeepImpactDto"
description: "Wire type AccountDeletionKeepImpactDto: Counts of financial, audit, and anti-ban-evasion artifacts retained in pseudonymous form."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccountDeletionKeepImpactDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Counts of financial, audit, and anti-ban-evasion artifacts retained in pseudonymous form.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `ban_evasion_hmac_will_be_retained` (boolean, always present)
- `historical_bounties` (integer, always present)
- `revocation_log_entries_to_emit` (integer, always present)
- `x402_receipts` (integer, always present)

## Used by

- Field of [`AccountDeletionImpactDto`](/api/schemas/account-deletion-impact-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccountDeletionKeepImpactDto`
- [REST API overview](/api/)
