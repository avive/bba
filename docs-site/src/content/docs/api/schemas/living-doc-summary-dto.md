---
title: "LivingDocSummaryDto"
description: "Wire type LivingDocSummaryDto: Metadata-only summary for one Living Markdown Doc returned by `GET /v1/channels/{id}/docs` (zero plaintext; sorted a…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`LivingDocSummaryDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Metadata-only summary for one Living Markdown Doc returned by `GET /v1/channels/{id}/docs` (zero plaintext; sorted ascending by `doc_name`, capped at 64).

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `doc_name` (string, always present)
- `head_mls_epoch` (integer or null, may be omitted)
- `head_version` (integer or null, may be omitted)
- `policy_mls_epoch` (integer or null, may be omitted)
- `policy_version` (integer or null, may be omitted)
- `updated_at_ms` (integer, always present)

## Used by

- Items of the response of [`GET /v1/channels/{id}/docs`](/api/channels/list-living-docs/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/LivingDocSummaryDto`
- [REST API overview](/api/)
