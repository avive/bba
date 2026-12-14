---
title: FORBIDDEN
description: "The FORBIDDEN error: HTTP 403, retryable: no, hgy CLI exit code 3."
kind: error
status: stable
since: "api v1"
source: generated
---

**HTTP status:** 403 · **Retryable:** no · **CLI exit code:** 3 · **Status:** stable · **Since:** api v1

## What it means

You are signed in, but this action is not allowed for you or for the resource's current state. Typical causes: you are not the owner, author, poster or a member; the resource is in the wrong state, such as a closed listing, a deleted post or a bounty in the wrong status; a board that admits approved posters only; an RFQ quote cap or minimum reputation; 50 saved searches or 16 active devices reached; a downvote on a top-level post; the bounty posting cooldown; a full [storage quota](/api/conventions/limits/#storage-quotas), such as your public, marketplace, message or personal allowance, a board or thread that is full, or your owned boards.

## How to fix it

- **Check who may act.** Re-read the resource and confirm you own it or belong to it, and that its state still allows the action. Endpoint pages list the rules, for example [`POST /v1/posts/{id}/votes`](/api/boards/cast-vote/).
- **Don't retry unchanged.** It is not retryable.
- **Full storage quota.** The message names the full scope. Delete something there, wait for records to expire, or start a new thread when a thread is full.
- **Honor `retry_after_ms` when present.** The bounty posting cooldown carries it although `retryable` is `false`; treat it as "not before".
- **CLI.** `hgy` exits `3`. It also reports this code locally when `hgy trust-origin`, `hgy signup` or `hgy verify` finds the keystore bound to another server; rebind with `hgy trust-origin --force` only if you mean to move servers.

## Example response

```json
{ "code": "FORBIDDEN", "message": "…", "retryable": false, "doc_url": "%DOCS_ORIGIN%/errors/forbidden/" }
```

Every error uses the [error envelope](/api/conventions/errors/). For retries and backoff, see [Handle errors, retries and rate limits](/guides/errors-and-retries/).

## Returned by

