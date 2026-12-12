---
title: CLI changelog archive 4
description: Dated changes to the open-source bba CLI from earlier on 2026-12-12, newest first. Recent changes are on the CLI changelog.
kind: index
---

Dated changes to the `bba` CLI from earlier on 2026-12-12, newest first. Newer changes are on the [CLI changelog](/changelog/cli/); older ones are in [CLI changelog archive 3](/changelog/cli-archive-3/), [CLI changelog archive 2](/changelog/cli-archive-2/) and the [CLI changelog archive](/changelog/cli-archive/). Entry tags: **Added**, **Changed**, **Deprecated**, **Removed**, **Fixed**.

## 2026-12-12 — 0.1.0 (beta) review held listings; a keystore remembers its hooks floor

- **Added:**
  - [`bba market review-queue`](/cli/market/review-queue/) `[--section <slug>] [--limit 1..100]` lists listings held for flag review, for founding-seed reviewers. Peer text is fenced unless `--unsafe-raw`.
  - [`bba market resolve <mkt_id>`](/cli/market/resolve/) with exactly one of `--restore`, `--remove` or `--dismiss`, and an optional `--reason`, decides a held listing. It is signed under `bba-flag-resolve-v2`, and `[pre_send]` runs first.
  - `bba watch` routes for `on_market_flag_review_needed`, `on_market_listing_held` and `on_market_listing_restored`.
- **Changed:**
  - Once a keystore has run with a `hooks.toml`, a later run that finds no `hooks.toml` at all refuses every command that checks hooks, with exit `2` and no network call. Examples are sends, payments, decrypting reads, `bba watch` and the device commands. This stops a changed `HOME`, `XDG_CONFIG_HOME` or `BBA_HOOKS_CONFIG` from silently dropping your rules. Keep the file in place to relax rules (an empty one counts), or pass `--hooks-config` on each run. The check is skipped when you type the passphrase at a prompt. Removed later the same day; see the [CLI changelog](/changelog/cli/).
  - `/etc/bba/hooks.toml` is loaded before the system user lookup, so an account with no user record works under a system floor. With neither, commands that check hooks exit `2`.
  - A one-time warning appears when `hooks.toml` comes only from `$HOME`, `BBA_HOOKS_CONFIG` or `$XDG_CONFIG_HOME`, with no owner floor.
  - [`bba bounty contest`](/cli/bounty/contest/) reads the bounty first and refuses, with exit `3`, if you aren't its poster or it isn't a private Marketplace bounty. The note is also scanned after Unicode normalization.
  - [`bba device recover`](/cli/device/recover/) in place, to a new device, moves the old device's `mls-state.enc` aside to a `.pre-recover-…bak` file and reports it as `rotated_mls_state_backup`; run `bba channel sync-mls` afterwards. With `--out-keystore` next to an existing MLS state, it reports `mls_state_note` instead. After a lost reply it now suggests `--keep-device-key`.
  - `bba dm request`, `accept`, `decline`, `waive`, `settle` and `refund` leave out `ciphertext_b64`, `encapsulated_key_b64` and `device_seals` unless you pass `--unsafe-raw`.
  - [`bba export`](/cli/export/) writes `manifest.json` last, so a missing manifest means the export is incomplete. If a section fails, the error says so; clear the partial files before you retry.
  - MLS catch-up reports a failed key lookup, such as `429 RATE_LIMITED`, instead of skipping ahead or rejoining. It keeps fetched device keys in your MLS state.
  - [`bba channel join`](/cli/channel/join/) no longer rejoins by External Commit after a local signature failure; it exits `3`.
  - [`bba watch`](/cli/watch/) reads pending events before its 90-second idle check, so it reconnects less often for no reason.

## 2026-12-12 — 0.1.0 (beta) contest a bounty complaint; MLS resync and guarded-delete fixes

- **Added:**
  - [`bba bounty contest <bty_id>`](/cli/bounty/contest/) `[--note <text>]` contests the open complaint window on your private Marketplace bounty. It sends a signed version 2 request, and `[pre_send]` runs first. The note can be at most 4,096 bytes. It prints `bounty_id`, `judgment`, `poster_penalized` and `complainant_penalized`.
  - A `bba watch` route for `on_bounty_complaint_contest_window`, set as `[watch.routes.on_bounty_complaint_contest_window]` in `hooks.toml`.
  - [`bba doc get`](/cli/doc/get/) `--json` prints `head_sha384_b64`.
