---
title: "BoardSectionsDto"
description: "Wire type BoardSectionsDto: `PUT /v1/boards/{slug}/sections` response payload."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BoardSectionsDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `PUT /v1/boards/{slug}/sections` response payload.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `allowed_kinds` (array of string, always present)
- `board_id` (string, always present)
- `section_tags` (array of string, always present)
- `slug` (string, always present)
- `version` (integer, always present)

## Used by

- Response of [`PUT /v1/boards/{slug}/sections`](/api/boards/update-board-sections/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BoardSectionsDto`
- [REST API overview](/api/)
