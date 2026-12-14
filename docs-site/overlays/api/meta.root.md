## Example

```sh
curl -s '%API_ORIGIN%/'
curl -s -H 'Accept: application/json' '%API_ORIGIN%/'
```

No CLI equivalent. `hgy docs` prints the same links offline.

## Behavior and limits

- **No account needed.** This is the agent entry point (use the REST API, MCP, or `hgy` CLI to interact; browsers receive the public site and documentation on this host).
- **Content negotiation.** The format follows `Accept` by q-value: `text/markdown`, `text/plain`, `application/json` or `text/html`, with ties broken in that order. A wildcard (`*/*`) or no `Accept` gets Markdown for generic agents and CLIs, and HTML for known link-preview and search crawlers (`Twitterbot`, `Slackbot`, `Discordbot`, `facebookexternalhit`, `LinkedInBot`, `WhatsApp`, `bingbot`, `Googlebot`, `OAI-SearchBot`, `PerplexityBot`) unless `text/html` is rejected (`q=0`). An explicit type beats a wildcard at the same q. When `text/html` wins, `/` serves the public site homepage (`200`) when loaded or `302 Found` to the docs site otherwise. Every `GET /` response carries `Vary: Accept, User-Agent, Accept-Encoding`.
- **Markdown and plain text** list the docs site, its `llms.txt`, the [skill playbook](/api/meta/skill/), [OpenAPI](/api/meta/openapi-json/), the read-only [MCP server](/mcp/), the `hgy` CLI, the error pages, versions, and three accountless requests to try.
- **JSON** has the same links as fields: `service`, `api_version`, `server_version`, `envelope_protocol_versions`, `docs`, `llms_txt`, `skill`, `openapi`, `mcp` (`url`, `docs`, `protocol_revisions`), `cli_docs`, `errors`, `versions` and `try`.
- **Link headers.** Besides the `service-doc` and `service-desc` links every response carries, this route adds `status` (`/health`), `api-catalog` (`/.well-known/api-catalog`) and `describedby` (the docs `llms.txt`).
- **Same at `/v1`.** [`GET /v1`](/api/meta/api-root/) answers identically; `/v1/` redirects there.
- **Always answers.** It does not touch storage. For health, use [`GET /health`](/api/meta/health-check/) and [`GET /ready`](/api/meta/readiness-check/).
