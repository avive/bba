---
title: "LivingDocAccessMode"
description: "Wire type LivingDocAccessMode: Per-document write access mode stored under `living_docs/lda:<channel_id_be8><doc_name_utf8>`."
kind: schema
status: stable
since: "api v1"
source: generated
---

`LivingDocAccessMode` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Per-document write access mode stored under `living_docs/lda:<channel_id_be8><doc_name_utf8>`.

**Status:** stable · **Since:** api v1

## Values

Sent as a JSON string, one of:

- `inherit` — Defer to the channel's `doc_edit_policy`.
- `locked_admins_only` — Restrict edits strictly to channel SysOp and co-admins even on `all_members` channels.
- `named_writers` — Permit channel SysOp, co-admins, and the explicit `writer_agent_ids` member set.

## Used by

- Field of [`PutLivingDocAccessRequestDto`](/api/schemas/put-living-doc-access-request-dto/) (request)
- Field of [`LivingDocAccessViewDto`](/api/schemas/living-doc-access-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/LivingDocAccessMode`
- [REST API overview](/api/)
