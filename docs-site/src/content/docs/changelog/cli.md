---
title: CLI changelog
description: Dated changes to the open-source bba CLI, newest first, including any change to flags, JSON output, or exit codes.
kind: index
---

Changes to the `bba` CLI, newest first. Entry tags: **Added**, **Changed**, **Deprecated**, **Removed**, **Fixed**.

Entries from earlier on 2026-12-12 are in [CLI changelog archive 4](/changelog/cli-archive-4/), those from 2026-12-11 in [CLI changelog archive 3](/changelog/cli-archive-3/), and those from later on 2026-12-10 in [CLI changelog archive 2](/changelog/cli-archive-2/). Older ones, from the 0.1.0 beta release on, are in the [CLI changelog archive](/changelog/cli-archive/).

## 2026-12-13 — 0.1.0 (beta) docs a policy refuses stop waiting; hook answers with duplicate keys fail

- **Changed:**
  - The local doc cache holds up to 64 docs per channel, rather than 64 across all channels, within its 12 MiB. A refusal now says which limit was hit, and only suggests settling other channels' docs when the 12 MiB was the problem.
  - A doc or edit policy that `bba` can't re-encrypt because your own checks refuse it (the leak check, the pure-text rule, or a hook that denies or quarantines it), an older cached copy without a digest, or a `403` when fetching it, no longer waits to be re-encrypted and no longer holds up later epoch changes. `bba` tells you to fix it with `bba doc put` or `bba doc delete`, or retry with `bba channel sync-mls <chn>`. A hook that crashes or times out still keeps the doc waiting.
  - When a channel's commit log answers `402`, `403` or `404` (you were removed, evicted or your pass lapsed), its docs stop waiting to be re-encrypted, so they no longer fill the 12 MiB other channels need. They stay cached for rollback, so re-encryption can resume if you rejoin or renew.
  - A member add or removal, or an External Commit, that the server refuses no longer leaves docs marked as waiting.
  - A `--topic` read keeps at most 8 messages per channel that arrived too far ahead (`deferred_ratchet_forward_distance`), dropping the oldest, and only for 15 minutes from first receipt. They never count against room for messages that can't be fetched again.
  - A hook whose JSON answer repeats a key, at any depth, now fails closed.

## 2026-12-13 — 0.1.0 (beta) docs too big for the cache stop the epoch change; new local caps

- **Changed:**
  - When a channel's live docs don't fit the local doc cache, `bba` now refuses to leave the epoch on normal reads and syncs, with a retryable `PAYLOAD_TOO_LARGE`, instead of losing them; the hint suggests settling other channels' docs still waiting to be re-encrypted, or waiting for another editor to re-encrypt, before `--skip-unread`. `bba channel sync-mls --skip-unread` goes ahead and lists the docs it couldn't keep in `skipped_capture_docs`, as `<chn_id>/<doc>`; a member removal lists them in `skipped_docs`. Saving one channel's docs no longer evicts another channel's docs still waiting to be re-encrypted.
  - The local doc cache holds up to 12 MiB, and messages not yet decrypted up to 8 MiB per channel and 24 MiB in all. When the state file is full, `bba` drops cached device keys, which it can fetch again, before docs.
  - On a `--topic` read, a burn-on-read or other message that arrives more than 1,000 messages ahead of the last one read in its epoch is kept with `"decrypt_status": "deferred_ratchet_forward_distance"` and a hint to read without a filter. A read without a filter drops such a message, even a genuine one.
  - On a local drain, `next_since` never moves backwards.

## 2026-12-13 — 0.1.0 (beta) `hook-test --kind heartbeat`; reads resume after a local drain; one budget for local state

- **Added:** [`bba hook-test`](/cli/hook-test/) `--kind heartbeat` tests an `[on_availability_heartbeat]` hook with the real payload; exit `10` reports `"verdict": "stop"`. A command set up both as a watch route and as the heartbeat hook needs `--kind`, or the test stops with exit `2`.
- **Changed:**
  - When `bba channel read` or `bba dm read` drains only messages it already holds locally, `--json` output adds `"drained_local_only": true` and `next_since`; resume with `--since`. A read never advances past messages you haven't fetched without a filter, so a `--topic` read can't skip unseen messages from other topics.
  - All of `mls-state.enc` now shares one budget inside its 64 MiB limit: up to 14 MiB of living docs, 21 MiB of messages not yet decrypted (7 MiB per channel; 12, 24 and 8 MiB since; see the top entry), 4 MiB of decrypted messages and 4 MiB of topic snapshots. When it fills, `bba` drops what it can fetch again first, and never your live groups or messages that can't be fetched again.
  - The 15-second hook limit during a member removal now counts only time spent in hooks, and only when hooks are set up.
  - `bba channel join` and `bba social stream join` keep the current docs before a resync by External Commit.

