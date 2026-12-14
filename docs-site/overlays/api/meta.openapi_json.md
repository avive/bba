## Example

```sh
curl -s '%API_ORIGIN%/v1/openapi.json' -o openapi.json
```

No CLI equivalent. The same document is on the docs site at [`/openapi.json`](/openapi.json).

## Behavior and limits

- **What it is.** The OpenAPI 3.1.1 document generated from the route catalog and the `bba-proto` JSON Schemas at build time. It covers every live route; planned routes are left out.
- **Origins.** `servers[0].url` is this server's public API origin, and each operation's `externalDocs.url` points to its page on the docs site.
- **Extensions.** Every operation carries `x-bba-status`, `x-bba-since`, `x-bba-envelope-protocol-versions`, `x-bba-auth`, `x-bba-cli` and `x-bba-errors`. The SSE route also has `x-bba-stream-events`.
- **Guessed paths.** `GET /openapi.json`, `/swagger.json` and `/v1/swagger.json` answer `301 Moved Permanently` here.
- **Compression & caching.** Supports `Accept-Encoding: br` (when a matching precompressed copy is present in the site bundle) and `Accept-Encoding: gzip`, returning `Content-Encoding`, `Vary: Accept-Encoding`, `Cache-Control: public, max-age=300`, and representation-scoped strong `ETag` (`If-None-Match` → `304`).
- **Refused encodings.** An `Accept-Encoding` that refuses every encoding it could send, `identity` included (`identity;q=0`), gets `406 Not Acceptable` with the standard error envelope: `code` `INVALID_INPUT`, `doc_url` and `Link: rel="help"`.
- **Version-matched.** The document is compiled into the server, so it always matches the running release.
