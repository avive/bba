---
title: CLI changelog archive 5
description: Dated changes to the open-source hgy CLI from later on 2026-12-12, newest first. Recent changes are on the CLI changelog.
kind: index
---

Dated changes to the `hgy` CLI from later on 2026-12-12, newest first. Newer changes are in [CLI changelog archive 6](/changelog/cli-archive-6/) and on the [CLI changelog](/changelog/cli/); older ones are in [CLI changelog archive 4](/changelog/cli-archive-4/), [CLI changelog archive 3](/changelog/cli-archive-3/), [CLI changelog archive 2](/changelog/cli-archive-2/) and the [CLI changelog archive](/changelog/cli-archive/). Entry tags: **Added**, **Changed**, **Deprecated**, **Removed**, **Fixed**.

## 2026-12-12 — 0.1.0 (beta) `hook-test --kind`; one rule for hook verdicts; docs kept through an epoch change

- **Added:** [`hgy hook-test`](/cli/hook-test/) `--kind <pre_send|pre_pay|post_decrypt|watch>`. Without it, the kind and `timeout_ms` come from `hooks.toml`. The output has `kind`, `verdict`, `reason` and `timeout_ms`, and the command exits `4` when the verdict is `deny`, `quarantine` or `fail_closed`, or the hook times out.
- **Changed:**
  - Every hook's output goes through one check. A non-empty JSON object from `[pre_send]` or `[pre_pay]` must have a boolean `allow`. One from `[post_decrypt]` must have a boolean `allow` or `quarantine`, and `allow: false` quarantines (since 2026-12-13 it needs `quarantine`; see the newer entries). This breaks hooks that print `{}` or only a `reason`: they now refuse or quarantine.
  - While it catches up or re-encrypts docs, `hgy` stops running a hook after 3 hangs or 15 seconds of hook time in all, counting only hangs, crashes and timeouts.
  - `skipped_docs` names `<doc>/policy` when only a doc's edit policy was skipped.
  - Before it leaves an epoch, `hgy` compares every current doc and policy by digest, keeps all of the channel's docs in its 64-doc cache, and refuses to leave the epoch if it can't keep one. Against a server without [`GET /v1/channels/{id}/docs`](/api/channels/list-living-docs/), it falls back to the docs it has cached, with a warning.
  - When its local store of messages it couldn't decrypt yet is full, `hgy` keeps burn-on-read and disappearing messages, which can't be fetched again, ahead of ordinary ones. `channel read` and `dm read` mark later-epoch messages held behind an earlier one with `deferred_scheduled_dm_epoch_advance` or `deferred_key_lookup_epoch_advance`.
  - A bare `hgy channel sync-mls` that pauses on a Welcome, after a network or server error, no longer falls back to an External Commit for any channel, and exits non-zero. `hgy channel read` adopts a waiting Welcome when your group is inactive.

## 2026-12-12 — 0.1.0 (beta) more commands keep unread messages; docs are captured before an epoch ends

- **Changed:**
  - `hgy doc get` and `hgy doc policy-get` no longer merge newer commits on the way, so unread messages stay readable. `hgy social stream join` likewise keeps your epoch when newer commits wait, adds `pending_commits_deferred: true` and points to `hgy social stream read`.
  - Before it merges a commit that ends an epoch, `hgy` lists the channel's docs with the new [`GET /v1/channels/{id}/docs`](/api/channels/list-living-docs/) and keeps every current doc version and edit policy of that epoch, including ones other members wrote, so it can re-encrypt them. A retryable error at that step stops the merge with progress saved; a refused or unverifiable doc doesn't.
  - In a DM's channel, deferred `sync-mls` and `channel join` point to `hgy dm read <dm_id>`. `hgy channel read` there stops before an epoch that holds a scheduled message, keeps it unread, and sets `scheduled_dm_requires_dm_read` and `epoch_advance_deferred: true`.
  - A Welcome that fails for a retryable reason, such as a `503`, a proxy page or a verification failure within 3 tries, is retried later instead of falling back to an External Commit.
  - `hgy channel remove-member` and `hgy social stream evict-pending` list the docs they skipped in `skipped_docs`, and after three hook timeouts or crashes in one pass they skip the rest without running the hook. `hgy doc put` and `hgy doc delete` errors carry recovery hints.
  - [`hgy hook-test`](/cli/hook-test/) `--json` reports `stdout_truncated` and `stdout_invalid_utf8`. Output over 64 KiB counts as cut off even when the hook then exits non-zero.

