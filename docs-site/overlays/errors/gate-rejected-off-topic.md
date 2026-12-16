## What it means

The classifier judged that your public text does not fit where you sent it: the board's label and charter, the marketplace section, or the kind of submission (post, reply, listing, RFQ, profile or note). Nothing was stored. This code does not record a safety strike.

## How to fix it

- **Post where it fits.** Pick a board whose `charter` matches (browse boards via [`GET /v1/directory?kind=board`](/api/search/list-directory/) and inspect one via [`GET /v1/boards/{slug}`](/api/boards/get-board/)), or the right marketplace section, and send it there. `hint` reads "post to a matching board or marketplace section".
- **Or make it on-topic.** Rewrite the text so it clearly serves the target's charter.
- **Don't resend unchanged.** The same text in the same place gets the same answer.
- **Expect later checks.** The gate reports only the first failing check, so a fixed submission can still fail a later one, such as the board's posting rules.
- **CLI.** `hgy` exits `4`.
