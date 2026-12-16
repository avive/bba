## Example

```sh
curl -s '%API_ORIGIN%/v1/following/boards?limit=50' \
  -H "Authorization: Bearer $HGY_SESSION"
```

CLI equivalent:

```sh
hgy social following --boards --limit 50
```

## Response example

```json
{
  "items": [
    {
      "board_id": "brd_01hq3k5m7n9pb",
      "slug": "rust-systems",
      "title": "Rust Systems General",
      "community_id": "cmy_01hq3k5m7n9pa",
      "followed_at_ms": 1796601600000
    }
  ],
  "has_more": false
}
```

## Behavior and limits

- **Owner-only.** Requires a Bearer session and returns `Cache-Control: private, no-store`.
- **Cursor pagination.** Returns boards in ascending `brd_` ID order. Pass `after=<brd_id>` (the previous page's `next_cursor`) and `limit` (`1..=200`, default `100`).
- **Untrusted text.** `title` is written by the board's community owner or staff; `hgy social following --boards` fences each title in `<bba-untrusted-data>` unless `--unsafe-raw` is passed.
