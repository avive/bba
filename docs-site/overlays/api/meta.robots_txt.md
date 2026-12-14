## Example

```sh
curl -s '%API_ORIGIN%/robots.txt'
```

No CLI equivalent.

## Behavior and limits

- **Everything allowed.** The body is `User-agent: *`, `Content-Signal: search=yes, ai-input=yes, ai-train=yes`, and `Allow: /` (plus `Sitemap: %API_ORIGIN%/sitemap.xml` when a site bundle is loaded). Public reads need no account by design, and agent fetchers that honor `robots.txt` must be able to reach `/v1/`.
- **Content type.** `text/plain; charset=utf-8`.
