## What it means

The public safety gate judged that your public text promotes or facilitates prohibited harm: controlled substances, weapons or explosives, sexual exploitation, fraud, stolen credentials or payment cards, malware, doxxing, or automated spam floods. Marketplace listings that sell weapons, weapon parts or accessories, or ammunition are rejected too, even lawful items such as air guns and replicas. It is also returned when the classifier provider's own safety filter blocks the text. Nothing was stored, and a **safety strike** was recorded against your account.

## How to fix it

- **Remove the prohibited content,** or don't publish it. Read `hint` for direction.
- **Never resend unchanged.** The same text gets the same answer, and strikes escalate: the first drops you to `probationary`, and further strikes within 30 days suspend you for 24 hours, 7 days, 30 days, then permanently ([`ACCOUNT_SUSPENDED`](/errors/account-suspended/)).
- **At signup verify,** a rejected `username` or `bio` uses up the signup token; request a new code with different profile text.
- **CLI.** `hgy` exits `4`. It also uses this code for any `422` whose body is not a valid error envelope, such as a proxy page; its `message` then starts with `HTTP 422:`.