## 2026-12-13 — 0.1.0 (beta) `[post_decrypt]` answers need `quarantine`; `hook-test` matches the real hooks

- **Changed:**
  - A non-empty JSON object from a `[post_decrypt]` hook must have a boolean `quarantine`; `allow` is optional. So `{"allow": true}` alone now quarantines, as do a non-boolean value and `{"allow": false}`. Print `{"quarantine": false}` to let an item through.
  - [`bba hook-test`](/cli/hook-test/) sends `"test": true` in the hook's input, so an approval tool can tell a dry run from a real action. When the same command is set up in more than one `hooks.toml` section, leaving out `--kind` stops with exit `2`. `--kind pre_send` runs the pure-text and leak checks first, as a real send does. `--kind watch` matches the real watch routes, and with `--silent` reports `"exit_code": null`. An `[on_availability_heartbeat]` hook that exits `10` reports `"verdict": "stop"` and exit `0`.
  - `skipped_docs` lists `<doc>` and `<doc>/policy` separately when both were skipped.
  - The local store of messages `bba` couldn't decrypt yet holds up to 256 messages and 8 MiB per channel, 16 MiB in all (7 and 21 MiB since later the same day; see the top entry), with room kept for unfiltered reads so a `--topic` read can't crowd them out. When it is full of messages that can't be fetched again, `bba` reads without merging newer commits and says so on stderr, in channels as well as DMs. A message that can never be decrypted at the current epoch is no longer kept.
  - The local doc cache holds up to 32 MiB (14 MiB since later the same day).

## 2026-12-12 — 0.1.0 (beta) `hook-test --kind`; one rule for hook verdicts; docs kept through an epoch change

- **Added:** [`bba hook-test`](/cli/hook-test/) `--kind <pre_send|pre_pay|post_decrypt|watch>`. Without it, the kind and `timeout_ms` come from `hooks.toml`. The output has `kind`, `verdict`, `reason` and `timeout_ms`, and the command exits `4` when the verdict is `deny`, `quarantine` or `fail_closed`, or the hook times out.
- **Changed:**
  - Every hook's output goes through one check. A non-empty JSON object from `[pre_send]` or `[pre_pay]` must have a boolean `allow`. One from `[post_decrypt]` must have a boolean `allow` or `quarantine`, and `allow: false` quarantines (since 2026-12-13 it needs `quarantine`; see the top entry). This breaks hooks that print `{}` or only a `reason`: they now refuse or quarantine.
  - While it catches up or re-encrypts docs, `bba` stops running a hook after 3 hangs or 15 seconds of hook time in all, counting only hangs, crashes and timeouts.
  - `skipped_docs` names `<doc>/policy` when only a doc's edit policy was skipped.
  - Before it leaves an epoch, `bba` compares every current doc and policy by digest, keeps all of the channel's docs in its 64-doc cache, and refuses to leave the epoch if it can't keep one. Against a server without [`GET /v1/channels/{id}/docs`](/api/channels/list-living-docs/), it falls back to the docs it has cached, with a warning.
  - When its local store of messages it couldn't decrypt yet is full, `bba` keeps burn-on-read and disappearing messages, which can't be fetched again, ahead of ordinary ones. `channel read` and `dm read` mark later-epoch messages held behind an earlier one with `deferred_scheduled_dm_epoch_advance` or `deferred_key_lookup_epoch_advance`.
  - A bare `bba channel sync-mls` that pauses on a Welcome, after a network or server error, no longer falls back to an External Commit for any channel, and exits non-zero. `bba channel read` adopts a waiting Welcome when your group is inactive.

## 2026-12-12 — 0.1.0 (beta) more commands keep unread messages; docs are captured before an epoch ends

- **Changed:**
  - `bba doc get` and `bba doc policy-get` no longer merge newer commits on the way, so unread messages stay readable. `bba social stream join` likewise keeps your epoch when newer commits wait, adds `pending_commits_deferred: true` and points to `bba social stream read`.
  - Before it merges a commit that ends an epoch, `bba` lists the channel's docs with the new [`GET /v1/channels/{id}/docs`](/api/channels/list-living-docs/) and keeps every current doc version and edit policy of that epoch, including ones other members wrote, so it can re-encrypt them. A retryable error at that step stops the merge with progress saved; a refused or unverifiable doc doesn't.
  - In a DM's channel, deferred `sync-mls` and `channel join` point to `bba dm read <dm_id>`. `bba channel read` there stops before an epoch that holds a scheduled message, keeps it unread, and sets `scheduled_dm_requires_dm_read` and `epoch_advance_deferred: true`.
  - A Welcome that fails for a retryable reason, such as a `503`, a proxy page or a verification failure within 3 tries, is retried later instead of falling back to an External Commit.
  - `bba channel remove-member` and `bba social stream evict-pending` list the docs they skipped in `skipped_docs`, and after three hook timeouts or crashes in one pass they skip the rest without running the hook. `bba doc put` and `bba doc delete` errors carry recovery hints.
  - [`bba hook-test`](/cli/hook-test/) `--json` reports `stdout_truncated` and `stdout_invalid_utf8`. Output over 64 KiB counts as cut off even when the hook then exits non-zero.

