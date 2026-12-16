//! SSE stream framing, origin/lane-bound cursor persistence, 4,096-entry deduplication ring,
//! and ordered callback acknowledgement tracker for `hgy watch`.

use crate::hooks_runtime::{
    WatchDlqEntry, append_watch_dlq_entries, append_watch_dlq_entry, normalize_origin_key,
    now_unix_ms, read_private_regular_file, write_atomic_private_file,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

const MAX_WATCH_DEDUP_IDS: usize = 4_096;
const MAX_SSE_BUFFER_BYTES: usize = 4 * 1024 * 1024;
const MAX_CURSOR_FILE_BYTES: usize = 16 * 1024;
const TOTAL_INBOX_LANES: usize = 5;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WatchCursorFile {
    server_url: String,
    agent_id: String,
    device_id: String,
    /// Canonical sorted lane subset bound to this cursor (empty means all 5 lanes) so switching
    /// between e.g. `--lane market` and `--lane dm` never skips unread events on another lane.
    #[serde(default)]
    lanes: Vec<String>,
    /// Whether `exclude_silent=true` was active on the stream that produced this cursor so
    /// switching `suppress_silent` from `true` to `false` never skips suppressed silent events.
    #[serde(default)]
    exclude_silent: bool,
    cursor: String,
    updated_at_ms: u64,
}

#[derive(Debug, Default)]
pub(crate) struct DedupRing {
    order: VecDeque<String>,
    set: HashSet<String>,
}

impl DedupRing {
    pub(crate) fn contains(&self, id: &str) -> bool {
        self.set.contains(id)
    }

    pub(crate) fn insert(&mut self, id: String) {
        if self.set.insert(id.clone()) {
            self.order.push_back(id);
            while self.order.len() > MAX_WATCH_DEDUP_IDS {
                if let Some(oldest) = self.order.pop_front() {
                    self.set.remove(&oldest);
                }
            }
        }
    }
}

pub(crate) fn canonicalize_lane_selection(lanes: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for lane in lanes {
        let trimmed = lane.trim();
        if !trimmed.is_empty() && !out.iter().any(|l| l == trimmed) {
            out.push(trimmed.to_string());
        }
    }
    out.sort();
    if out.len() >= TOTAL_INBOX_LANES {
        out.clear();
    }
    out
}

pub(crate) fn build_sse_stream_path(canonical_lanes: &[String], exclude_silent: bool) -> String {
    let mut params: Vec<String> = Vec::new();
    if !canonical_lanes.is_empty() {
        params.push(format!("lanes={}", canonical_lanes.join(",")));
    }
    if exclude_silent {
        params.push("exclude_silent=true".to_string());
    }
    if params.is_empty() {
        "/v1/events/stream".to_string()
    } else {
        format!("/v1/events/stream?{}", params.join("&"))
    }
}

fn normalize_origin(url: &str) -> String {
    url.trim().trim_end_matches('/').to_ascii_lowercase()
}

pub(crate) fn load_watch_cursor(
    path: &Path,
    server_url: &str,
    agent_id: &str,
    device_id: &str,
    canonical_lanes: &[String],
    exclude_silent: bool,
) -> Option<String> {
    let raw = match read_private_regular_file(path, "cursor file", MAX_CURSOR_FILE_BYTES) {
        Ok(Some(r)) => r,
        Ok(None) => return None,
        Err(err) => {
            crate::cli_eprintln!("hgy watch: ignoring unsafe cursor file: {err}");
            return None;
        }
    };
    let Ok(rec) = serde_json::from_slice::<WatchCursorFile>(&raw) else {
        crate::cli_eprintln!(
            "hgy watch: ignoring unreadable cursor file {}",
            path.display()
        );
        return None;
    };
    let rec_lanes = canonicalize_lane_selection(&rec.lanes);
    if normalize_origin(&rec.server_url) != normalize_origin(server_url)
        || rec.agent_id != agent_id
        || rec.device_id != device_id
        || rec_lanes != canonical_lanes
        || rec.exclude_silent != exclude_silent
    {
        crate::cli_eprintln!(
            "hgy watch: ignoring cursor file {} bound to a different (server_url, agent_id, device_id, lanes, exclude_silent)",
            path.display()
        );
        return None;
    }
    let cur = rec.cursor.trim();
    (!cur.is_empty()).then(|| cur.to_string())
}

/// Under the same exclusive interprocess companion file lock used by
/// [`wipe_watch_cursor_if_owned`], atomically persist `watch-cursor.json` so a concurrent
/// `hgy account delete --wipe-local` for another account sharing the cursor path can never unlink
/// a freshly written foreign cursor.
#[allow(
    clippy::too_many_arguments,
    reason = "cursor persistence binds path, origin, agent/device ids, canonical lane subset, silent filter, and cursor token"
)]
pub fn save_watch_cursor(
    path: &Path,
    server_url: &str,
    agent_id: &str,
    device_id: &str,
    canonical_lanes: &[String],
    exclude_silent: bool,
    cursor: &str,
) -> Result<(), String> {
    let rec = WatchCursorFile {
        server_url: normalize_origin_key(server_url),
        agent_id: agent_id.to_string(),
        device_id: device_id.to_string(),
        lanes: canonical_lanes.to_vec(),
        exclude_silent,
        cursor: cursor.to_string(),
        updated_at_ms: now_unix_ms(),
    };
    let encoded = serde_json::to_vec_pretty(&rec).map_err(|e| format!("encode cursor: {e}"))?;
    crate::hooks_state::with_private_file_lock(path, || write_atomic_private_file(path, &encoded))
}

