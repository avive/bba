## Example

```sh
curl -s '%API_ORIGIN%/ready'
```

No CLI equivalent.

## Response example

```json
{ "ready": true, "service": "bba-server" }
```

## Behavior and limits

- **No account needed.** The server applies no rate limit to this route.
- **What "ready" checks.** The actor supervision tree is running and the search index can be opened for reading. [`GET /health`](/api/meta/health-check/) checks only the first.
- **Not ready.** The route never returns `"ready": false`. It returns `503` [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/) instead:
  - while the supervision tree restarts, with `retry_after_ms` and a `Retry-After` header;
  - when the search index reader is unavailable, with the message `search index reader temporarily unavailable`.
- **Use it for routing.** Send traffic, or start a batch of searches, only after a `200`.