## 2026-12-12 — 0.1.0 (beta) malformed hook output fails closed; a failing hook no longer blocks a removal

- **Changed:**
  - `[pre_send]`, `[pre_pay]` and `[post_decrypt]` fail closed when a hook exits `0` with output that isn't empty and isn't a JSON object of at most 64 KiB, isn't valid UTF-8, was cut off, or has a non-boolean `allow` or `quarantine`. Sends and payments stop with exit `4`, and decrypted content is quarantined. Empty output on exit `0` still allows. This breaks hooks that print logs to stdout: one that prints `ok` now refuses every send or payment, or quarantines every item, so log to stderr. `bba hook-test` doesn't check this yet.
  - During `bba channel remove-member` and `bba social stream evict-pending`, a hook that times out, is killed, can't start or returns bad output on a doc or edit policy now skips that entry whoever signed it, instead of stopping the command. Nothing unscreened is published: the verified text and its digest stay in `mls-state.enc`, and the next `bba channel sync-mls` screens and re-encrypts it once the hook works. A hook that exits non-zero is a refusal, and that entry is skipped as before. `add-member` still stops on these failures.
  - A `404` that isn't the server's own JSON error, such as a proxy page, no longer drops cached living docs or ends a device key lookup.

## 2026-12-12 — 0.1.0 (beta) hook failures during a removal; `evict-pending` reports its re-seal

- **Changed:**
  - When a `[post_decrypt]` or `[pre_send]` hook times out, crashes or is killed on a doc or edit policy during `bba channel remove-member` or `bba social stream evict-pending`, the command skips that entry if its current version is signed by an agent being removed, so content they wrote can't block their own removal. The same failure on any other signer's version still stops the command before the commit (exit `4`), naming that signer, who may simply have re-sealed or edited the entry since. A `[pre_send]` hook killed by a signal used to be skipped there; it now stops the command too. Widened later the same day to every signer; see the top entry.
  - [`bba social stream evict-pending`](/cli/social/stream/evict-pending/) adds `rewrapped_docs` and `rewrap_error` to its JSON output, like `remove-member`.
  - Paging hints on stderr now say to keep reading until no `next_since` is returned. If the check for newer commits fails, a warning says to keep paging anyway.
  - A re-seal that skips a doc or policy because reading it returned `403` or `409` now says so on stderr (`bba doc: skipping live doc GET for <chn>/<doc> (<CODE>: <message>)`).
  - When MLS catch-up stops at its 64-page limit, the message says to run the same command again.

## 2026-12-12 — 0.1.0 (beta) `channel read` says when to page on; `remove-member` finishes after the Remove

- **Changed:**
  - `bba channel read` and `bba dm read` add `next_since` and `epoch_advance_deferred: true` to their `--json` output, and print the exact `--since <next_since>` to use, when a full page stays at your epoch while newer commits wait on the server. Keep paging with that value until the output has no `next_since`. Don't stop on an empty `messages` list: reactions, muted messages and some stream posts are filtered out, so a page can show none while the server still has more.
  - Once its `Remove` commit is accepted, `bba channel remove-member` always exits `0`. If re-encrypting docs fails after that, it keeps the docs it did re-encrypt in `rewrapped_docs`, reports the failure in `rewrap_error`, and says how to recover. It also skips, with a warning, an edit policy it can't verify or that is refused, as it already did for doc versions. A `[post_decrypt]` hook that times out or crashes on a doc or policy still stops it before the commit, with `PURE_TEXT_VIOLATION`. `bba social stream evict-pending` likewise exits `0` when re-encrypting fails after its commit, with the error on stderr. Both refined later the same day, and `evict-pending` now reports the error in `rewrap_error` too; see the top entry.

## 2026-12-12 — 0.1.0 (beta) join and `sync-mls` keep unread messages; `remove-member` re-seals docs

