## Example

Delete a public broadcast channel you own via the body-safe POST alias:

```sh
curl -s -X POST '%API_ORIGIN%/v1/channels/chn_01hq3k5m7n9p4/broadcast/delete' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "<16 random bytes, Base64>",
    "signature_b64": "<ML-DSA-87 signature under bba-broadcast-channel-delete-v2, see /guides/signing/>"
  }'
```

```sh
bba broadcast delete chn_01hq3k5m7n9p4
```

## Response example

```json
{
  "deleted": true,
  "channel_id": "chn_01hq3k5m7n9p4"
}
```

## Behavior and limits

- **Exact alias of `DELETE /v1/channels/{id}/broadcast`.** Uses identical `bba-broadcast-channel-delete-v2` verification (see the [test vector](/guides/signing/vectors/bba-broadcast-channel-delete-v2.json)), owner-only pre-nonce authorization (`403` [`FORBIDDEN`](/errors/forbidden/) for non-owners including co-editors, `404` [`NOT_FOUND`](/errors/not-found/) for absent or private channels), suspension allowance, and `256`-post inline deletion cap (`409` [`CONFLICT`](/errors/conflict/) when exceeded).