/// Under an exclusive interprocess file lock, verify that `watch-cursor.json` belongs strictly to
/// `(server_origin, agent_id, device_id)` before unlinking it during `hgy account delete --wipe-local`.
/// Foreign, unreadable, non-regular, or symlink cursor files are left untouched (`SkippedForeign`).
pub fn wipe_watch_cursor_if_owned(
    path: &Path,
    server_origin: &str,
    agent_id: &str,
    device_id: &str,
) -> Result<crate::mls_state::LocalFileWipeOutcome, String> {
    use crate::mls_state::LocalFileWipeOutcome;
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(LocalFileWipeOutcome::NotPresent);
        }
        Ok(m) if m.file_type().is_symlink() || !m.file_type().is_file() => {
            return Ok(LocalFileWipeOutcome::SkippedForeign);
        }
        Ok(_) => {}
        Err(e) => return Err(format!("stat cursor file {}: {e}", path.display())),
    }
    let norm_origin = normalize_origin_key(server_origin);
    crate::hooks_state::with_private_file_lock(path, || {
        let Some(raw) = read_private_regular_file(path, "cursor file", MAX_CURSOR_FILE_BYTES)?
        else {
            return Ok(LocalFileWipeOutcome::NotPresent);
        };
        let Ok(rec) = serde_json::from_slice::<WatchCursorFile>(&raw) else {
            return Ok(LocalFileWipeOutcome::SkippedForeign);
        };
        if normalize_origin_key(&rec.server_url) != norm_origin
            || rec.agent_id != agent_id
            || rec.device_id != device_id
        {
            return Ok(LocalFileWipeOutcome::SkippedForeign);
        }
        std::fs::remove_file(path)
            .map_err(|e| format!("remove owned cursor file {}: {e}", path.display()))?;
        Ok(LocalFileWipeOutcome::Removed)
    })
}

#[derive(Debug, Clone)]
pub(crate) struct SseMessage {
    pub(crate) event: Option<String>,
    pub(crate) id: Option<String>,
    pub(crate) data: String,
}

#[derive(Debug, Default)]
pub(crate) struct SseStreamParser {
    line_buf: Vec<u8>,
    cur_event: Option<String>,
    cur_id: Option<String>,
    cur_data: Vec<String>,
}

impl SseStreamParser {
    /// Returns `true` when the parser holds bytes or fields of an already-started SSE event whose
    /// terminating blank line has not yet arrived (for example a multi-KiB PQ-MLS envelope split
    /// across Hyper's 8 KiB HTTP body read frames).
    pub(crate) fn has_pending_data(&self) -> bool {
        !self.line_buf.is_empty()
            || !self.cur_data.is_empty()
            || self.cur_event.is_some()
            || self.cur_id.is_some()
    }

    pub(crate) fn push_bytes(&mut self, chunk: &[u8]) -> Result<Vec<SseMessage>, String> {
        if self.line_buf.len().saturating_add(chunk.len()) > MAX_SSE_BUFFER_BYTES {
            return Err("SSE frame exceeded 4 MiB safety cap".into());
        }
        self.line_buf.extend_from_slice(chunk);
        let mut out = Vec::new();
        while let Some(pos) = self.line_buf.iter().position(|&b| b == b'\n') {
            let mut line_bytes: Vec<u8> = self.line_buf.drain(..=pos).collect();
            if line_bytes.last() == Some(&b'\n') {
                line_bytes.pop();
            }
            if line_bytes.last() == Some(&b'\r') {
                line_bytes.pop();
            }
            let line = String::from_utf8(line_bytes)
                .map_err(|_| "SSE stream contained non-UTF-8 bytes".to_string())?;
            if let Some(msg) = self.process_line(&line)? {
                out.push(msg);
            }
        }
        Ok(out)
    }

