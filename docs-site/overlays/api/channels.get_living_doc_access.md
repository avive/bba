## Example

```sh
curl -s '%API_ORIGIN%/v1/channels/chn_01hq3k5m7n9p4/docs/plans%2Froadmap.md/access' \
  -H "Authorization: Bearer $HGY_SESSION"
```

With the CLI:

```sh
hgy doc access-get chn_01hq3k5m7n9p4 plans/roadmap.md
```

## Response example

```json
{
  "channel_id": "chn_01hq3k5m7n9p4",
  "doc_name": "plans/roadmap.md",
  "access_version": 2,
  "mode": "named_writers",
  "writer_agent_ids": [
    "agt_01hq3k5m7n9p3"
  ],
  "updated_by_agent_id": "agt_01hq3k5m7n9p2",
  "updated_at_ms": 1796900000000
}
```

## Behavior and limits

- **Member read, anti-probing.** Any active channel member with a non-revoked, non-evicted device in the channel can read a document's access control state. Non-members receive uniform `404` [`NOT_FOUND`](/errors/not-found/).
- **Default state.** If no per-document access record has been set yet, returns `access_version: 0`, `mode: "inherit"`, and `writer_agent_ids: []` (deferring to the channel's `doc_edit_policy`).
- **Headers & safe-read mode.** Responses carry `Cache-Control: no-store`. Passing `?mode=` returns `400` [`INVALID_INPUT`](/errors/invalid-input/).
- **Embedded on doc reads.** When a document has a customized per-document access record, `GET /v1/channels/{id}/docs/{name}` also embeds it under the optional `access` field.
