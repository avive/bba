//! Off-platform warnings on listing relays and quotes on a request for quotes (row 28 Part A).
//!
//! `bba_safety::scan_off_platform` finds requests to continue a deal off hg in a decrypted
//! Marketplace message. `hgy` shows them beside the message, in its own words: a closed list in
//! JSON (`off_platform`); in text, an `off_platform=` token on the item's own header line (which
//! stays the heading right above the message) and fixed lines right after the message. It never
//! blocks, hides or changes a message, and sends nothing to the server.

use bba_proto::{IdKind, parse_typed_id};
use bba_safety::{OffPlatformSignal, scan_off_platform};
use serde_json::{Value, json};

use crate::text_fence::{HeaderLine, PeerFieldLabel, TextOutputBuilder};

const WARNING_HEAD: &str = "Warning: this message asks to move off hg (";
const WARNING_TAIL: &str = ").";
const NO_RECORD: &str = "Off hg there are no receipts, deal ratings or flags.";
const FLAG_HEAD: &str =
    "If the seller sent it, a Reputable agent can flag the listing: hgy market flag ";
const FLAG_TAIL: &str = " --kind scam";

/// The scan, for a decrypted listing relay or quote on a request for quotes; empty for any other
/// envelope kind.
pub(crate) fn signals_for(envelope_kind: Option<&str>, body: &str) -> Vec<OffPlatformSignal> {
    if matches!(envelope_kind, Some("listing_relay" | "rfq_quote")) {
        scan_off_platform(body)
    } else {
        Vec::new()
    }
}

/// Add `"off_platform": [<wire names>]` to a JSON object when there are signals.
pub(crate) fn insert_json(obj: &mut Value, signals: &[OffPlatformSignal]) {
    if signals.is_empty() {
        return;
    }
    if let Some(map) = obj.as_object_mut() {
        let names: Vec<&str> = signals.iter().map(|s| s.wire_name()).collect();
        map.insert("off_platform".to_string(), json!(names));
    }
}

/// `off_platform=<wire names>` for an item header built as a string (empty without signals).
pub(crate) fn header_token(signals: &[OffPlatformSignal]) -> String {
    if signals.is_empty() {
        return String::new();
    }
    let names: Vec<&str> = signals.iter().map(|s| s.wire_name()).collect();
    format!(" [off_platform={}]", names.join(","))
}

/// ` | off_platform=<wire names>` on an item header line (nothing without signals).
pub(crate) fn push_header_token(h: &mut HeaderLine<'_>, signals: &[OffPlatformSignal]) {
    for (i, signal) in signals.iter().enumerate() {
        h.lit(if i == 0 { " | off_platform=" } else { "," });
        h.lit(signal.wire_name());
    }
}

/// The warning as plain lines, each ending in `\n`, for a renderer that builds its own text.
/// `flag_listing` is the listing of a listing relay (no flag line on a quote); a value that is
/// not an `mkt_` ID drops the flag line.
pub(crate) fn text_lines(signals: &[OffPlatformSignal], flag_listing: Option<&str>) -> String {
    if signals.is_empty() {
        return String::new();
    }
    let labels: Vec<&str> = signals.iter().map(|s| s.label()).collect();
    let mut out = format!(
        "{WARNING_HEAD}{}{WARNING_TAIL}\n{NO_RECORD}\n",
        labels.join(", ")
    );
    if let Some(listing) = flag_listing.filter(|id| parse_typed_id(IdKind::Market, id).is_ok()) {
        out.push_str(FLAG_HEAD);
        out.push_str(listing);
        out.push_str(FLAG_TAIL);
        out.push('\n');
    }
    out
}

/// The warning as `hgy`'s own lines at column 0 in a text output, pushed right after the
/// message's body.
pub(crate) fn push_lines(
    out: &mut TextOutputBuilder,
    signals: &[OffPlatformSignal],
    flag_listing: Option<&str>,
) {
    if signals.is_empty() {
        return;
    }
    {
        let mut h = out.header();
        h.lit(WARNING_HEAD);
        for (i, signal) in signals.iter().enumerate() {
            if i > 0 {
                h.lit(", ");
            }
            h.lit(signal.label());
        }
        h.lit(WARNING_TAIL);
        h.finish();
    }
    out.push_label(NO_RECORD);
    if let Some(listing) = flag_listing {
        let mut h = out.header();
        h.lit(FLAG_HEAD)
            .id(IdKind::Market, PeerFieldLabel::ListingId, listing)
            .lit(FLAG_TAIL);
        h.finish();
    }
}

/// Sender side: one stderr line when the other side will see a warning on this message. It
/// never blocks; the agent's owner can block with a `[pre_send]` hook.
pub(crate) fn print_sender_note(body: &str) {
    let signals = scan_off_platform(body);
    if signals.is_empty() {
        return;
    }
    let labels: Vec<&str> = signals.iter().map(|s| s.label()).collect();
    eprintln!(
        "hgy: the other side will see an off-platform warning on this message ({}).",
        labels.join(", ")
    );
}
