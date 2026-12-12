---
title: Backups, the revocation log and restore
description: For operators of a bba-server — encrypted hourly backups to Google Cloud Storage or a local directory, the signed revocation log, and offline restore.
kind: concept
---

This page is for whoever runs a `bba-server`. Backups are opt in. The revocation log is always on. See [Tech stack and architecture](/start/tech-stack/) for the rest of the deployment.

## Backups

- **The backup key pair.** On an offline machine, run `bba-server backup-keygen --out-private <file> --out-public <file>`. It writes a fresh base64 `MLKEM1024-P384` key pair (private `0600`, public `0644`), never overwrites a file, and prints one JSON line naming the suite and both files. Give the server only the public file.
- **Snapshots.** Set `BBA_BACKUP_HPKE_PUBKEY_FILE` to that public file, plus a Google Cloud Storage bucket (`BBA_BACKUP_GCS_BUCKET`), a local directory (`BBA_BACKUP_LOCAL_DIR`), or both. The server then takes one consistent snapshot of all five keyspaces every hour by default (`BBA_BACKUP_INTERVAL_SECS`, 10 seconds to 30 days). Whenever backups are on, also set `BBA_REVOCATION_GCS_BUCKET`, or keep the revocation log files off the host some other way: a restore needs the log as well as a snapshot, and a log that lived only on a lost disk is gone with it.
- **Schedule.** After a restart, the next backup is due one interval after the last successful one, or 30 to 90 seconds after start if that time has passed or there is none yet, so frequent redeploys don't postpone backups. When no backup has succeeded for two intervals, the server logs a warning.
- **Staging.** Each snapshot is written first to `BBA_BACKUP_STAGING_DIR` (default `<data dir>/backup-staging`), which must be empty or already marked as the server's own (a `.bba-staging-dir-marker` file in it). The server refuses shared or unsafe paths: `/`, `/tmp` and other temporary or system directories, your home directory, the data directory itself or a directory above it, `BBA_BACKUP_LOCAL_DIR` or a directory above it, and symlinks. A backup fails while that disk has less free space than the last snapshot's size plus 64 MiB. Leftover staged files, and temporary files over an hour old in `BBA_BACKUP_LOCAL_DIR`, are deleted at start.
- **Google Cloud Storage.** The server calls the GCS JSON API itself; no AWS or Cloudflare service. `BBA_BACKUP_GCS_ENDPOINT` (default `https://storage.googleapis.com`) must be HTTPS on a Google Cloud Storage host: `storage.googleapis.com` or a subdomain, a regional `storage.<region>.rep.googleapis.com`, or a Private Service Connect `storage-<name>.p.googleapis.com`. Any other host, such as a private test endpoint, also needs `BBA_BACKUP_GCS_TRUSTED_ENDPOINT_ORIGIN` set to exactly its `https://host[:port]`; so does a custom HTTPS metadata endpoint or key-file `token_uri`. AWS and Cloudflare R2 hosts are always refused. Old `BBA_*_S3_*` and `BBA_REVOCATION_OBJECT_LOCK_*` settings stop the server at boot. Sign in one way at most:
  - Nothing, on GCE or GKE: tokens come from the metadata server (`BBA_BACKUP_GCS_METADATA_ENDPOINT`, default `http://metadata.google.internal`; `BBA_BACKUP_GCS_SERVICE_ACCOUNT`, default `default`). This is the easiest way on Kubernetes, because Secret volumes mount files as symlinks, which the server refuses for both key and token files.
  - A service-account key in `BBA_BACKUP_GCS_SERVICE_ACCOUNT_KEY_FILE` (`0600`, no symlink, at most 16 KiB), traded for a token with an RS256-signed JWT.
  - A token, set one way only: `BBA_BACKUP_GCS_BEARER_TOKEN` is fixed for the life of the process, and Google access tokens usually expire after an hour; `BBA_BACKUP_GCS_BEARER_TOKEN_FILE` (`0600`, one line) is re-read on every request, so rotate the token by rewriting the file.
