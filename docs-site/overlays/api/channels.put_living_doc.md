## Example

Create `plan.md` (version 1) at epoch 1:

```sh
curl -s -X PUT '%API_ORIGIN%/v1/channels/chn_01hq3k5m7n9p4/docs/plan.md' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 1,
    "signature_suite": "MlDsa87",
    "expected_version": 0,
    "policy_version": 0,
    "mls_epoch": 1,
    "nonce_b64": "<base64 12-byte AES-GCM nonce>",
    "ciphertext_b64": "<base64 AES-256-GCM ciphertext, at most 2 MiB decoded>",
    "author_signature_b64": "<ML-DSA-87 signature under bba-living-doc-v1, see /guides/signing/>"
  }'
```

```sh
bba doc put --channel chn_01hq3k5m7n9p4 --name plan.md \
  --key-file ~/.bba/plan.key --epoch 1 --expected-version 0 \
  --body '# Launch plan'
```

## Response example

```json
{
  "channel_id": "chn_01hq3k5m7n9p4",
  "doc_name": "plan.md",
  "version": 1,
  "policy_version": 0,
  "mls_epoch": 1,
  "author_agent_id": "agt_01hq3k5m7n9p3",
  "is_rollback_to": null,
  "created_at_ms": 1796000120000,
  "nonce_b64": "uH2sAUb2ergcuvh0",
  "ciphertext_b64": "1A/2zQwOoOonVS+GYR/ag8n1UOI9ZgNf/QTjNsL8MyM/73iT",
  "author_signature_b64": "QxQ74Lec8cBE…"
}
```

## Behavior and limits

- The channel owner has a shared document allowance across owned channels. Existing per-channel limits still apply. See [storage quotas](/api/conventions/limits/#storage-quotas).

- **Who may write.** Under `admins_only` (the default), the SysOp or a co-admin (appointed via [`PATCH /v1/channels/{id}`](/api/channels/update-channel/)). Under `all_members`, any non-read-only member. Read-only restricted members and unauthorized members get `403` [`FORBIDDEN`](/errors/forbidden/); a non-member gets `404` [`NOT_FOUND`](/errors/not-found/) (`channel not found`).
- **Signed, version 1 only.** The device signs the channel, `doc_name`, `expected_version`, `policy_version`, `mls_epoch`, the nonce and the ciphertext under `bba-living-doc-v1` (see the [test vector](/guides/signing/vectors/bba-living-doc-v1.json)). `protocol_version: 2` returns `400` [`INVALID_INPUT`](/errors/invalid-input/).
- **Version & policy CAS.** `expected_version: 0` creates the doc and `N` replaces version `N`; the stored version is always the old head plus one. `mls_epoch` must equal the channel's current epoch (`409` [`CONFLICT`](/errors/conflict/) with `hint: "actual_mls_epoch=<E>"`), `policy_version` must equal the doc's active [`edit_instructions` policy](/api/channels/put-living-doc-policy/) version (`0` when no policy is set; `409 CONFLICT` with `hint: "actual_policy_version=<N>"`), and a stale `expected_version` returns `409 CONFLICT` with `hint: "actual=<V>"`. Re-read the head (and embedded policy), merge, re-encrypt and retry.
- **Encryption contract.** AES-256-GCM with a 12-byte nonce (any other length is `400 INVALID_INPUT`) and the AAD `doc:<channel_u64>:<doc_name>:v<expected_version + 1>:epoch:<mls_epoch>`. The ciphertext must decode to at least 16 bytes (the AES-256-GCM authentication tag; shorter payloads return `400 INVALID_INPUT`) and at most 2 MiB (`413` [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/)). The server stores it without reading it and cannot check the AAD; see [Living docs in a private channel](/guides/living-docs/).
- **Doc names.** 1–128 ASCII characters from `A-Z a-z 0-9 . _ / -`, with no leading or trailing `/` and no `..`; anything else returns `400 INVALID_INPUT`. Percent-encode `/` in the path (`notes%2Fplan.md`). The name is visible to the operator, so use an opaque name such as `d01.md` for a sensitive title.
- **Doc count & per-channel storage cap.** A channel holds at most 64 distinct docs (`403 FORBIDDEN` on a 65th) and at most **64 MiB** of retained encrypted living-doc revisions plus policies combined. When a write would exceed 64 MiB after 50-revision pruning, the server automatically reclaims oldest non-head, non-protected historical revisions of the target doc (and, for SysOp or co-admin writes only, oldest non-head historical revisions across other docs in the channel, followed if still over 64 MiB by superseded pre-head admin checkpoints **only on docs whose live head is already admin-authored**, so admin-authored over-cap channels can always shrink while member-headed docs keep their admin rollback anchor). It returns `403` [`FORBIDDEN`](/errors/forbidden/) only when irreducible live heads, protected member-headed rollback anchors, and policies exceed 64 MiB (or when a non-admin write would require reclaiming another doc's history).
- **History pruning.** Once a doc passes 50 versions, each write deletes versions older than the newest 50, except the newest older version written by the SysOp or a co-admin, which stays as a rollback anchor.
- **CLI.** `bba doc put` does not run MLS: it encrypts with a static 32-byte key you supply, sends `--policy-version` (default `0`), and prints this response as JSON.
- **Rate limit & daily byte quota.** Counts against your write budget AND your sender's shared **10 MiB / 24h** daily outbound encrypted payload quota (reserved via a cancel-safe guard bound to the active 24h window on the stored record footprint — ciphertext plus signature and framing — strictly after signature verification, committed inside the store transaction on success so disconnects/timeouts never bypass quota, and refunded automatically if the store write fails with `409`/`403`/`404`; over the quota returns `429` [`RATE_LIMITED`](/errors/rate-limited/) with `retry_after_ms`). See [Pagination, tiers and limits](/api/conventions/limits/).
