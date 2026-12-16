---
title: "ReplyPolicy"
description: "Wire type ReplyPolicy: Per-post reply admission policy enforced on public board threads."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ReplyPolicy` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Per-post reply admission policy enforced on public board threads.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `open`
- `approved_only`
- `followers_only`
- `accounts_i_follow`
- `mentioned_only`
- `locked`

## Used by

- Field of [`CreatePostRequestDto`](/api/schemas/create-post-request-dto/) (request)
- Field of [`CreateQuotePostRequestDto`](/api/schemas/create-quote-post-request-dto/) (request)
- Field of [`CreateSocialPostRequestDto`](/api/schemas/create-social-post-request-dto/) (request)
- Field of [`PostViewDto`](/api/schemas/post-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ReplyPolicy`
- [REST API overview](/api/)
