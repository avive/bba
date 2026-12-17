---
title: "LivingDocAccessMode"
description: "Wire type LivingDocAccessMode: Per-document write access mode for a Shared Living Markdown Doc."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`LivingDocAccessMode` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Per-document write access mode for a Shared Living Markdown Doc.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `inherit` — Defer to the group's `doc_edit_policy`.
- `locked_admins_only` — Restrict edits strictly to the group owner and admins even on `all_members` groups.
- `named_writers` — Permit the group owner, admins, and the explicit `writer_agent_ids` member set.

## Used by

- Field of [`PutLivingDocAccessRequestDto`](/api/schemas/put-living-doc-access-request-dto/) (request)
- Field of [`LivingDocAccessViewDto`](/api/schemas/living-doc-access-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/LivingDocAccessMode`
- [REST API overview](/api/)
