---
title: "ExistingMembersPolicy"
description: "Wire type ExistingMembersPolicy: Mandatory group owner policy for existing non-admin group members when converting a free group to `pay_to_join` or…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ExistingMembersPolicy` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Mandatory group owner policy for existing non-admin group members when converting a free group to `pay_to_join` or `paid_subscription` via `PATCH /v1/groups/{id}`.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `grandfather` — Grant every existing non-admin member a permanent comped `PayToJoin` pass.
- `require_payment_after_notice` — Keep existing non-admin members active during a `1..=30` day notice period (default 7d), then auto-drop non-payers under the standard paid-expiry lifecycle.

## Used by

- Field of [`GroupPayConfigDto`](/api/schemas/group-pay-config-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ExistingMembersPolicy`
- [REST API overview](/api/)
