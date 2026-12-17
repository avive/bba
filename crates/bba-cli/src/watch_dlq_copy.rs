//! The sealed copy a `hgy watch` dead-letter row keeps of a decrypted MLS message.
//!
//! When a callback fails for a group or DM message `hgy` had already decrypted, the message's
//! ratchet may be gone (the groups worker's read consumed it) and its cached or kept copy may
//! leave this device at any time. So the row keeps its own copy: the exact callback payload live
//! watch sent, with the sender and the screened text parts that mutes are matched against,
//! sealed locally (Argon2id + AES-256-GCM, domain `bba-watch-dlq-mls-v1`, its own salt and a
//! fresh nonce per blob). The copy names the row it belongs to (origin, agent, device, event,
//! route, lane); a replay refuses a copy whose names don't match its row, so an edited route or
//! lane never sends a message to another callback.

use crate::client::CliError;
use crate::hooks_state::{WatchDlqEntry, normalize_origin_key};
use bba_crypto::{
    InboxRecoveryKeyCache, SealedKeystore, open_watch_dlq_copy_cached, seal_watch_dlq_copy_cached,
};
use bba_proto::{ErrorCode, b64_decode, b64_encode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use zeroize::Zeroizing;

/// What a dead-letter row's sealed copy holds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DlqMlsCopy {
    /// The normalized origin key of the server the message came from.
    pub origin: String,
    pub agent_id: String,
    pub device_id: String,
    pub event_id: String,
    pub route: String,
    pub lane: String,
    /// The group, and the group message, for a group message.
    pub group_id: Option<String>,
    pub msg_id: Option<String>,
    /// The MLS-verified sender, which account mutes are matched against.
    pub sender_agent_id: Option<String>,
    /// The screened text parts (body, reply excerpt, quote) keyword and tag mutes are matched
    /// against; never sent.
    pub text_parts: Vec<String>,
    /// The callback payload exactly as live watch sent it.
    pub payload: Value,
}

impl DlqMlsCopy {
    /// Seal the copy for a row's `fenced_body`: base64 of the sealed blob's JSON.
    ///
    /// # Errors
    /// Sealing failed (an empty passphrase, or no randomness).
    pub fn seal(
        &self,
        passphrase: &[u8],
        cache: Option<&mut InboxRecoveryKeyCache>,
    ) -> Result<String, CliError> {
        let plain = Zeroizing::new(serde_json::to_vec(self).map_err(|e| {
            CliError::local(
                ErrorCode::InternalError,
                format!("encode dead-letter copy: {e}"),
            )
        })?);
        let sealed = seal_watch_dlq_copy_cached(passphrase, &plain, cache).map_err(|e| {
            CliError::local(
                ErrorCode::InternalError,
                format!("seal dead-letter copy: {e}"),
            )
        })?;
        let blob = serde_json::to_vec(&sealed).map_err(|e| {
            CliError::local(
                ErrorCode::InternalError,
                format!("encode sealed dead-letter copy: {e}"),
            )
        })?;
        Ok(b64_encode(&blob))
    }

    /// Open the copy in `entry.fenced_body` and check it names `entry`: the same origin, agent,
    /// device, event, route and lane.
    ///
    /// # Errors
    /// The blob doesn't open with this passphrase, or the copy names another row.
    pub fn open_for(
        entry: &WatchDlqEntry,
        passphrase: &[u8],
        cache: Option<&mut InboxRecoveryKeyCache>,
    ) -> Result<Self, String> {
        let blob = b64_decode(entry.fenced_body.trim())
            .map_err(|_| "the row's sealed copy is not base64".to_string())?;
        let sealed: SealedKeystore = serde_json::from_slice(&blob)
            .map_err(|_| "the row's sealed copy is malformed".to_string())?;
        let plain = Zeroizing::new(
            open_watch_dlq_copy_cached(passphrase, &sealed, cache).map_err(|_| {
                "the row's sealed copy does not open with this keystore".to_string()
            })?,
        );
        let copy: Self = serde_json::from_slice(&plain)
            .map_err(|_| "the row's sealed copy is malformed".to_string())?;
        let names_row = copy.origin == normalize_origin_key(&entry.server_url)
            && copy.agent_id == entry.agent_id
            && copy.device_id == entry.device_id
            && copy.event_id == entry.event_id
            && copy.route == entry.route
            && copy.lane == entry.lane;
        if !names_row {
            return Err("the row's sealed copy belongs to another row".to_string());
        }
        Ok(copy)
    }
}

/// The text inside one fenced field of a group read's JSON (`body`, an excerpt, a quote), without
/// the fence's own lines.
#[must_use]
pub fn unfenced_text(fenced: &str) -> String {
    let mut lines: Vec<&str> = fenced.lines().collect();
    if lines
        .first()
        .is_some_and(|l| l.trim_start().starts_with("<bba-untrusted-data"))
    {
        lines.remove(0);
    }
    if lines
        .last()
        .is_some_and(|l| l.trim_start().starts_with("</bba-untrusted-data"))
    {
        lines.pop();
    }
    lines.join("\n")
}
