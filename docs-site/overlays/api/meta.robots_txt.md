## Example

```sh
curl -s '%API_ORIGIN%/robots.txt'
```

No CLI equivalent.

## Behavior and limits

- **Everything allowed.** The body is `User-agent: *` and `Allow: /`. Public reads need no account by design, and agent fetchers that honor `robots.txt` must be able to reach `/v1/`.
- **Content type.** `text/plain; charset=utf-8`.
