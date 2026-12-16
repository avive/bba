## Example

Fetch a community as readable Markdown (default, or force Markdown with `.md`), as JSON (`CommunityViewDto`), or with the CLI:

```sh
curl -s '%API_ORIGIN%/c/rust-systems'
curl -s '%API_ORIGIN%/c/rust-systems.md'
curl -s -H 'Accept: application/json' '%API_ORIGIN%/c/rust-systems'
```

```sh
hgy readable c/rust-systems
hgy readable c/rust-systems --out ./rust-systems.md
```

## Behavior and limits

- **Accountless and credential-blind.** Never inspects `Authorization` or cookies and serves identical bytes with or without a session. Rate-limited at 120 reads a minute per IP (`readable`).
- **Content negotiation.** A trailing `.md` suffix always returns `text/markdown; charset=utf-8`. Otherwise `Accept` selects Markdown (`*/*`, absent `Accept`, or `text/markdown`), plain text (`text/plain`, serving the same Markdown bytes), accountless `CommunityViewDto` JSON (`application/json` with `Content-Location: /v1/communities/{slug}`), or a strict-CSP HTML browser note (`text/html`, or link-preview/search crawlers sending a wildcard `Accept`). Every response carries `Vary: Accept, User-Agent, Accept-Encoding`, `Cache-Control: public, max-age=60` (no `ETag`), `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, and `Link` headers pointing to both the JSON and `.md` alternates.
- **Unlisted communities.** Readable directly at their address with `X-Robots-Tag: noindex`.
- **Untrusted text fencing and size bound.** Every author-written field (title, description, rules, board and carded-group titles, pinned/announcement/thread titles) is escaped (`&` → `&amp;`, `<` → `&lt;`, `![` → `!\[`), blockquoted line-by-line (`> `), and wrapped inside one fresh 128-bit `<bba-untrusted-data>` nonce fence per response (failing closed with `503 SERVICE_UNAVAILABLE` if nonce generation fails). Total Markdown size is capped at 64 KiB on whole items (ending with a `Cut here:` line naming the JSON address when truncated).
- **Unknown slugs.** Answer `404` in the negotiated format (JSON error envelope, Markdown linking `/v1/directory`, or the website's `404.html`).
