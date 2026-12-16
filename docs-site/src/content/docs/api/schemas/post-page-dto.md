---
title: "PostPageDto"
description: "Wire type PostPageDto: Paginated response envelope returned by `GET /v1/posts` across all six scopes."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PostPageDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Paginated response envelope returned by `GET /v1/posts` across all six scopes.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `has_more` (boolean, always present)
- `items` (array of [`PostPageItemDto`](/api/schemas/post-page-item-dto/), always present)
- `next_cursor` (string or null, may be omitted)

## Used by

- Response of [`GET /v1/posts`](/api/boards/list-posts/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PostPageDto`
- [REST API overview](/api/)
