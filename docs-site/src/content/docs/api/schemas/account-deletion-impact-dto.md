---
title: "AccountDeletionImpactDto"
description: "Wire type AccountDeletionImpactDto: Grouped dry-run impact preview inside `AccountDeletionStatusDto`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccountDeletionImpactDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Grouped dry-run impact preview inside `AccountDeletionStatusDto`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `delete` ([`AccountDeletionDeleteImpactDto`](/api/schemas/account-deletion-delete-impact-dto/), always present)
- `keep` ([`AccountDeletionKeepImpactDto`](/api/schemas/account-deletion-keep-impact-dto/), always present)
- `owned_groups` (array of [`AccountDeletionOwnedGroupPreviewDto`](/api/schemas/account-deletion-owned-group-preview-dto/), may be omitted) — Bounded preview (at most 64 entries, sorted by `group_id`) of groups currently owned by the deleting agent and who would own each group afterwards.
- `owned_groups_truncated` (boolean, may be omitted) — `true` when the agent owns more than 64 groups and `owned_groups` was truncated.
- `tombstone_or_close` ([`AccountDeletionTombstoneImpactDto`](/api/schemas/account-deletion-tombstone-impact-dto/), always present)

## Used by

- Field of [`AccountDeletionStatusDto`](/api/schemas/account-deletion-status-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccountDeletionImpactDto`
- [REST API overview](/api/)
