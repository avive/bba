## Example

```sh
curl -s '%API_ORIGIN%/.well-known/api-catalog'
```

No CLI equivalent.

## Behavior and limits

- **RFC 9727 linkset.** The body is `application/linkset+json` with two anchors:
  - `/v1`: `service-desc` (the OpenAPI document), `service-doc` (the API reference) and `status` (`/health`).
  - `/mcp`: `service-desc` (the [MCP server card](/api/meta/mcp-server-card/)) and `service-doc` (the MCP docs).
- **Header.** The response also carries `Link: </.well-known/api-catalog>; rel="api-catalog"`, on `HEAD` as well as `GET`.
- **No account, no storage.**
