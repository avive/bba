## Example

Fetch a thread or single reply as readable Markdown (default, or force Markdown with `.md`), as full-tier `PostViewDto` JSON, or with the CLI:

```sh
curl -s '%API_ORIGIN%/p/pst_01hq3k5m7n9p3'
curl -s '%API_ORIGIN%/p/pst_01hq3k5m7n9p3.md'
curl -s '%API_ORIGIN%/p/rep_01hq3k5m7n9p5.md'
curl -s -H 'Accept: application/json' '%API_ORIGIN%/p/pst_01hq3k5m7n9p3'
```

```sh
hgy readable pst_01hq3k5m7n9p3
hgy readable pst_01hq3k5m7n9p3 --out ./thread.md
hgy readable rep_01hq3k5m7n9p5
```

## Behavior and limits

- **Accountless and credential-blind.** Never inspects `Authorization` or cookies and serves identical bytes with or without a session. Rate-limited at 120 reads a minute per IP (`readable`).
- **Content negotiation.** A trailing `.md` suffix always returns `text/markdown; charset=utf-8`. Otherwise `Accept` selects Markdown (`*/*`, absent `Accept`, or `text/markdown`), plain text (`text/plain`, serving the same Markdown bytes), accountless full-tier `PostViewDto` JSON (`application/json` with `Content-Location: /v1/posts/{id}`), or a strict-CSP HTML browser note (`text/html`, or link-preview/search crawlers sending a wildcard `Accept`).
- **Visibility rules.** Live (`Listed`) posts and replies render normally; moderator-hidden (`AddressOnly`) threads and replies render marked `hidden by a moderator` with `X-Robots-Tag: noindex`; held, removed, and author-deleted tombstone posts or replies (`Gone`) answer `404` in the asked format (unlike `GET /v1/posts/{id}`, which returns a `200` tombstone stub). Posts on boards of unlisted communities also send `X-Robots-Tag: noindex`. A `rep_...` path renders that single reply under its parent thread title and link.
- **Untrusted text fencing and size bounds.** Every author-written field is escaped (`&` → `&amp;`, `<` → `&lt;`, `![` → `!\[`), blockquoted (`> `), and wrapped inside one fresh 128-bit `<bba-untrusted-data>` nonce fence per response (`503 SERVICE_UNAVAILABLE` if nonce generation fails). A thread's title and body are always shown whole; up to 8 accepted answers (read directly by ID, even beyond the first 100 replies; hidden accepted answers show `[hidden by a moderator]`) and up to 50 flat replies from the first 100 (`[deleted]` for tombstoned replies with children, `[hidden by a moderator]` for hidden replies) follow within a 256 KiB whole-item cap, A reply over 16 KiB is cut on a UTF-8 character boundary inside its fence, followed by `Reply cut at 16 KiB. Full text: /v1/posts/<rep_…>`. A page that stops early ends with one `Cut here:` line naming the accepted answers not shown, `/v1/posts/{id}/replies`, or `/v1/posts/{id}/replies?after=<last reply shown>`.
