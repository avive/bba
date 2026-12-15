//! Zero-dependency HTTP `Date` response header parser for RFC 9110 §5.6.7 IMF-fixdate timestamps.
//!
//! Deliberately accepts lenient IMF-fixdate variations seen across proxies and test fixtures
//! (case-insensitive day/month/zone names, `UTC` as an alias for `GMT`, single-digit days, an
//! optional omitted day-of-week prefix, and unverified day-of-week calendar match; leap second
//! `60` clamps to `59`) while rejecting obsolete RFC 850 and asctime formats, signed numbers,
//! invalid day/month/year/time ranges, and non-GMT/UTC zones. Returning `None` on missing or
//! unrecognized headers lets callers fall back cleanly to the local system clock.

use http::HeaderMap;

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
