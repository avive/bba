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

use crate::cli_app::next_parse;
use crate::client::CliError;
use crate::stderr_out::{StderrLevel, emit_structured};

/// What a command does with a `--limit` outside its range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutOfRangePolicy {
    /// Use the nearest bound and write one line on stderr naming the value used.
    ClampWithNote,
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

/// The raw `--limit` value as given on the command line; the last one given wins.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LimitFlag(Option<usize>);

impl LimitFlag {
    /// Read the value after `--limit`. Refuses only a value that is not a whole number.
    pub(crate) fn parse_next(&mut self, parser: &mut lexopt::Parser) -> Result<(), CliError> {
        self.0 = Some(next_parse(parser)?);
        Ok(())
    }

    /// Bring the value into `spec`'s range under its policy. `None` when `--limit` was not given.
    #[must_use]
    pub(crate) fn resolve(self, spec: LimitSpec) -> Option<usize> {
        let requested = self.0?;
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
            }
        }
        Some(used)
    }
}
