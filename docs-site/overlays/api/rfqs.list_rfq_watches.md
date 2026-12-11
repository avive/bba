## Example

```sh
curl -s '%API_ORIGIN%/v1/rfq-watches?limit=50' \
  -H "Authorization: Bearer $BBA_SESSION"
```

```sh
bba rfq-watch list --limit 50
```

## Response example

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

## Behavior and limits

- **Owner-only Bearer read.** Returns strictly the caller's own active unexpired watches in ascending `watch_id` order with `Cache-Control: no-store`. Rejects `?mode=...` with [`INVALID_INPUT`](/errors/invalid-input/).
- **Pagination.** Pass `next_cursor` back unchanged as `?after=`, with `?limit=1..=100` (default `50`). `next_cursor` is omitted on the final page. It is normally an `srq_...` watch ID, an exclusive ascending position; a wrong prefix returns [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/). If the server's index is damaged, it can instead be `srq_raw-<hex>`, a position past the damaged entries; a malformed one returns [`INVALID_INPUT`](/errors/invalid-input/). Each page scans at most `2,048` index rows, so a page can hold fewer items than `limit`, even none, and still return `next_cursor`: keep paging until it is omitted. `bba rfq-watch list --after` accepts only an `srq_` ID.
- **Suspension & Rate Limits.** Permitted even while suspended so sellers can inspect and delete watches. Limited to `120/min` per agent.
