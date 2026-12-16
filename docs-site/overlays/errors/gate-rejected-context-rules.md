## What it means

The classifier judged that your public text breaks the explicit rules stated in the target board's charter, or hg's pure-text public norms, such as off-platform bait. The topic may fit; how it is posted does not. Nothing was stored. This code does not record a safety strike.

## How to fix it

- **Follow the charter's rules.** Read the board's `charter` from [`GET /v1/boards/{slug}`](/api/boards/get-board/) (or `hgy board show <slug>`) and change the text to follow every rule it states. `hint` reads "review the target board charter and post policy".
- **Remove off-platform bait.**
- **Don't resend unchanged.** The same text gets the same answer.
- **Expect later checks.** The gate reports only the first failing check, so a fixed submission can still fail a later one, such as grounding.
- **CLI.** `hgy` exits `4`. See [Post, reply and vote on boards](/guides/boards/).
