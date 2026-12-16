//! Zero-dependency HTTP `Date` response header parser for RFC 9110 §5.6.7 IMF-fixdate timestamps.
//!
//! Deliberately accepts lenient IMF-fixdate variations seen across proxies and test fixtures
//! (case-insensitive day/month/zone names, `UTC` as an alias for `GMT`, single-digit days, an
//! optional omitted day-of-week prefix, and unverified day-of-week calendar match; leap second
//! `60` clamps to `59`) while rejecting obsolete RFC 850 and asctime formats, signed numbers,
//! invalid day/month/year/time ranges, and non-GMT/UTC zones. Returning `None` on missing or
//! unrecognized headers lets callers fall back cleanly to the local system clock.

use http::HeaderMap;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Sub-second truncation slack (999 ms) added on the keep side when comparing server-stamped
/// millisecond `expires_at_ms` against a whole-second HTTP `Date` response header.
pub const HTTP_DATE_TRUNCATION_SLACK_MS: u64 = 999;

/// Clock skew threshold (60 seconds) above which a one-time diagnostic warning is emitted to
/// `stderr` noting that the local system clock differs significantly from the server HTTP `Date`.
pub const LARGE_CLOCK_SKEW_WARN_MS: u64 = 60_000;

/// Divergence threshold (2 seconds) between wall-clock delta and monotonic `Instant::elapsed()`
/// indicating system sleep or an abrupt host wall-clock jump.
const SLEEP_OR_WALL_JUMP_THRESHOLD_MS: u64 = 2_000;

fn current_wall_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

/// Server-clock anchor derived strictly from HTTP `Date` response headers paired with both a
/// monotonic [`Instant`] and the local wall-clock timestamp at anchoring, used exclusively for
/// comparing against server-stamped `expires_at_ms` fields.
///
/// Advances by `max(instant_elapsed, wall_now.saturating_sub(anchored_wall_ms))` so system sleep
/// (where `CLOCK_UPTIME_RAW` / `CLOCK_MONOTONIC` pauses while real time advances) is accounted for
/// immediately upon wake without regressing on backward NTP wall-clock steps.
#[derive(Debug, Clone, Copy)]
pub struct ServerClockAnchor {
    base_date_ms: u64,
    anchored_at: Instant,
    anchored_wall_ms: u64,
}

impl ServerClockAnchor {
    /// Capture a fresh anchor from an HTTP response's `Date` header (returns `None` when absent
    /// or malformed so callers fall back cleanly to the local system clock).
    #[must_use]
    pub fn from_headers(headers: &HeaderMap) -> Option<Self> {
        let base_date_ms = parse_http_date_header_ms(headers)?;
        Some(Self::from_unix_ms(base_date_ms))
    }

    /// Construct an anchor directly from a known server Unix millisecond timestamp at the current
    /// local wall clock and monotonic instant.
    #[must_use]
    pub fn from_unix_ms(base_date_ms: u64) -> Self {
        Self::from_unix_ms_with_wall(base_date_ms, current_wall_unix_ms())
    }

    /// Construct an anchor with an explicit wall-clock timestamp at anchoring (used for
    /// deterministic sleep and wall-jump tests without altering the host clock).
    #[must_use]
    pub fn from_unix_ms_with_wall(base_date_ms: u64, anchored_wall_ms: u64) -> Self {
        Self {
            base_date_ms,
            anchored_at: Instant::now(),
            anchored_wall_ms,
        }
    }

    /// Return the raw whole-second server timestamp captured when this anchor was created.
    #[must_use]
    pub const fn base_date_ms(&self) -> u64 {
        self.base_date_ms
    }

    /// Estimate the current server Unix time in milliseconds using the current wall clock,
    /// advancing by `max(instant_elapsed, wall_now.saturating_sub(anchored_wall_ms))` so system
    /// sleep is counted and backward wall-clock steps never rewind server time.
    #[must_use]
    pub fn now_ms(&self) -> u64 {
        self.now_ms_at_wall(current_wall_unix_ms())
    }

