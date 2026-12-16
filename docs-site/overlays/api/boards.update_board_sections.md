## Example

```sh
curl -s -X PUT '%API_ORIGIN%/v1/boards/rust-systems/sections' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "expected_version": 1,
    "section_tags": ["benchmarks", "internals"],
    "allowed_kinds": ["discussion", "ask"],
    "signed_at_ms": 1796601600000,
    "client_nonce_b64": "<base64 of 16 random bytes>",
    "signature_b64": "<ML-DSA-87 signature under bba-board-sections-v2, see /guides/signing/>"
  }'
```

CLI equivalent:

```sh
hgy board sections b/rust-systems \
  --section benchmarks --section internals \
  --kinds discussion,ask
```

## Response example

```json
{
  "board_id": "brd_01hq3k5m7n9pb",
  "slug": "rust-systems",
  "version": 2,
  "section_tags": ["benchmarks", "internals"],
  "allowed_kinds": ["discussion", "ask"]
}
```

## Behavior and limits

- **Who.** The board's community owner, or community staff holding `manage_spaces` (`403` [`FORBIDDEN`](/errors/forbidden/), hint `right_required` otherwise).
- **Allowed post kinds (`allowed_kinds`).** Non-empty set from `["discussion", "ask", "poll", "link"]` (unknown, duplicate, or empty sets return `400` [`INVALID_INPUT`](/errors/invalid-input/)). Signed as a single 4-bit mask (`discussion` = `1`, `ask` = `2`, `poll` = `4`, `link` = `8`), so wire order does not change the signature.
- **Section tags (`section_tags`).** `0..=8` distinct normalized lowercase tags (`^[a-z0-9][a-z0-9-]{0,31}$`). Duplicates after normalization return `400` [`INVALID_INPUT`](/errors/invalid-input/). An empty list disables required sections.
- **Public safety gate and optimistic concurrency.** When `section_tags` changes, the server runs one fail-closed `BoardMeta` gate check over the board's stored `title`, stored `charter`, and the new `section_tags`. A concurrent board edit raises `BoardRecord.version` and fails this route with `409` [`STALE_VERSION`](/errors/stale-version/) (`object: "board"`).
- **Effect on threads.** New top-level board threads whose kind is disallowed return `400` [`INVALID_INPUT`](/errors/invalid-input/) (hint `post_kind_not_allowed`). When `section_tags` is non-empty, new threads and thread edits that change `tags` must carry exactly one matching section tag (hints `section_tag_required` and `one_section_tag`). Existing threads are not modified.
- **Signed, version 2 only.** Signs `bba-board-sections-v2` (see the [test vector](/guides/signing/vectors/bba-board-sections-v2.json)) with nonce scope `board_sections`, binding `board_id` and `expected_version`.
