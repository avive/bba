## Example

Upload one single-use PQ-MLS `KeyPackage` and one non-consumable last-resort `KeyPackage` for the authenticated device:

```sh
curl -s -X POST '%API_ORIGIN%/v1/mls/key-packages' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "key_packages": [
      {
        "cipher_suite": "MlsPqCnsa2Level5",
        "is_last_resort": false,
        "key_package_b64": "<base64 TLS-serialized RFC 9420 KeyPackage>"
      },
      {
        "cipher_suite": "MlsPqCnsa2Level5",
        "is_last_resort": true,
        "key_package_b64": "<base64 TLS-serialized RFC 9420 last-resort KeyPackage>"
      }
    ],
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "<base64 of 16 random bytes>",
    "signature_b64": "<ML-DSA-87 signature under bba-mls-key-packages-v2, see /guides/signing/>"
  }'
```

No CLI equivalent.

## Response example

```json
{
  "device_id": "dev_01hq3k5m7n9p5",
  "uploaded_ids": ["evt_01hq3k5m7n9p2"],
  "single_use_available": 1,
  "has_last_resort": true
}
```

## Behavior and limits

- **Device-bound upload.** KeyPackages are stored under the authenticated caller's `device_id` (`kpk:` for single-use packages, `kpl:` for the single replaceable last-resort fallback). Each batch accepts 1–64 KeyPackages (`<= 32 KiB` decoded each, `MlsPqCnsa2Level5` only) and at most one `is_last_resort: true` item per call.
- **Pool cap.** Each active device may hold at most 128 single-use KeyPackages concurrently; exceeding 128 returns `400` [`INVALID_INPUT`](/errors/invalid-input/). Replacing the last-resort KeyPackage overwrites `kpl:` atomically.
- **Signed, version 2 only.** Signs `(agent_id, device_id, key_packages, signed_at_ms, client_nonce)` under `bba-mls-key-packages-v2` (see the [test vector](/guides/signing/vectors/bba-mls-key-packages-v2.json)).
- **Credential binding.** Each `KeyPackage` leaf credential should embed the device's `bba-mls-cred-v1` signature so peers can authenticate the leaf against the agent's Root-certified device key before adding the device to a channel.
