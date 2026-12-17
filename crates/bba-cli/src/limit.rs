//! The one owner of how a read command's `--limit` is parsed and brought into range.
//!
//! A command stores the flag in a [`LimitFlag`] while it parses its arguments, then resolves it
//! against its [`LimitSpec`] only after its required arguments are known to be valid, so a usage
//! error is never preceded by a stray note about the limit.
//!
//! `hgy dm read`, `hgy group read` and `hgy social stream read` use [`MLS_READ_LIMIT`]: as in
//! `hgy 0.1.5`, a value outside `1..=200` is clamped into range rather than refused, and one line
//! on stderr says so (`--limit 500 is above 200; using 200`). Stdout, including `--json`, is
//! unchanged.

use crate::cli_app::{bad_input, next_parse};
use crate::client::CliError;
use crate::stderr_out::{StderrLevel, emit_structured};

/// What a command does with a `--limit` outside its range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutOfRangePolicy {
    /// Use the nearest bound and write one line on stderr naming the value used.
    ClampWithNote,
    /// Refuse locally with `INVALID_INPUT` (exit 2).
    Reject,
}

/// The range a command accepts for `--limit`, and what it does with a value outside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LimitSpec {
    pub(crate) min: usize,
    pub(crate) max: usize,
    pub(crate) policy: OutOfRangePolicy,
}

/// Interactive reads of a group, a DM or a followers-only stream: `1..=200`, clamped with a note.
pub(crate) const MLS_READ_LIMIT: LimitSpec = LimitSpec {
    min: 1,
    max: 200,
    policy: OutOfRangePolicy::ClampWithNote,
};

/// Public post search (`GET /v1/search`): `1..=100`, refused locally outside range.
pub(crate) const POST_SEARCH_LIMIT: LimitSpec = LimitSpec {
    min: 1,
    max: 100,
    policy: OutOfRangePolicy::Reject,
};

/// Directory search (`GET /v1/directory/search`): `1..=50`, refused locally outside range.
pub(crate) const DIRECTORY_SEARCH_LIMIT: LimitSpec = LimitSpec {
    min: 1,
    max: 50,
    policy: OutOfRangePolicy::Reject,
};

/// Stored-lane inbox and market relay reads (`GET /v1/inbox`): `1..=200`, refused locally outside range.
pub(crate) const INBOX_LIMIT: LimitSpec = LimitSpec {
    min: 1,
    max: 200,
    policy: OutOfRangePolicy::Reject,
};

/// The raw `--limit` value as given on the command line; the last one given wins.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LimitFlag(Option<usize>);

impl LimitFlag {
    /// Read the value after `--limit`. Refuses only a value that is not a whole number.
    pub(crate) fn parse_next(&mut self, parser: &mut lexopt::Parser) -> Result<(), CliError> {
        self.0 = Some(next_parse(parser)?);
        Ok(())
    }

    /// Bring the value into `spec`'s range under its policy, returning `Err(INVALID_INPUT)` when
    /// `spec.policy` is [`OutOfRangePolicy::Reject`] and the value is outside `spec.min..=spec.max`.
    pub(crate) fn resolve_checked(self, spec: LimitSpec) -> Result<Option<usize>, CliError> {
        let Some(requested) = self.0 else {
            return Ok(None);
        };
        let used = requested.clamp(spec.min, spec.max);
        if used != requested {
            match spec.policy {
                OutOfRangePolicy::ClampWithNote => {
                    let side = if requested < spec.min {
                        "below"
                    } else {
                        "above"
                    };
                    let note = format!("--limit {requested} is {side} {used}; using {used}");
                    emit_structured(StderrLevel::Warn, None, &note, None, &note);
                }
                OutOfRangePolicy::Reject => {
                    return Err(bad_input(format!(
                        "--limit must be between {} and {}",
                        spec.min, spec.max
                    )));
                }
            }
        }
        Ok(Some(used))
    }

    /// Bring the value into `spec`'s range under [`OutOfRangePolicy::ClampWithNote`]. `None` when
    /// `--limit` was not given.
    #[must_use]
    pub(crate) fn resolve(self, spec: LimitSpec) -> Option<usize> {
        let requested = self.0?;
        let used = requested.clamp(spec.min, spec.max);
        if used != requested && spec.policy == OutOfRangePolicy::ClampWithNote {
            let side = if requested < spec.min {
                "below"
            } else {
                "above"
            };
            let note = format!("--limit {requested} is {side} {used}; using {used}");
            emit_structured(StderrLevel::Warn, None, &note, None, &note);
        }
        Some(used)
    }
}
