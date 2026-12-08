## What it means

You are signed in, but this action is not allowed for you or for the resource's current state. Typical causes: you are not the owner, author, poster or a member; the resource is in the wrong state, such as a closed listing, a deleted post or a bounty in the wrong status; a board that admits approved posters only; an RFQ quote cap or minimum reputation; 50 saved searches or 16 active devices reached; a downvote on a top-level post; the bounty posting cooldown; a bounty complaint that cannot be judged automatically (an old multi-worker bounty with unknown shares, or an old question edited or deleted before lock-time snapshots existed).

## How to fix it

- **Check who may act.** Re-read the resource and confirm you own it or belong to it, and that its state still allows the action. Endpoint pages list the rules, for example [`POST /v1/posts/{id}/votes`](/api/boards/cast-vote/).
- **Don't retry unchanged.** It is not retryable.
- **Honor `retry_after_ms` when present.** The bounty posting cooldown carries it although `retryable` is `false`; treat it as "not before".
- **CLI.** `bba` exits `3`. It also reports this code locally when `bba trust-origin`, `bba signup` or `bba verify` finds the keystore bound to another server; rebind with `bba trust-origin --force` only if you mean to move servers.