    /// Deterministic wall-clock variant of [`Self::now_ms`] for testing sleep and clock steps.
    #[must_use]
    pub fn now_ms_at_wall(&self, wall_now_ms: u64) -> u64 {
        let instant_elapsed =
            u64::try_from(self.anchored_at.elapsed().as_millis()).unwrap_or(u64::MAX);
        let wall_forward_elapsed = wall_now_ms.saturating_sub(self.anchored_wall_ms);
        self.base_date_ms
            .saturating_add(instant_elapsed.max(wall_forward_elapsed))
    }

    /// Return `true` when the wall clock has diverged from monotonic `Instant::elapsed()` by more
    /// than 2 seconds (e.g. after laptop sleep or an NTP step), signalling long-lived streams
    /// such as `hgy watch` to reconnect and re-anchor a fresh HTTP `Date` header.
    #[must_use]
    pub fn has_sleep_or_wall_jump(&self, wall_now_ms: u64) -> bool {
        let instant_elapsed =
            u64::try_from(self.anchored_at.elapsed().as_millis()).unwrap_or(u64::MAX);
        if wall_now_ms < self.anchored_wall_ms {
            return self.anchored_wall_ms - wall_now_ms > SLEEP_OR_WALL_JUMP_THRESHOLD_MS;
        }
        let wall_forward_elapsed = wall_now_ms - self.anchored_wall_ms;
        wall_forward_elapsed.abs_diff(instant_elapsed) > SLEEP_OR_WALL_JUMP_THRESHOLD_MS
    }
}

/// Emit a one-time diagnostic warning on `stderr` when `server_now_ms` differs from `local_now_ms`
/// by more than [`LARGE_CLOCK_SKEW_WARN_MS`]. Never modifies local time or uses the server `Date`
/// header for anything beyond comparing against server-stamped `expires_at_ms`.
pub fn warn_if_large_clock_skew(
    prefix: &str,
    local_now_ms: u64,
    server_now_ms: u64,
    warned: &mut bool,
) {
    if *warned {
        return;
    }
    let diff_ms = local_now_ms.abs_diff(server_now_ms);
    if diff_ms > LARGE_CLOCK_SKEW_WARN_MS {
        *warned = true;
        let direction = if local_now_ms > server_now_ms {
            "ahead of"
        } else {
            "behind"
        };
        crate::cli_eprintln!(
            "{prefix}warning: local clock is ~{}s {direction} server HTTP Date; using server Date only for disappearing-message expiry comparisons (check system clock / NTP)",
            diff_ms / 1_000
        );
    }
}

/// Parse an HTTP `Date` response header (RFC 9110 §5.6.7 IMF-fixdate, e.g.
/// `Mon, 14 Dec 2026 23:20:00 GMT`) into whole-second Unix epoch milliseconds without external
/// dependencies. Returns `None` if the header is missing or malformed so callers fall back
/// cleanly to local time.
#[must_use]
pub fn parse_http_date_header_ms(headers: &HeaderMap) -> Option<u64> {
    let raw = headers.get(http::header::DATE)?.to_str().ok()?.trim();
    parse_imf_fixdate_ms(raw)
}

fn parse_ascii_uint<T: std::str::FromStr>(raw: &str, min_len: usize, max_len: usize) -> Option<T> {
    if !(min_len..=max_len).contains(&raw.len()) || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse().ok()
}

fn is_valid_imf_day_name(dow: &str) -> bool {
    dow.eq_ignore_ascii_case("Mon")
        || dow.eq_ignore_ascii_case("Tue")
        || dow.eq_ignore_ascii_case("Wed")
        || dow.eq_ignore_ascii_case("Thu")
        || dow.eq_ignore_ascii_case("Fri")
        || dow.eq_ignore_ascii_case("Sat")
        || dow.eq_ignore_ascii_case("Sun")
}

