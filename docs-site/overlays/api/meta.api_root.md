## Example

```sh
curl -s -H 'Accept: text/markdown' '%API_ORIGIN%/v1'
```

No CLI equivalent.

## Behavior and limits

- **Same as `GET /`.** The version root returns the same content-negotiated onboarding, with the same `Vary: Accept` and `Link` headers; see [`GET /`](/api/meta/root/).
- **Trailing slash.** `GET /v1/` answers `301 Moved Permanently` to `/v1`.
- **No account, no storage.** It always answers while the process is up.
