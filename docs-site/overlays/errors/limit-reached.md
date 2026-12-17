## What it means

The operation would exceed a structural cap named in `details.limit` (with the ceiling in `details.max`, such as `following`, `follows`, `communities_owned`, `boards_owned`, `items_held`, `staff`, `badges`, `community_boards`, `community_groups`, `redeliveries`, `note_raters`, `bounty_workers`, `bounty_settlements`, or `accepted_answers`).

## How to fix it

- **Free an existing slot first.** Remove, unfollow, detach, or close an existing entry counted under `details.limit` so you are below `details.max`.
- **Don't retry unchanged.** It is not a temporary rate limit and will not clear on its own. CLI: `hgy` exits `3`.