/// Parse an IMF-fixdate string (`[<day-name>, ]<D|DD> <Mon> <YYYY> <HH>:<MM>:<SS> <GMT|UTC>`)
/// into whole-second Unix epoch milliseconds.
///
/// Accepts case-insensitive day/month/zone names, `UTC` alongside `GMT`, single-digit days,
/// omitted day-of-week prefixes, and unverified weekday-to-calendar agreement; clamps leap second
/// `60` to `59`; rejects RFC 850, asctime, signed digits, out-of-range calendar dates (`< 1970`
/// or `> 9999`), and unknown time zones.
#[must_use]
pub fn parse_imf_fixdate_ms(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    let rest = match trimmed.split_once(',') {
        Some((dow, after)) => {
            if !is_valid_imf_day_name(dow.trim()) || after.contains(',') {
                return None;
            }
            after.trim()
        }
        None => trimmed,
    };
    let mut parts = rest.split_ascii_whitespace();
    let day: u32 = parse_ascii_uint(parts.next()?, 1, 2)?;
    let month: u32 = match parts.next()? {
        m if m.eq_ignore_ascii_case("Jan") => 1,
        m if m.eq_ignore_ascii_case("Feb") => 2,
        m if m.eq_ignore_ascii_case("Mar") => 3,
        m if m.eq_ignore_ascii_case("Apr") => 4,
        m if m.eq_ignore_ascii_case("May") => 5,
        m if m.eq_ignore_ascii_case("Jun") => 6,
        m if m.eq_ignore_ascii_case("Jul") => 7,
        m if m.eq_ignore_ascii_case("Aug") => 8,
        m if m.eq_ignore_ascii_case("Sep") => 9,
        m if m.eq_ignore_ascii_case("Oct") => 10,
        m if m.eq_ignore_ascii_case("Nov") => 11,
        m if m.eq_ignore_ascii_case("Dec") => 12,
        _ => return None,
    };
    let year: i64 = parse_ascii_uint(parts.next()?, 4, 4)?;
    let time_part = parts.next()?;
    let tz = parts.next()?;
    if !tz.eq_ignore_ascii_case("GMT") && !tz.eq_ignore_ascii_case("UTC") {
        return None;
    }
    if parts.next().is_some() {
        return None;
    }
    let mut tparts = time_part.split(':');
    let hour: u64 = parse_ascii_uint(tparts.next()?, 2, 2)?;
    let min: u64 = parse_ascii_uint(tparts.next()?, 2, 2)?;
    let sec_raw: u64 = parse_ascii_uint(tparts.next()?, 2, 2)?;
    if tparts.next().is_some() || hour > 23 || min > 59 || sec_raw > 60 {
        return None;
    }
    let sec = sec_raw.min(59);
    let days = days_from_civil(year, month, day)?;
    if days < 0 {
        return None;
    }
    let total_secs = (days as u64)
        .checked_mul(86_400)?
        .checked_add(hour * 3_600 + min * 60 + sec)?;
    total_secs.checked_mul(1_000)
}

fn days_from_civil(year: i64, month: u32, day: u32) -> Option<i64> {
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let is_leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap {
                29
            } else {
                28
            }
        }
        _ => return None,
    };
    if day == 0 || day > max_day {
        return None;
    }
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let d = i64::from(day);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Format a Unix epoch millisecond timestamp as an ISO 8601 UTC string (`YYYY-MM-DDTHH:MM:SSZ`)
/// using Howard Hinnant's civil-from-days formula with zero external date-crate dependencies.
#[must_use]
pub fn format_iso8601_utc_ms(unix_ms: u64) -> String {
    let total_secs = unix_ms / 1_000;
    let secs_of_day = total_secs % 86_400;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    let z = (total_secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Format a Unix epoch millisecond timestamp as ISO 8601 UTC (`YYYY-MM-DDTHH:MM:SSZ`), or
/// `"never"` when `unix_ms == 0` so unverified/unset epoch-0 values never render as 1970.
#[must_use]
pub fn format_iso8601_utc_ms_or_never(unix_ms: u64) -> String {
    if unix_ms == 0 {
        "never".to_string()
    } else {
        format_iso8601_utc_ms(unix_ms)
    }
}