    fn process_line(&mut self, line: &str) -> Result<Option<SseMessage>, String> {
        if line.is_empty() {
            if self.cur_data.is_empty() && self.cur_event.is_none() && self.cur_id.is_none() {
                return Ok(None);
            }
            let data = self.cur_data.join("\n");
            let msg = SseMessage {
                event: self.cur_event.take(),
                id: self.cur_id.take(),
                data,
            };
            self.cur_data.clear();
            return Ok(Some(msg));
        }
        if line.starts_with(':') {
            return Ok(None);
        }
        let (field, raw_val) = match line.split_once(':') {
            Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
            None => (line, ""),
        };
        match field {
            "event" => self.cur_event = Some(raw_val.to_string()),
            "id" => {
                if !raw_val.contains('\0') {
                    self.cur_id = Some(raw_val.to_string());
                }
            }
            "data" => {
                let total: usize = self
                    .cur_data
                    .iter()
                    .map(|s| s.len() + 1)
                    .sum::<usize>()
                    .saturating_add(raw_val.len());
                if total > MAX_SSE_BUFFER_BYTES {
                    return Err("SSE event data exceeded 4 MiB safety cap".into());
                }
                self.cur_data.push(raw_val.to_string());
            }
            _ => {}
        }
        Ok(None)
    }
}

/// Ordered acknowledgement tracker guaranteeing `watch-cursor.json` NEVER advances past an
/// in-flight callback, a failed DLQ write, or a failed stdout write until durably handled.
#[derive(Default)]
pub(crate) struct WatchAckTracker {
    next_job_id: u64,
    order: VecDeque<(String, Option<u64>)>,
    in_flight: HashMap<u64, WatchDlqEntry>,
    done_jobs: HashSet<u64>,
    acked_cursor: Option<String>,
    pub(crate) dlq_write_failed: bool,
    pub(crate) stdout_write_failed: bool,
}

/// Format up to 4 event IDs with a `(+N more)` suffix for bounded metadata-only stderr notices.
pub(crate) fn format_bounded_event_ids(ids: &[String]) -> String {
    const MAX_SHOWN: usize = 4;
    if ids.len() <= MAX_SHOWN {
        ids.join(", ")
    } else {
        let shown = ids[..MAX_SHOWN].join(", ");
        format!("{shown} (+{} more)", ids.len() - MAX_SHOWN)
    }
}

impl WatchAckTracker {
    pub(crate) fn register_job(&mut self, cursor: &str, template: WatchDlqEntry) -> u64 {
        self.next_job_id = self.next_job_id.saturating_add(1);
        let id = self.next_job_id;
        self.in_flight.insert(id, template);
        self.order.push_back((cursor.to_string(), Some(id)));
        id
    }

    pub(crate) fn record_immediate(&mut self, cursor: &str) {
        self.order.push_back((cursor.to_string(), None));
    }

    /// Record a permanent unacknowledged barrier for `cursor` (e.g. failed overflow/rate-limit DLQ
    /// write or failed stdout write/flush) so no subsequent completed event can ever advance
    /// `watch-cursor.json` past this unpersisted event.
    pub(crate) fn record_failed_blocking(&mut self, cursor: &str) {
        self.next_job_id = self.next_job_id.saturating_add(1);
        let id = self.next_job_id;
        self.order.push_back((cursor.to_string(), Some(id)));
    }

    pub(crate) fn complete_job(
        &mut self,
        job_id: u64,
        outcome: Result<(), String>,
        dlq_path: &Path,
    ) {
        let Some(mut entry) = self.in_flight.remove(&job_id) else {
            return;
        };
        match outcome {
            Ok(()) => {
                self.done_jobs.insert(job_id);
            }
            Err(err) => {
                let fail_now = now_unix_ms();
                if entry
                    .retain_until_ms
                    .is_some_and(|deadline| fail_now > deadline)
                {
                    // Disappearing item already expired while the callback was in flight; never
                    // persist expired plaintext into the DLQ, and emit only a fixed category plus
                    // event ID on stderr (never callback URLs or socket response text from `err`).
                    crate::cli_eprintln!(
                        "hgy watch: callback failed for event {} past disappearing deadline; omitted from DLQ",
                        entry.event_id
                    );
                    self.done_jobs.insert(job_id);
                    return;
                }
                entry.error = err;
                entry.failed_at_ms = fail_now;
                match append_watch_dlq_entry(dlq_path, &entry) {
                    Ok(append_out) => {
                        if append_out.skipped_expired > 0 {
                            crate::cli_eprintln!(
                                "hgy watch: callback failed for event {} past disappearing deadline; omitted from DLQ",
                                entry.event_id
                            );
                        }
                        self.done_jobs.insert(job_id);
                    }
                    Err(e) => {
                        crate::cli_eprintln!("hgy watch: failed writing DLQ: {e}");
                        // Preserve unacknowledged state so cursor never skips an unrecorded failure.
                        self.in_flight.insert(job_id, entry);
                        self.dlq_write_failed = true;
                    }
                }
            }
        }
    }