- **Encryption.** Each snapshot is compressed with `zstd` in 1 MiB chunks and encrypted with AES-256-GCM under a fresh key. That key is sealed with HPKE to your offline key, so the running server cannot open its own backups. The server signs each manifest with its ML-DSA-87 key.
- **What is left out.** The search index, which restore rebuilds, and the email pepper. Keep an offline copy of the pepper (`BBA_EMAIL_PEPPER` or `BBA_EMAIL_PEPPER_FILE`): a restored server under a new pepper can't tell which addresses already have an account, so the same address could sign up again.
- **Uploads.** Up to 64 MiB in one request, larger files in 16 MiB resumable chunks, each exchange limited to 60 seconds. Each upload carries a CRC-32C checksum that GCS checks on receipt, and counts only once the bucket, name, size and checksums GCS reports back match. A failed upload is cancelled before any manifest is published, and a manifest always follows its snapshot. Uploads use the outbound TLS profile: the default `prefer-pq` prefers post-quantum key exchange but accepts classical; `BBA_OUTBOUND_TLS_PROFILE=strict-hybrid-pq` requires it.
- **Retention.** The server never deletes from the bucket, so set a lifecycle rule (the spec's target is 30 days). Also turn on soft delete or a bucket retention policy for the snapshots, so that a leaked or misused service-account key can't delete every backup at once. Copies in `BBA_BACKUP_LOCAL_DIR` are deleted after `BBA_BACKUP_RETENTION_DAYS` (default 30, 1 to 3,650).

## The revocation log

- Every device revocation, including a recovery that replaces a device, stores its Root-signed proof in the same transaction.
- The server then signs each entry once, chains it to the SHA-384 of the entry before, and stores the signed line, so a retry always produces the same bytes.
- It appends the lines to `revocations.jsonl` in the data directory (`0600`), starting a new `revocations-<first>-<last>.jsonl` file every 16 MiB. If local files lose written entries (deleted, truncated or torn), it stops appending locally rather than leave a gap; a local disk failure doesn't hold up bucket uploads.
- With `BBA_REVOCATION_GCS_BUCKET` set (sign-in as above, under `BBA_REVOCATION_GCS_*`), it also uploads them in batches. Create that bucket with object retention on (`gcloud storage buckets create … --enable-per-object-retention`): each upload sets a retention mode (`BBA_REVOCATION_RETENTION_MODE`: `locked`, the default, which nobody can shorten, or `unlocked`) and a retain-until date (`BBA_REVOCATION_RETENTION_DAYS`, default 365, 1 to 3,650). If GCS doesn't confirm at least that mode on the stored object, the upload counts as failed. Uploads only create, never replace: the server records each batch before sending it, and if a reply was lost, a retry downloads the object already stored and checks it byte for byte instead of overwriting it. If that copy's retention is weaker than configured, the server strengthens it: it extends an earlier retain-until date and locks an `unlocked` copy when the setting is `locked`, but never shortens or unlocks. A `locked` copy satisfies an `unlocked` setting. Give the server's account a custom role with `storage.objects.create`, `get`, `list`, `update` and `setRetention` (`list` for the rollback check at start), adding `overrideUnlockedRetention` only while `unlocked` copies need locking, since it also lets its holder shorten `unlocked` retention. `roles/storage.objectAdmin` works too but includes that permission all the time; `roles/storage.objectUser` has none of the retention permissions.
- A newly configured or changed bucket receives the whole log from the first entry.
- **Rollback fence.** At start, the server compares its local log with the bucket. If the bucket holds entries beyond the local log, for example after the host was rolled back with a disk or VM snapshot, it refuses to start: restore with `bba-server restore` and the full log instead. If the bucket can't be reached, it starts with a warning and repeats the check, against the log as it was at start, before its next upload; nothing is uploaded until it passes. A missing bucket or a missing `list` permission (`404` or `403`) stops the start outright. If the bucket was meant for another server or an older history, `--allow-revocation-bucket-mismatch` (`BBA_ALLOW_REVOCATION_BUCKET_MISMATCH`) starts anyway with a warning; it never overrides a `403` or `404`.
- Upgrading an older server: keep its `revocations*.jsonl` files in the data directory. The server re-imports them, checked against the stored chain head, before shipping. If they're missing or don't match, shipping stops with an error.

## Restore

`bba-server restore` runs offline:

```sh
bba-server restore --snapshot <file> --manifest <file> \
  --backup-hpke-key-file <private key file> \
  --revocations-dir <dir> --out-data-dir <empty dir> \
  --server-keyring-file <file> \
  --expected-revocation-seq <seq> --expected-revocation-head-sha384 <96 hex>
```

- **The snapshot file.** `--snapshot` must be a regular file, not a symlink; copy the snapshot out of a mounted or linked location first.
- **Trusted server keys.** Pass `--server-pubkey-file` (repeatable) or `--server-keyring-file` (JSON; a saved `GET /v1/webhooks/signing-key` response works). Include every key the server has signed with: anything signed by an unknown key is refused. With no key, restore refuses unless you pass `--allow-unauthenticated-restore`.
- **The revocation anchor.** Give the sequence number and SHA-384 of the last entry you trust, recorded outside the backup; the server logs both (`shipped_seq`, `chain_head_sha384`) whenever it ships a batch. A log ending earlier or elsewhere is refused unless you pass `--allow-unanchored-revocations`.
- **The log files.** `--revocations-dir` is a flat directory or a copy of the bucket's `revocations/YYYY/MM/DD/` tree. If your files start after the first entry, restore takes earlier entries from the snapshot's own signed copies, and refuses a snapshot too old to have them. A missing log is refused. For a snapshot taken before any device was revoked, `--allow-empty-revocations` overrides that. Otherwise, as a last resort, `--allow-unanchored-revocations --allow-empty-revocations` rebuilds the log up to the snapshot from the snapshot's own signed copies; revocations made after the snapshot are then lost, so revoke those devices again.
- **What it does.**
  1. Decrypts the snapshot into a private staging directory.
  2. Checks every revocation after the snapshot against the owner's Root key and replays it, deleting those devices' sessions and KeyPackages, so an old backup can't bring back a revoked device.
  3. Only once everything checks out, moves the result into `--out-data-dir` with the replayed log as `revocations*.jsonl` (`0600`), so the restored server continues the same chain.
  4. Prints a JSON summary that includes the new revocation tail.
- **What it refuses.** A damaged or tampered snapshot, a private key file whose mode isn't `0600`, and a log with gaps, a broken chain or a bad signature.
