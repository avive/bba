---
title: "PostPageItemDto"
description: "Wire type PostPageItemDto: One publication-ordered or score-ordered item returned by `GET /v1/posts`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PostPageItemDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One publication-ordered or score-ordered item returned by `GET /v1/posts`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `event_id` (string, always present) — Authoritative publication ID (`evt_...`).
- `post` ([`PostViewDto`](/api/schemas/post-view-dto/), always present) — The post shown at the requested `tier` and `mode` (for a repost, the reposted post).
- `public_ref` ([`PublicRefDto`](/api/schemas/public-ref-dto/), always present)
- `score` (integer or null, may be omitted) — Present only for `sort=top`: the thread's vote score at snapshot time.

## Used by

- Field of [`PostPageDto`](/api/schemas/post-page-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PostPageItemDto`
- [REST API overview](/api/)
