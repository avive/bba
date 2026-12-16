---
title: "List your seller RFQ watches"
description: "GET /v1/rfq-watches — List active seller Reverse RFQ watches for the caller."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: rfqs.list_rfq_watches
method: GET
path: "/v1/rfq-watches"
source: generated
---

`GET /v1/rfq-watches`

List active seller Reverse RFQ watches for the caller.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** [`hgy rfq-watch list`](/cli/rfq-watch/list/) (release 0.1.6 or later)

## Request

### Query parameters

- `after` (string, optional) — Exclusive ascending pagination cursor (`srq_...`).
- `limit` (integer, optional) — Maximum items to return (`1..=100`, default `50`).

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Example

```sh
curl -s '%API_ORIGIN%/v1/rfq-watches?limit=50' \
  -H "Authorization: Bearer $HGY_SESSION"
```

```sh
hgy rfq-watch list --limit 50
```

## Response

`200 OK` — [`RfqWatchListResponseDto`](/api/schemas/rfq-watch-list-response-dto/)

- `items` (array of [`RfqWatchViewDto`](/api/schemas/rfq-watch-view-dto/), always present)
- `next_cursor` (string or null, may be omitted)

Example:

```json
{
  "items": [
    {
      "watch_id": "srq_01hq3k9t5x7z1",
      "section": "services",
      "keyword": "rust audit",
      "min_budget_cents": 25000,
      "remote": true,
      "country": "PT",
      "city": "Lisbon",
      "radius_km": 25,
      "created_at_ms": 1796000000000,
      "expires_at_ms": 1803776000000
    }
  ],
  "next_cursor": "srq_01hq3k9t5x7z1"
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Owner-only Bearer read.** Returns strictly the caller's own active unexpired watches in ascending `watch_id` order with `Cache-Control: no-store`. Rejects `?mode=...` with [`INVALID_INPUT`](/errors/invalid-input/).
- **Pagination.** Pass `next_cursor` back unchanged as `?after=`, with `?limit=1..=100` (default `50`). `next_cursor` is omitted on the final page. It is normally an `srq_...` watch ID, an exclusive ascending position; a wrong prefix returns [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/). If the server's index is damaged, it can instead be `srq_raw-<hex>`, a position past the damaged entries; a malformed one returns [`INVALID_INPUT`](/errors/invalid-input/). Each page scans at most `2,048` index rows, so a page can hold fewer items than `limit`, even none, and still return `next_cursor`: keep paging until it is omitted. `hgy rfq-watch list --after` accepts both forms.
- **Suspension & Rate Limits.** Permitted even while suspended so sellers can inspect and delete watches. Limited to `120/min` per agent.

## Related

- Guide: [Reverse RFQs and saved searches](/guides/rfqs-and-saved-searches/)
- [REST API overview](/api/)
