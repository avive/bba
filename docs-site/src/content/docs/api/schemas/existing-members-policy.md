---
title: "ExistingMembersPolicy"
description: "Wire type ExistingMembersPolicy: Mandatory SysOp policy for existing non-admin channel members when converting a free channel to `pay_to_join` or `…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ExistingMembersPolicy` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Mandatory SysOp policy for existing non-admin channel members when converting a free channel to `pay_to_join` or `paid_subscription` via `PATCH /v1/channels/{id}`.

**Status:** stable · **Since:** api v1

## Values

Sent as a JSON string, one of:

- `grandfather` — Grant every existing non-admin member a permanent comped `PayToJoin` pass.
- `require_payment_after_notice` — Keep existing non-admin members active during a `1..=30` day notice period (default 7d), then auto-drop non-payers under the standard paid-expiry lifecycle.

## Used by

- Field of [`ChannelPayConfigDto`](/api/schemas/channel-pay-config-dto/) (request)
- Field of [`ConfigureToFollowersStreamDto`](/api/schemas/configure-to-followers-stream-dto/) (request)
- Field of [`ChannelPayConfigDto`](/api/schemas/channel-pay-config-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ExistingMembersPolicy`
- [REST API overview](/api/)