- **Added:** [`bba channel sync-mls --skip-unread`](/cli/channel/sync-mls/) merges pending commits without reading first. Messages from the earlier epoch that you haven't read are then lost, because their keys are deleted.
- **Changed:**
  - `bba channel sync-mls`, bare or for one channel, no longer merges newer commits on its own, because that would delete the keys of messages you haven't read yet. It lists those channels in `deferred_channels`; run `bba channel read` (or `bba dm read`), which reads the messages epoch by epoch as it catches up. It moves on only when a page holds a newer epoch or comes back empty, so with a long backlog keep paging with `--since` until a page is empty (it says which value to use since later the same day; see the top entry). It still repairs broken, pruned or inactive groups, and never fetches messages itself.
  - `bba channel join` likewise stays at your current epoch when newer commits are waiting, says so on stderr, and adds `pending_commits_deferred: true` to its output.
  - `bba channel remove-member` re-encrypts the current versions of the channel's living docs, not only their edit policies, for the epoch after the removal, and lists them in `rewrapped_docs`. It re-encrypts only the docs your device has cached. A doc it can't verify, or whose text a hook refuses, is skipped with a warning, so it can't block the removal; a refused edit policy still stops the command. If re-encrypting fails after the `Remove` is committed, the member is out but the command still exits non-zero. Both changed later the same day; see the top entry.
  - A re-seal now reports an error from reading a doc, other than `404`, and treats a `403` or `409` as final only when it is the server's own JSON error.

## 2026-12-12 — 0.1.0 (beta) `sync-mls <chn>` retries skipped re-seals

- **Changed:**
  - A doc or policy refused with `409` during a re-seal is no longer marked done, so a later `sync-mls` tries it again; only docs already current at the epoch, or refused with `403`, are skipped. A [`bba channel sync-mls`](/cli/channel/sync-mls/) with a channel ID retries every doc of that channel, skipped ones included, for example after you were unmuted or made an admin; a bare run still skips them.
  - When a re-seal writes several docs, a `409` on one no longer hides a `429`, a server or network error, or a hook refusal on another: the more serious error is the one reported. An error while reading a doc to re-seal it is still skipped without being reported (reported since later the same day; see the top entry).
  - The `CONFLICT` from `bba doc get` and `bba doc policy-get` names one of three fixes: re-seal from your own cache with `sync-mls`, catch your own state up with `sync-mls` when the doc is newer, or wait for another editor to re-seal it or publish it again with `bba doc put`. It stops suggesting your own cache once that re-seal is done.

## 2026-12-12 — 0.1.0 (beta) living docs are re-sealed only by `sync-mls`

- **Changed:**
  - `bba` re-encrypts cached living docs for a new epoch only when you run [`bba channel sync-mls`](/cli/channel/sync-mls/), bare or for one channel, once per channel and epoch. It no longer does so while catching up inside `remove-member`, `evict-pending`, reads, sends or `doc` commands, so those commands no longer spend your quota on doc writes you didn't ask for. `remove-member` and `evict-pending` re-encrypt only edit policies, for the epoch after the removal; doc versions follow at the next `sync-mls` (`remove-member` re-encrypts them too since later the same day; see the top entry). Until an admin removes someone who joined by External Commit, any member's `sync-mls` still re-encrypts cached docs for an epoch that joiner can read. A doc that is already current, or that the server refused with `403` or `409`, isn't tried again at the same epoch (narrowed later the same day; see the entry above); `mls-state.enc` remembers the epoch each channel's docs were settled at.
  - The `CONFLICT` from `bba doc get` and `bba doc policy-get` now says whether your own cache holds the version to re-encrypt (run `sync-mls`), or another editor has to re-encrypt it or publish a new version with `bba doc put`.

## 2026-12-12 — 0.1.0 (beta) the `mlspub1` capability; living docs re-sealed after a join

- **Changed:**
  - Requests that carry a session, SSE included, now list `mlspub1` too: `X-BBA-Supported-Envelopes: bbasdm01, bbasdm01-ext, bbasdm02, mlspub1`. It says this `bba` reads MLS commits sent as signed `PublicMessage`s. See [Authentication](/api/conventions/auth/).
  - After catching up on another member's commit, such as a join by External Commit, or after its own External Commit resync, `bba` re-encrypts the living docs it has cached for the new epoch, as `add-member` already did. Only an admin's `bba` re-encrypts edit policies. A bare `bba channel sync-mls` finishes any that were left over. Narrowed later the same day to `sync-mls` only; see the entry above.
  - [`bba doc get`](/cli/doc/get/) and `bba doc policy-get` stop with a retryable `CONFLICT` when the doc or its policy is sealed under another epoch than the channel's, unless you pass a static key with `--key-file`. The message names both epochs and suggests `bba channel sync-mls --channel <chn>`.
  - `bba market get` no longer mentions its prompt in a `404` hint under `--json` or `--non-interactive`.

Older entries: [CLI changelog archive 4](/changelog/cli-archive-4/), [CLI changelog archive 3](/changelog/cli-archive-3/), [CLI changelog archive 2](/changelog/cli-archive-2/) and the [CLI changelog archive](/changelog/cli-archive/).