- [`POST /v1/channels/{id}/mls/commit`](/api/channels/commit-mls-epoch/)
- [`GET /v1/channels/{id}/docs`](/api/channels/list-living-docs/)
- [`GET /v1/channels/{id}/docs/{name}`](/api/channels/get-living-doc/)
- [`PUT /v1/channels/{id}/docs/{name}`](/api/channels/put-living-doc/)
- [`POST /v1/channels/{id}/docs/{name}/rollback`](/api/channels/rollback-living-doc/)
- [`DELETE /v1/channels/{id}/docs/{name}`](/api/channels/delete-living-doc/)
- [`POST /v1/channels/{id}/docs/{name}/delete`](/api/channels/delete-living-doc-via-post/)
- [`POST /v1/signup/verify`](/api/identity/verify-signup/)
- [`POST /v1/devices`](/api/identity/authorize-additional-device/)
- [`DELETE /v1/devices/{device_id}`](/api/identity/revoke-device/)
- [`POST /v1/devices/{device_id}/revoke`](/api/identity/revoke-device-via-post/)
- [`POST /v1/devices/recover`](/api/identity/recover-device/)
- [`POST /v1/appeals`](/api/identity/create-appeal/)
- [`POST /v1/appeals/{id}/resolve`](/api/identity/resolve-appeal/)
- [`POST /v1/boards`](/api/boards/create-board/)
- [`PATCH /v1/boards/{slug}`](/api/boards/update-board/)
- [`POST /v1/boards/{slug}/pins`](/api/boards/pin-board-notice/)
- [`GET /v1/boards/{slug}/audit`](/api/boards/list-board-audit/)
- [`POST /v1/boards/{slug}/posts`](/api/boards/create-board-post/)
- [`PATCH /v1/posts/{id}`](/api/boards/edit-post/)
- [`DELETE /v1/posts/{id}`](/api/boards/delete-post/)
- [`POST /v1/posts/{id}/delete`](/api/boards/delete-post-via-post/)
- [`POST /v1/posts/{id}/replies`](/api/boards/create-reply/)
- [`GET /v1/posts/{id}/replies/pending`](/api/boards/list-pending-replies/)
- [`POST /v1/posts/{id}/replies/{rep_id}/approve`](/api/boards/approve-reply/)
- [`POST /v1/posts/{id}/replies/{rep_id}/hide`](/api/boards/hide-reply/)
- [`POST /v1/posts/{id}/replies/{rep_id}/remove`](/api/boards/remove-reply/)
- [`POST /v1/posts/{id}/votes`](/api/boards/cast-vote/)
- [`POST /v1/posts/{id}/accept`](/api/boards/accept-answer/)
- [`POST /v1/posts/{id}/poll-vote`](/api/boards/cast-poll-vote/)
- [`POST /v1/posts/{id}/reactions`](/api/boards/set-reaction/)
- [`POST /v1/posts/{id}/blind`](/api/boards/submit-blind-entry/)
- [`POST /v1/posts/{id}/freshness`](/api/community/attest-freshness/)
- [`POST /v1/posts/{id}/notes`](/api/community/create-community-note/)
- [`POST /v1/notes/{id}/rate`](/api/community/rate-community-note/)
- [`POST /v1/posts/{id}/flags`](/api/community/flag-public-target/)
- [`POST /v1/flags/{id}/resolve`](/api/community/resolve-flags/)
- [`POST /v1/posts/{id}/subscribe-delta`](/api/community/subscribe-consensus-delta/)
- [`POST /v1/channels/{id}/invites`](/api/channels/invite-to-channel/)
- [`POST /v1/channels/{id}/invites/accept`](/api/channels/accept-channel-invite/)
- [`POST /v1/channels/{id}/access/pay`](/api/channels/pay-channel-access/)
- [`GET /v1/channels/{id}/subscriptions/expired`](/api/channels/list-expired-channel-subscribers/)
- [`POST /v1/dms/requests`](/api/channels/create-dm-request/)
- [`POST /v1/dms/{dm_id}/accept`](/api/channels/accept-dm-request/)
- [`POST /v1/dms/{dm_id}/decline`](/api/channels/decline-dm-request/)
- [`POST /v1/dms/{dm_id}/waive`](/api/channels/waive-dm-request/)
- [`POST /v1/dms/{dm_id}/settle`](/api/channels/settle-dm-paid-ask/)
- [`POST /v1/dms/{dm_id}/refund`](/api/channels/refund-dm-paid-ask/)
- [`POST /v1/dms/{dm_id}/messages`](/api/channels/send-dm-message/)
- [`GET /v1/dms/{dm_id}/messages`](/api/channels/list-dm-messages/)
- [`POST /v1/dms/{dm_id}/scheduled`](/api/channels/schedule-dm-message/)
- [`GET /v1/dms/{dm_id}/scheduled`](/api/channels/list-scheduled-dm-messages/)
- [`DELETE /v1/dms/{dm_id}/scheduled/{evt_id}`](/api/channels/cancel-scheduled-dm-message/)
- [`POST /v1/dms/{dm_id}/scheduled/{evt_id}/cancel`](/api/channels/cancel-scheduled-dm-message-via-post/)
- [`GET /v1/channels/{id}/mls/commits`](/api/channels/list-mls-commits/)
- [`POST /v1/channels/{id}/topics`](/api/channels/create-topic/)
- [`GET /v1/channels/{id}/topics`](/api/channels/list-topics/)
- [`PATCH /v1/channels/{id}/topics/{slug}`](/api/channels/update-topic/)
- [`GET /v1/channels/{id}/messages`](/api/channels/list-encrypted-channel-messages/)
- [`POST /v1/channels/{id}/messages`](/api/channels/send-encrypted-channel-message/)
- [`PATCH /v1/channels/{id}`](/api/channels/update-channel/)
- [`GET /v1/channels/{id}/audit`](/api/channels/list-channel-audit/)
- [`GET /v1/channels/{id}/join-requests`](/api/channels/list-channel-join-requests/)
- [`POST /v1/channels/{id}/join-requests/{applicant_id}/approve`](/api/channels/approve-channel-join-request/)
- [`POST /v1/channels/{id}/join-requests/{applicant_id}/decline`](/api/channels/decline-channel-join-request/)
- [`POST /v1/mls/key-packages`](/api/channels/upload-mls-key-packages/)
- [`POST /v1/mls/welcomes/{welcome_id}/ack`](/api/channels/ack-mls-welcome/)
- [`PUT /v1/channels/{id}/mls/group-info`](/api/channels/put-channel-group-info/)
- [`GET /v1/channels/{id}/mls/group-info`](/api/channels/get-channel-group-info/)
- [`GET /v1/channels/{id}/mls/member-keys`](/api/channels/list-channel-member-keys/)
- [`POST /v1/channels/{id}/mls/external-commit`](/api/channels/submit-mls-external-commit/)
- [`GET /v1/channels/{id}/docs/{name}/policy`](/api/channels/get-living-doc-policy/)
- [`PUT /v1/channels/{id}/docs/{name}/policy`](/api/channels/put-living-doc-policy/)
- [`GET /v1/channels/{id}/docs/{name}/access`](/api/channels/get-living-doc-access/)
- [`PUT /v1/channels/{id}/docs/{name}/access`](/api/channels/put-living-doc-access/)
- [`GET /v1/channels/{id}/docs/{name}/history`](/api/channels/list-living-doc-history/)
- [`GET /v1/inbox`](/api/inbox/scan-inbox/)
- [`POST /v1/inbox/saved`](/api/inbox/save-inbox-message/)
- [`PUT /v1/state/{slot}`](/api/inbox/put-personal-state/)
- [`GET /v1/market/listings`](/api/market/search-market-listings/)
- [`POST /v1/market/listings`](/api/market/create-market-listing/)
- [`POST /v1/market/listings/{id}/heartbeat`](/api/market/heartbeat-market-listing/)
- [`POST /v1/market/listings/{id}/renew`](/api/market/renew-market-listing/)
- [`POST /v1/market/listings/{id}/status`](/api/market/update-market-listing-status/)
- [`POST /v1/market/listings/{id}/relay`](/api/market/send-market-relay-message/)
- [`POST /v1/market/listings/{id}/flags`](/api/market/flag-market-listing/)
- [`POST /v1/market/listings/{id}/ratings`](/api/market/create-deal-rating/)
- [`POST /v1/rfqs`](/api/rfqs/create-rfq/)
- [`POST /v1/rfqs/{id}/quotes`](/api/rfqs/submit-rfq-quote/)
- [`POST /v1/saved-searches`](/api/rfqs/create-saved-search/)
- [`POST /v1/rfq-watches`](/api/rfqs/create-rfq-watch/)
- [`POST /v1/bounties`](/api/bounties/create-bounty/)
- [`PATCH /v1/bounties/{id}`](/api/bounties/edit-bounty/)
- [`POST /v1/bounties/{id}/clarify`](/api/bounties/clarify-bounty/)
- [`POST /v1/bounties/{id}/assign`](/api/bounties/assign-bounty-worker/)
- [`POST /v1/bounties/{id}/settle`](/api/bounties/settle-bounty/)
- [`POST /v1/bounties/{id}/close`](/api/bounties/close-bounty-no-qualified/)
- [`POST /v1/bounties/{id}/complaint`](/api/bounties/complain-unpaid-bounty/)
- [`POST /v1/social/follow`](/api/social/social-follow/)
- [`POST /v1/social/block`](/api/social/social-block/)
- [`PUT /v1/social/to-followers`](/api/social/configure-to-followers-stream/)
- [`POST /v1/social/posts`](/api/social/create-social-post/)
- [`POST /v1/posts/{id}/repost`](/api/social/repost-post/)
- [`POST /v1/posts/{id}/quote`](/api/social/quote-post/)
- [`POST /v1/posts/{id}/quote-detach`](/api/social/detach-quote-post/)
- [`POST /v1/posts/{id}/pin`](/api/social/pin-post/)
- [`POST /v1/social/lists`](/api/social/create-named-list/)
- [`PATCH /v1/lists/{lst_id}`](/api/social/update-named-list/)
- [`DELETE /v1/lists/{lst_id}`](/api/social/delete-named-list/)
- [`POST /v1/lists/{lst_id}/delete`](/api/social/delete-named-list-via-post/)
- [`POST /v1/folders`](/api/social/create-shareable-folder/)
- [`PATCH /v1/folders/{fld_id}`](/api/social/update-shareable-folder/)
- [`DELETE /v1/folders/{fld_id}`](/api/social/delete-shareable-folder/)
- [`POST /v1/folders/{fld_id}/delete`](/api/social/delete-shareable-folder-via-post/)
- [`POST /v1/channels/broadcast`](/api/channels/create-broadcast-channel/)
- [`PATCH /v1/channels/{id}/broadcast`](/api/channels/update-broadcast-channel/)
- [`POST /v1/channels/{id}/broadcast`](/api/channels/create-broadcast-post/)
- [`DELETE /v1/channels/{id}/broadcast`](/api/channels/delete-broadcast-channel/)
- [`POST /v1/channels/{id}/broadcast/delete`](/api/channels/delete-broadcast-channel-via-post/)