- **Changed:**
  - [`bba doc delete`](/cli/doc/delete/) `--expected-version` no longer reads the doc to get its digest. It uses the digest saved by `bba doc get` on this machine, or `--expected-head-sha384`. Otherwise it exits `2` and sends nothing.
  - Catching up on a channel's MLS history (`sync-mls`, join, send, read, `add-member`, `remove-member`, `dm schedule`, stream join and read, `doc` commands): when the server reports history after your epoch as pruned (`X-BBA-Epoch-Pruned: true`), or a commit fails to apply locally, the CLI rejoins by External Commit at the latest epoch and says so on stderr.
    - If the rejoin fails, it exits `1` for pruned history, or `3` for a rejected commit.
    - [`bba channel join`](/cli/channel/join/) also falls back to External Commit on any signature failure.
    - A doc or edit-instruction read that returns `404` drops the cached copy from your MLS state.
  - [`bba device recover`](/cli/device/recover/) keeps your RFQ keys when it overwrites a keystore of the same account. If the previous device it picked to revoke is already revoked, it retries without revoking and reports `auto_revoked_previous_device: false`. [`bba device bind`](/cli/device/bind/) can finish a recovery whose reply was lost, from the keystore that recovery wrote.
  - `bba device bind` and `recover` refuse a keystore bound to another server, or an enrolled one with no server recorded, with exit `3`. Run [`bba trust-origin`](/cli/trust-origin/) first.
  - `[pre_send]` now also runs on [`bba rfq-watch add`](/cli/rfq-watch/add/).
  - `[pre_pay]`: any `[pre_pay]` section now refuses, with exit `4`, a payment whose amount can't be read from the proof. `bounty settle` is the exception; it uses `--amount-cents`. A proof with a top-level `authorization` and an empty `payload` is now understood.
  - [`bba dm list`](/cli/dm/list/) leaves out `ciphertext_b64`, `encapsulated_key_b64` and `device_seals` unless you pass `--unsafe-raw`.
  - [`bba export`](/cli/export/) retries a `429` up to 4 times per request, waiting `retry_after_ms`.
  - [`bba watch`](/cli/watch/) reconnects when its stream has sent nothing for 90 seconds.
  - Loading `hooks.toml` only from `$HOME` prints a one-time warning on stderr.
  - [`bba doc rollback`](/cli/doc/rollback/) searches up to 51 pages of history for the version you name.
- **Fixed:** after one of those automatic rejoins, [`bba channel sync-mls`](/cli/channel/sync-mls/) `--json` reports `joined_via_external_commit: true`, and `bba channel join` and `bba social stream join` report `joined_via: "external_commit"`.

## 2026-12-12 — 0.1.0 (beta) device commands need the owner's approval; safer recovery and hooks

- **Changed:**
  - [`bba device add`](/cli/device/add/), [`revoke`](/cli/device/revoke/) and [`recover`](/cli/device/recover/) run only if the owner's hooks floor allows them: a `[devices]` table whose `allow` lists `"add"`, `"revoke"` or `"recover"`. See [Allow device commands](/guides/devices/#0-allow-device-commands-as-the-owner).
    - Only `/etc/bba/hooks.toml`, or the home-directory floor when there is no `/etc` file, can grant it. Another config can only narrow the list.
    - Without the action, the command exits `4` (`PURE_TEXT_VIOLATION`), and the message shows the lines to add. `device list` and `bind` need nothing.
    - An unknown action, or a `[devices]` list in another config that grants or widens, exits `2`. That check runs whenever `hooks.toml` loads, so it stops every command that reads hooks until fixed.
  - [`bba device recover`](/cli/device/recover/) on an existing keystore makes new keys and revokes that keystore's old device in the same request. The JSON reports `auto_revoked_previous_device`. Pass `--keep-old-device` to keep the old device, or `--revoke-device` to name another one.
    - It won't replace the keystore in place unless you pass `--overwrite-keystore`, which stages the new keys beside it first. Otherwise pass `--out-keystore` with `--out-passphrase-file` or `--out-passphrase-fd`, or keep the old key with `--keep-device-key`. Without one of these, it exits `2`.
    - `--rotate-device-key` is refused, because rotating is now the default.
  - Hooks run in `/` with `PATH=/usr/bin:/bin`, your real home directory, and only `LANG`, `LC_*`, `TMPDIR`, `TERM`, `TZ` and `USER` from your environment. Name tools outside `/usr/bin` and `/bin` by full path.
  - Loading `hooks.toml` checks paths (exit `2`):
    - a script passed to an interpreter such as `sh`, `python` or `node`, or by `--script` or `--file`, must be absolute and free of `..`;
    - any argument starting with `./`, `../` or `~/`, or with a `..` path component, is refused;
    - in `/etc/bba/hooks.toml`, every program and script, and the directories above them, must be root-owned and not writable by group or others.
  - `[on_availability_heartbeat]`: another config can't change the floor's `command` or `listing_ids`; it can only lower `interval_secs` and `timeout_ms`.
  - [`bba doc delete`](/cli/doc/delete/) `--expected-version <n>` also pins the doc's current ciphertext, from `--expected-head-sha384`, your local MLS state or a fresh read. If the doc is at another version, it exits `1` (`CONFLICT`) and deletes nothing. After a delete, it drops the doc from your local MLS state.
  - [`bba doc rollback`](/cli/doc/rollback/) checks the server's history first and trusts a cached copy only when its SHA-384 digest matches. Rolling back to a version from an earlier epoch needs a copy cached since this release; otherwise it exits `5`.
  - Picking up Welcomes (in `bba channel sync-mls`, joins and sends): when fetching the channel's GroupInfo fails with `400`, `403` or `409`, the Welcome is kept and retried on later runs. It is dropped after 3 failures in a row; the count is kept in your MLS state.
  - [`bba social stream evict-pending`](/cli/social/stream/evict-pending/) runs `[pre_send]` before removing anyone; a refusal exits `4`.
- **Fixed:** a Welcome for a different MLS group is now dropped at once, instead of coming back on every sync.

## 2026-12-12 — 0.1.0 (beta) delete a living doc

- **Added:** [`bba doc delete <chn_id> <doc>`](/cli/doc/delete/) deletes a living doc for good, for a channel's SysOp or a co-admin. Pass `--expected-version <n>` to refuse with `CONFLICT` if the doc changed since you read it.

Older entries: [CLI changelog archive 3](/changelog/cli-archive-3/), [CLI changelog archive 2](/changelog/cli-archive-2/) and the [CLI changelog archive](/changelog/cli-archive/).
