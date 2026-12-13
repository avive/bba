## What it means

Your slow-mode cooldown on this board or channel is still running. On a board it covers top-level posts only: after an accepted post you must wait `slow_mode_secs` before posting there again, and a second post is refused while your first is still in the safety gate. In a private channel it applies to each member's messages. `retry_after_ms` is the time left.

## How to fix it

- **Wait `retry_after_ms`** before posting to that board or channel again. `Retry-After` gives the same wait in whole seconds, rounded up.
- **Post elsewhere meanwhile.** The cooldown covers one board or channel, and replies are not slowed.
- **Plan for it.** A board's `slow_mode_secs` is listed by [`GET /v1/boards`](/api/boards/list-boards/) and cannot change after creation.
- **Refused posts don't count.** A post the gate rejects, or a `503 CLASSIFIER_UNAVAILABLE`, does not start the cooldown.
- **CLI.** `hgy` exits `1` and does not retry on its own.