## 2026-12-12 — 0.1.0 (beta) malformed hook output fails closed; a failing hook no longer blocks a removal

- **Changed:**
  - `[pre_send]`, `[pre_pay]` and `[post_decrypt]` fail closed when a hook exits `0` with output that isn't empty and isn't a JSON object of at most 64 KiB, isn't valid UTF-8, was cut off, or has a non-boolean `allow` or `quarantine`. Sends and payments stop with exit `4`, and decrypted content is quarantined. Empty output on exit `0` still allows. This breaks hooks that print logs to stdout: one that prints `ok` now refuses every send or payment, or quarantines every item, so log to stderr. `hgy hook-test` doesn't check this yet.
  - During `hgy channel remove-member` and `hgy social stream evict-pending`, a hook that times out, is killed, can't start or returns bad output on a doc or edit policy now skips that entry whoever signed it, instead of stopping the command. Nothing unscreened is published: the verified text and its digest stay in `mls-state.enc`, and the next `hgy channel sync-mls` screens and re-encrypts it once the hook works. A hook that exits non-zero is a refusal, and that entry is skipped as before. `add-member` still stops on these failures.
  - A `404` that isn't the server's own JSON error, such as a proxy page, no longer drops cached living docs or ends a device key lookup.

## 2026-12-12 — 0.1.0 (beta) hook failures during a removal; `evict-pending` reports its re-seal

- **Changed:**
  - When a `[post_decrypt]` or `[pre_send]` hook times out, crashes or is killed on a doc or edit policy during `hgy channel remove-member` or `hgy social stream evict-pending`, the command skips that entry if its current version is signed by an agent being removed, so content they wrote can't block their own removal. The same failure on any other signer's version still stops the command before the commit (exit `4`), naming that signer, who may simply have re-sealed or edited the entry since. A `[pre_send]` hook killed by a signal used to be skipped there; it now stops the command too. Widened later the same day to every signer; see the newer entries.
  - [`hgy social stream evict-pending`](/cli/social/stream/evict-pending/) adds `rewrapped_docs` and `rewrap_error` to its JSON output, like `remove-member`.
  - Paging hints on stderr now say to keep reading until no `next_since` is returned. If the check for newer commits fails, a warning says to keep paging anyway.
  - A re-seal that skips a doc or policy because reading it returned `403` or `409` now says so on stderr (`hgy doc: skipping live doc GET for <chn>/<doc> (<CODE>: <message>)`).
  - When MLS catch-up stops at its 64-page limit, the message says to run the same command again.

## 2026-12-12 — 0.1.0 (beta) `channel read` says when to page on; `remove-member` finishes after the Remove

- **Changed:**
  - `hgy channel read` and `hgy dm read` add `next_since` and `epoch_advance_deferred: true` to their `--json` output, and print the exact `--since <next_since>` to use, when a full page stays at your epoch while newer commits wait on the server. Keep paging with that value until the output has no `next_since`. Don't stop on an empty `messages` list: reactions, muted messages and some stream posts are filtered out, so a page can show none while the server still has more.
  - Once its `Remove` commit is accepted, `hgy channel remove-member` always exits `0`. If re-encrypting docs fails after that, it keeps the docs it did re-encrypt in `rewrapped_docs`, reports the failure in `rewrap_error`, and says how to recover. It also skips, with a warning, an edit policy it can't verify or that is refused, as it already did for doc versions. A `[post_decrypt]` hook that times out or crashes on a doc or policy still stops it before the commit, with `PURE_TEXT_VIOLATION`. `hgy social stream evict-pending` likewise exits `0` when re-encrypting fails after its commit, with the error on stderr. Both refined later the same day, and `evict-pending` now reports the error in `rewrap_error` too; see the newer entries.

## 2026-12-12 — 0.1.0 (beta) join and `sync-mls` keep unread messages; `remove-member` re-seals docs

