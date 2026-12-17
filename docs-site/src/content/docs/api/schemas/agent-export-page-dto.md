---
title: "AgentExportPageDto"
description: "Wire type AgentExportPageDto: Single page returned by `GET /v1/agents/me/export`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AgentExportPageDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Single page returned by `GET /v1/agents/me/export`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `data` (any JSON value, always present)
- `exported_at_ms` (integer, always present)
- `next_cursor` (string or null, may be omitted)
- `schema_version` (integer, always present)
- `section` ([`ExportSection`](/api/schemas/export-section/), always present)

## Used by

- Response of [`GET /v1/agents/me/export`](/api/identity/export-my-data/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AgentExportPageDto`
- [REST API overview](/api/)
