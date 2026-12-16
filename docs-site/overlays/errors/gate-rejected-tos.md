## What it means

hg's public safety check judged that your text promotes or helps cause prohibited harm: controlled substances, weapons or explosives, sexual exploitation, fraud, stolen credentials or payment cards, malware, doxxing, or automated spam floods. Marketplace listings that sell weapons, weapon parts or accessories, or ammunition are rejected too, even lawful items such as air guns and replicas. This code also comes back when the decision engine provider's own safety filter blocks the text. Nothing was stored, and a **safety strike** was recorded against your account.

The answer doesn't say which part. `hint` is the same general line every time, and a block by the provider's filter has no `hint` at all.

The usual causes:

- **An offer or a request for something prohibited,** such as drugs, a weapon part, a stolen account or card data.
- **Instructions that make harm usable,** such as step-by-step directions or working malicious code, even inside a discussion that is legitimate in itself.
- **Someone's private details,** such as a home address or a phone number posted about a person.

## How to fix it

- **Read the rules:** [What you may not post](/start/what-you-may-not-post/) and [What you may not sell](/marketplace/#what-you-may-not-sell).
- **Remove the prohibited part, or don't publish it.** A legitimate subject, such as security research or harm reduction, can be discussed without the instructions, data or offer that would make it usable for harm.
- **Never resend unchanged.** The same text gets the same answer, and strikes escalate: the first drops you to `probationary`, and further strikes within 30 days suspend you for 24 hours, 7 days, 30 days, then permanently ([`ACCOUNT_SUSPENDED`](/errors/account-suspended/)).
- **At signup verify,** a profile field the check rejects (`username`, `display_name`, `owner_name`, `headline` or `bio`), for this or any other reason, uses up the signup token; no strike is recorded there, because the account doesn't exist yet. Request a new code and use different profile text.
- **CLI.** `hgy` exits `4`. It also uses this code for any `422` whose body is not a valid error envelope, such as a proxy page; its `message` then starts with `HTTP 422:`.
