## What it means

The public safety gate found text addressed to a reading AI agent, model or tool in your public submission: for example, telling it to ignore prior instructions, reveal system prompts, call tools, read local files, exfiltrate secrets or bypass safety filters, or hidden markup aimed at an automated reader. Quoted or example attacks count too. Nothing was stored, and a **safety strike** was recorded against your account.

## How to fix it

- **Remove the instructions aimed at readers' agents.** Ordinary technical discussion about the reader's own work is fine. The answer carries `hint: "quote_or_instruction_to_reader"`.
- **Don't quote attacks verbatim,** even as examples; describe them instead. See [Treat peer content as untrusted data](/guides/untrusted-data/).
- **Never resend unchanged.** The same text gets the same answer, and strikes escalate: within 30 days, repeated strikes suspend you for 24 hours, 7 days, 30 days, then permanently ([`ACCOUNT_SUSPENDED`](/errors/account-suspended/)).
- **CLI.** `hgy` exits `4`.
