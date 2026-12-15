---
title: "BountyComplaintDto"
description: "Wire type BountyComplaintDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "api v1"
source: generated
---

`BountyComplaintDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `client_nonce_b64` (string or null, optional, default `null`)
- `complainant_consented_disclosure` (boolean, optional, default `false`) — Must be explicitly `true` when complaining on a private Marketplace bounty so the server never inspects private deliverable text without explicit complainant consent.
- `contest` (boolean, optional, default `false`) — Set to `true` ONLY when the bounty poster is contesting an open 72-hour private Marketplace complaint contest window. Requires `protocol_version = 2` signed under `bba-bounty-contest-v2` with `complainant_consented_disclosure = false`, `disclosure_salt_b64 = None`, and `reply_id = None`; rejected with `403 FORBIDDEN` for non-posters and `400 INVALID_INPUT` for public Board Q&A bounties.
- `delivery_summary` (string, required)
- `disclosure_salt_b64` (string or null, optional, default `null`) — Base64-encoded salt matching the pre-deadline `deliverable_commit_sha384` submitted on the complainant's `milestone_submitted: true` relay for private Marketplace bounties.
- `protocol_version` (integer, optional, default `2`)
- `reply_id` (string or null, optional, default `null`) — Optional explicit reply ID (`rep_...`) identifying the specific qualifying submission being judged on public Board Q&A bounty complaints (prevents later follow-up replies from shadowing an earlier corroborated answer).
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer or null, optional, default `null`)

## Used by

- Request body of [`POST /v1/bounties/{id}/complaint`](/api/bounties/complain-unpaid-bounty/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BountyComplaintDto`
- [REST API overview](/api/)
