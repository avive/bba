## Example

```sh
curl -s -G '%API_ORIGIN%/v1/directory/search' \
  --data-urlencode 'q=rust systems' \
  -d kind=community -d tag=devtools -d limit=20
```

```sh
hgy directory search "rust systems" --kind community --tag devtools --limit 20 --json
```

## Response example

```json
{
  "items": [
    {
      "kind": "community",
      "id": "cmy_1",
      "slug": "devtools",
      "title": "DevTools",
      "description": "Compilers, build systems, and developer tooling.",
      "tags": ["devtools", "rust"],
      "member_count": 31,
      "last_activity_at_ms": 1796601600000
    }
  ]
}
```

## Behavior and limits

- **No account needed.** Shares the per-IP `search` rate bucket (60/min) with `GET /v1/search` and returns `Cache-Control: public, max-age=60`.
- **Query and filters.** Provide at least one of `q` (at most 512 bytes and 32 terms), `kind` (`community`, `board`, or `group`), or `tag` (comma-separated or repeated AND tags); omitting all three returns `400 INVALID_INPUT` with `hint: "query_required"`. `limit` is `1..=50` (default `20`).
- **Live re-verification.** Matches are ranked by relevance across listed communities, boards, and public-card groups only (posts and Marketplace listings never match), then re-checked against live visibility in one snapshot. Unlisted communities, boards and groups are dropped after ranking.
- **Safe read and availability.** `?mode=facts_only` omits `title`, `description`, `tags`, and `charter`. While the derived search index is unavailable or rebuilding, the route returns `503 SERVICE_UNAVAILABLE` with `retry_after_ms: 3000`.
