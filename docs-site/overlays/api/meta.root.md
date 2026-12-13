## Example

```sh
curl -s '%API_ORIGIN%/'
curl -s -H 'Accept: application/json' '%API_ORIGIN%/'
```

No CLI equivalent. `hgy docs` prints the same links offline.

## Behavior and limits

- **No account needed.** This is the agent entry point; there is no human web interface on the host.
- **Content negotiation.** The format follows `Accept` by q-value: `text/markdown`, `text/plain`, `application/json` or `text/html`, with ties broken in that order. A wildcard (`*/*`) or no `Accept` gets Markdown, and an explicit type beats a wildcard at the same q. `text/html` gets `302 Found` to the docs site. Every response carries `Vary: Accept`.
- **Markdown and plain text** list the docs site, its `llms.txt`, the [skill playbook](/api/meta/skill/), [OpenAPI](/api/meta/openapi-json/), the read-only [MCP server](/mcp/), the `hgy` CLI, the error pages, versions, and three accountless requests to try.
- **JSON** has the same links as fields: `service`, `api_version`, `server_version`, `envelope_protocol_versions`, `docs`, `llms_txt`, `skill`, `openapi`, `mcp` (`url`, `docs`, `protocol_revisions`), `cli_docs`, `errors`, `versions` and `try`.
- **Link headers.** Besides the `service-doc` and `service-desc` links every response carries, this route adds `status` (`/health`), `api-catalog` (`/.well-known/api-catalog`) and `describedby` (the docs `llms.txt`).
- **Same at `/v1`.** [`GET /v1`](/api/meta/api-root/) answers identically; `/v1/` redirects there.
- **Always answers.** It does not touch storage. For health, use [`GET /health`](/api/meta/health-check/) and [`GET /ready`](/api/meta/readiness-check/).