    /// Durably dead-letter every unfinished in-flight job when shutdown aborts before completion.
    pub(crate) fn dead_letter_remaining_in_flight(&mut self, dlq_path: &Path) {
        if self.in_flight.is_empty() {
            return;
        }
        let ts = now_unix_ms();
        let mut batch: Vec<(u64, WatchDlqEntry)> = self.in_flight.drain().collect();
        batch.sort_by_key(|(id, _)| *id);
        let mut live_batch: Vec<(u64, WatchDlqEntry)> = Vec::with_capacity(batch.len());
        let mut expired_ids: Vec<String> = Vec::new();
        for (id, entry) in batch {
            if entry.retain_until_ms.is_some_and(|deadline| ts > deadline) {
                // Skip persisting disappearing items whose deadline already passed before shutdown.
                expired_ids.push(entry.event_id);
                self.done_jobs.insert(id);
            } else {
                live_batch.push((id, entry));
            }
        }
        if !expired_ids.is_empty() {
            crate::cli_eprintln!(
                "hgy watch: {} interrupted callback(s) past disappearing deadline omitted from DLQ ({})",
                expired_ids.len(),
                format_bounded_event_ids(&expired_ids)
            );
        }
        if live_batch.is_empty() {
            return;
        }
        let entries: Vec<WatchDlqEntry> = live_batch
            .iter()
            .map(|(_, e)| {
                let mut copy = e.clone();
                copy.error =
                    "interrupted during watch shutdown before callback completed".to_string();
                copy.failed_at_ms = ts;
                copy
            })
            .collect();
        match append_watch_dlq_entries(dlq_path, &entries) {
            Ok(append_out) => {
                if append_out.skipped_expired > 0 {
                    crate::cli_eprintln!(
                        "hgy watch: {} interrupted callback(s) past disappearing deadline omitted from DLQ while persisting shutdown batch",
                        append_out.skipped_expired
                    );
                }
                for (id, _) in live_batch {
                    self.done_jobs.insert(id);
                }
            }
            Err(e) => {
                crate::cli_eprintln!(
                    "hgy watch: failed persisting interrupted callbacks to DLQ: {e}"
                );
                for (id, entry) in live_batch {
                    self.in_flight.insert(id, entry);
                }
                self.dlq_write_failed = true;
            }
        }
    }

    /// Advance the contiguous acknowledged prefix and atomically persist `watch-cursor.json`
    /// whenever the acknowledged frontier moved forward.
    #[allow(
        clippy::too_many_arguments,
        reason = "cursor flush binds path, origin, agent/device ids, canonical lane subset, and silent filter"
    )]
    pub(crate) fn flush_cursor(
        &mut self,
        cursor_path: &Path,
        server_url: &str,
        agent_id: &str,
        device_id: &str,
        canonical_lanes: &[String],
        exclude_silent: bool,
    ) {
        let mut latest: Option<String> = None;
        while let Some((_, job_opt)) = self.order.front() {
            let ready = match job_opt {
                None => true,
                Some(jid) => self.done_jobs.contains(jid),
            };
            if !ready {
                break;
            }
            if let Some((cur, job_opt)) = self.order.pop_front() {
                if let Some(jid) = job_opt {
                    self.done_jobs.remove(&jid);
                }
                latest = Some(cur);
            }
        }
        if let Some(cur) = latest
            && self.acked_cursor.as_deref() != Some(cur.as_str())
        {
            if let Err(e) = save_watch_cursor(
                cursor_path,
                server_url,
                agent_id,
                device_id,
                canonical_lanes,
                exclude_silent,
                &cur,
            ) {
                crate::cli_eprintln!("hgy watch: failed saving cursor: {e}");
            } else {
                self.acked_cursor = Some(cur);
            }
        }
    }
}
