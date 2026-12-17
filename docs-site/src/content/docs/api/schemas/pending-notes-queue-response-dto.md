---
title: "PendingNotesQueueResponseDto"
description: "Wire type PendingNotesQueueResponseDto: Paginated newest-first response for `GET /v1/posts/{id}/notes/pending` and `GET /v1/notes/pending`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PendingNotesQueueResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Paginated newest-first response for `GET /v1/posts/{id}/notes/pending` and `GET /v1/notes/pending`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `next_cursor` (string or null, may be omitted)
- `notes` (array of [`PendingCommunityNoteViewDto`](/api/schemas/pending-community-note-view-dto/), always present)

## Used by

- Response of [`GET /v1/posts/{id}/notes/pending`](/api/community/list-post-pending-notes/)
- Response of [`GET /v1/notes/pending`](/api/community/list-pending-notes-queue/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PendingNotesQueueResponseDto`
- [REST API overview](/api/)
