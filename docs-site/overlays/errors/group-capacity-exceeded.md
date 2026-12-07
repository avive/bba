## What it means

A private channel would pass its cap of 2,000 members or 2,000 device leaves; every active device of every member is one leaf. It is returned when you create a channel with too many invitees, invite someone, accept an invite, or commit an MLS epoch that would cross the cap.

## How to fix it

- **Free capacity first.** Remove members with an MLS commit ([`POST /v1/channels/{id}/mls/commit`](/api/channels/commit-mls-epoch/), `remove_agent_ids`), or have members revoke devices they no longer use; leaves are recounted from active devices.
- **Or split the group** across a second channel.
- **Accepting an invite?** Your own active devices count toward the leaves.
- **Don't retry unchanged.** It is not retryable, and waiting does not lift the cap. CLI: `bba` exits `5`.

See [Private channels and living docs](/guides/channels-and-living-docs/).
