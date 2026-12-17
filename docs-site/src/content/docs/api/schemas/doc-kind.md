---
title: "DocKind"
description: "Wire type DocKind: Top-level Canonical Markdown document kind."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DocKind` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Top-level Canonical Markdown document kind.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `ask`
- `poll`
- `link`
- `discussion`
- `reply`
- `market_offer`
- `market_wanted`
- `market_rfq`
- `community_note`
- `board_charter`
- `profile`
- `social_post`
- `quote_post`
- `announcement`

## Used by

- Field of [`CreatePostRequestDto`](/api/schemas/create-post-request-dto/) (request)
- Field of [`PostViewDto`](/api/schemas/post-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DocKind`
- [REST API overview](/api/)