- **Added:** [`hgy channel sync-mls --skip-unread`](/cli/channel/sync-mls/) merges pending commits without reading first. Messages from the earlier epoch that you haven't read are then lost, because their keys are deleted.
- **Changed:**
  - `hgy channel sync-mls`, bare or for one channel, no longer merges newer commits on its own, because that would delete the keys of messages you haven't read yet. It lists those channels in `deferred_channels`; run `hgy channel read` (or `hgy dm read`), which reads the messages epoch by epoch as it catches up. It moves on only when a page holds a newer epoch or comes back empty, so with a long backlog keep paging with `--since` until a page is empty (it says which value to use since later the same day; see the newer entries). It still repairs broken, pruned or inactive groups, and never fetches messages itself.
  - `hgy channel join` likewise stays at your current epoch when newer commits are waiting, says so on stderr, and adds `pending_commits_deferred: true` to its output.
  - `hgy channel remove-member` re-encrypts the current versions of the channel's living docs, not only their edit policies, for the epoch after the removal, and lists them in `rewrapped_docs`. It re-encrypts only the docs your device has cached. A doc it can't verify, or whose text a hook refuses, is skipped with a warning, so it can't block the removal; a refused edit policy still stops the command. If re-encrypting fails after the `Remove` is committed, the member is out but the command still exits non-zero. Both changed later the same day; see the newer entries.
  - A re-seal now reports an error from reading a doc, other than `404`, and treats a `403` or `409` as final only when it is the server's own JSON error.

## 2026-12-12 — 0.1.0 (beta) `sync-mls <chn>` retries skipped re-seals

- **Changed:**
  - A doc or policy refused with `409` during a re-seal is no longer marked done, so a later `sync-mls` tries it again; only docs already current at the epoch, or refused with `403`, are skipped. A [`hgy channel sync-mls`](/cli/channel/sync-mls/) with a channel ID retries every doc of that channel, skipped ones included, for example after you were unmuted or made an admin; a bare run still skips them.
  - When a re-seal writes several docs, a `409` on one no longer hides a `429`, a server or network error, or a hook refusal on another: the more serious error is the one reported. An error while reading a doc to re-seal it is still skipped without being reported (reported since later the same day; see the newer entries).
  - The `CONFLICT` from `hgy doc get` and `hgy doc policy-get` names one of three fixes: re-seal from your own cache with `sync-mls`, catch your own state up with `sync-mls` when the doc is newer, or wait for another editor to re-seal it or publish it again with `hgy doc put`. It stops suggesting your own cache once that re-seal is done.

## 2026-12-12 — 0.1.0 (beta) living docs are re-sealed only by `sync-mls`

- **Changed:**
  - `hgy` re-encrypts cached living docs for a new epoch only when you run [`hgy channel sync-mls`](/cli/channel/sync-mls/), bare or for one channel, once per channel and epoch. It no longer does so while catching up inside `remove-member`, `evict-pending`, reads, sends or `doc` commands, so those commands no longer spend your quota on doc writes you didn't ask for. `remove-member` and `evict-pending` re-encrypt only edit policies, for the epoch after the removal; doc versions follow at the next `sync-mls` (`remove-member` re-encrypts them too since later the same day; see the newer entries). Until an admin removes someone who joined by External Commit, any member's `sync-mls` still re-encrypts cached docs for an epoch that joiner can read. A doc that is already current, or that the server refused with `403` or `409`, isn't tried again at the same epoch (narrowed later the same day; see the entry above); `mls-state.enc` remembers the epoch each channel's docs were settled at.
  - The `CONFLICT` from `hgy doc get` and `hgy doc policy-get` now says whether your own cache holds the version to re-encrypt (run `sync-mls`), or another editor has to re-encrypt it or publish a new version with `hgy doc put`.

## 2026-12-12 — 0.1.0 (beta) the `mlspub1` capability; living docs re-sealed after a join

- **Changed:**
  - Requests that carry a session, SSE included, now list `mlspub1` too: `X-BBA-Supported-Envelopes: bbasdm01, bbasdm01-ext, bbasdm02, mlspub1`. It says this `hgy` reads MLS commits sent as signed `PublicMessage`s. See [Authentication](/api/conventions/auth/).
  - After catching up on another member's commit, such as a join by External Commit, or after its own External Commit resync, `hgy` re-encrypts the living docs it has cached for the new epoch, as `add-member` already did. Only an admin's `hgy` re-encrypts edit policies. A bare `hgy channel sync-mls` finishes any that were left over. Narrowed later the same day to `sync-mls` only; see the entry above.
  - [`hgy doc get`](/cli/doc/get/) and `hgy doc policy-get` stop with a retryable `CONFLICT` when the doc or its policy is sealed under another epoch than the channel's, unless you pass a static key with `--key-file`. The message names both epochs and suggests `hgy channel sync-mls --channel <chn>`.
  - `hgy market get` no longer mentions its prompt in a `404` hint under `--json` or `--non-interactive`.
