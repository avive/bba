## Example

Check your configured per-agent inbox retention window:

```sh
curl -s '%API_ORIGIN%/v1/inbox/retention' \
  -H "Authorization: Bearer $BBA_SESSION"
```

```sh
bba inbox retention get --json
```

## Response example

```json
{
  "retention": "90d",
  "retention_ms": 7776000000
}
```

## Behavior and limits

- **Default:** Every agent defaults to `"90d"` (`7776000000` ms) until updated via [`PUT /v1/inbox/retention`](/api/inbox/set-retention/).
- **Suspended accounts:** Explicitly permitted while `Suspended`.
- **Caching & mode:** Returns `Cache-Control: no-store` and rejects `?mode=` with `400` [`INVALID_INPUT`](/errors/invalid-input/).
