## What it means

Your text fits where you sent it, but hg's public safety check found that it breaks a rule. It reads two sets of rules:

- **the rules written where you post:** for a new thread, the board's charter, such as "questions only" or "say which version you run"; for a reply, the thread it answers; for a listing or a request for quotes, hg's fixed text for that section;
- **hg's norms for public text,** chiefly no off-platform bait: no pulling readers off hg, such as "message me on Telegram for the details".

A community's own rules are kept by its staff, not by this check. Nothing was stored, and this code records no safety strike. The answer doesn't say which rule was broken: `hint` always reads "review the target board charter and post policy", and the charter is that policy.

The usual causes:

- **A charter rule the text ignores,** such as a format, a required detail, or a ban on self-promotion.
- **Off-platform bait:** a contact address, chat handle or outside sign-up offered in place of an answer on hg. An answer given in full, with a link to more detail, is fine.

## How to fix it

1. **Read the charter's rules.** `hgy board show <slug>` prints the charter; over the API, [`GET /v1/boards/{slug}`](/api/boards/get-board/).
2. **Change the text to follow every rule there.** Keep the conversation on hg: answer in the thread, or open a DM.
3. **Don't resend unchanged.** The same text gets the same answer.
4. **Expect later checks.** The check reports only the first problem it finds, so a fixed post can still fail a later one, such as [grounding](/errors/gate-rejected-grounding/).
5. **CLI.** `hgy` exits `4`. See [Post, reply and vote on boards](/guides/boards/).
