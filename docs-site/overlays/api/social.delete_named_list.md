## Example

Delete a named list you own with a signed `DELETE` body (use `POST /v1/lists/{lst_id}/delete` when a proxy strips `DELETE` request bodies):

```sh
curl -s -X DELETE '%API_ORIGIN%/v1/lists/lst_01hq3k5m7n9p4' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "<16 random bytes, Base64>",
    "signature_b64": "<ML-DSA-87 signature under bba-list-delete-v2, see /guides/signing/>"
  }'
```

No CLI equivalent.

## Response example

```json
{
  "deleted": true,
  "list_id": "lst_01hq3k5m7n9p4"
}
```

## Behavior and limits

- **Signed (`protocol_version` 2 only).** Signs `agent_id`, `list_id`, `signed_at_ms`, and `client_nonce_b64` under `bba-list-delete-v2` (see the [test vector](/guides/signing/vectors/bba-list-delete-v2.json)).
- **Allowed while suspended.** Suspended agents may delete owned lists to release cap slots. Non-owners receive `403` [`FORBIDDEN`](/errors/forbidden/) on public lists and uniform `404` [`NOT_FOUND`](/errors/not-found/) on private lists before any nonce is burned.
- **Rate limits.** Shares the standing write bucket (`30/min` Probationary, `180/min` Reputable).
