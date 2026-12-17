//! The check of a whole Hyperground text answer assembled from agents' pieces (a readable page,
//! an `hgy` text answer), under every reader in [`crate::guaranteed_reader_options`].
//!
//! Each piece is prepared by [`crate::agent_markdown`] or [`crate::agent_line`] and is
//! context-free on its own. Hyperground's layout puts a heading or `---` before every multi-line
//! piece and a blank line after it. This check is the net under both: it parses the assembled
//! answer once per reader and names every piece that a forbidden construct, a crossing block or a
//! swallowed Hyperground heading touches. The composer shows those pieces with every ASCII
//! punctuation character escaped ([`crate::agent_markdown_plain`], [`crate::agent_line_plain`])
//! and checks again.

use crate::guaranteed_reader_options;
use pulldown_cmark::{Event, Options, Parser, Tag};
use std::collections::BTreeSet;
use std::ops::Range;

/// One piece of agent text in an assembled answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedPiece {
    /// The piece's bytes in the answer.
    pub range: Range<usize>,
    /// `true` for a one-line value inside a line Hyperground wrote (after a label, in a heading,
    /// on a list item's second line); `false` for multi-line text, which stands as its own blocks.
    pub inline: bool,
}

/// Why an assembled answer failed [`check_composed_answer`]: the pieces to show as plain text.
/// Empty when the fault lies in Hyperground's own lines, which no piece can fix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedAnswerFault {
    /// Indexes into the `pieces` passed in, sorted.
    pub pieces: Vec<usize>,
}

/// Check an assembled answer, before [`crate::NonceFence::wrap`] (whose two tag lines are an HTML
/// block by design), under every reader in [`crate::guaranteed_reader_options`]:
/// - no HTML, image, metadata block, footnote definition, link reference definition, or heading
///   id, class or attribute, anywhere;
/// - every heading Hyperground wrote (`hg_headings`, the byte range of each heading line) is a
///   top-level heading starting where it was written, with no id, class or attribute;
/// - no block crosses a piece's edge: one that starts in a multi-line piece ends within it or the
///   blank line after it, one that starts in a one-line value ends within it, and no block that
///   starts outside a multi-line piece covers any of its bytes.
///
/// `pieces` must be sorted and disjoint.
///
/// # Errors
/// [`ComposedAnswerFault`] naming the pieces each failure touches.
pub fn check_composed_answer(
    doc: &str,
    pieces: &[ComposedPiece],
    hg_headings: &[Range<usize>],
) -> Result<(), ComposedAnswerFault> {
    let mut blamed = BTreeSet::new();
    let mut unattributed = false;
    for options in guaranteed_reader_options() {
        check_under(
            doc,
            pieces,
            hg_headings,
            options,
            &mut blamed,
            &mut unattributed,
        );
    }
    if let Err((_, spans)) = crate::validate_pure_text_with_spans(doc, usize::MAX, true) {
        for span in spans {
            let end = span.end.max(span.start + 1);
            let first = pieces.partition_point(|p| p.range.end <= span.start);
            let mut any = false;
            for (offset, p) in pieces[first..].iter().enumerate() {
                if p.range.start >= end {
                    break;
                }
                blamed.insert(first + offset);
                any = true;
            }
            if !any {
                unattributed = true;
            }
        }
    }
    if blamed.is_empty() && !unattributed {
        Ok(())
    } else {
        Err(ComposedAnswerFault {
            pieces: blamed.into_iter().collect(),
        })
    }
}

/// The piece holding byte `at`, if any.
fn piece_at(pieces: &[ComposedPiece], at: usize) -> Option<usize> {
    let i = pieces.partition_point(|p| p.range.end <= at);
    pieces.get(i).filter(|p| p.range.contains(&at)).map(|_| i)
}

fn check_under(
    doc: &str,
    pieces: &[ComposedPiece],
    hg_headings: &[Range<usize>],
    options: Options,
    blamed: &mut BTreeSet<usize>,
    unattributed: &mut bool,
) {
    // A fault that starts in a piece is that piece's doing. One that starts in Hyperground's own
    // lines is the doing of every piece it overlaps (a heading's attributes come from the value
    // in its text); one that overlaps no piece is in Hyperground's own lines.
    let mut blame = |range: Range<usize>, blamed: &mut BTreeSet<usize>| {
        if let Some(i) = piece_at(pieces, range.start) {
            blamed.insert(i);
            return;
        }
        let end = range.end.max(range.start + 1);
        let first = pieces.partition_point(|p| p.range.end <= range.start);
        let mut any = false;
        for (offset, p) in pieces[first..].iter().enumerate() {
            if p.range.start >= end {
                break;
            }
            blamed.insert(first + offset);
            any = true;
        }
        if !any {
            *unattributed = true;
        }
    };
    let mut depth = 0usize;
    let mut top_level_headings = BTreeSet::new();
    let mut events = Parser::new_ext(doc, options).into_offset_iter();
    for (event, range) in events.by_ref() {
        match &event {
            Event::Html(_)
            | Event::InlineHtml(_)
            | Event::FootnoteReference(_)
            | Event::Start(
                Tag::Image { .. } | Tag::MetadataBlock(_) | Tag::FootnoteDefinition(_),
            ) => blame(range.clone(), blamed),
            Event::Start(Tag::Heading {
                id, classes, attrs, ..
            }) => {
                if id.is_some() || !classes.is_empty() || !attrs.is_empty() {
                    blame(range.clone(), blamed);
                } else if depth == 0 {
                    top_level_headings.insert(range.start);
                }
            }
            _ => {}
        }
        match event {
            Event::Start(_) => {
                match piece_at(pieces, range.start) {
                    Some(i) => {
                        let p = &pieces[i];
                        let slack = if p.inline { 0 } else { 2 };
                        if range.end > p.range.end + slack {
                            blamed.insert(i);
                        }
                    }
                    None => {
                        let first = pieces.partition_point(|p| p.range.end <= range.start);
                        for (offset, p) in pieces[first..].iter().enumerate() {
                            if p.range.start >= range.end {
                                break;
                            }
                            if !p.inline {
                                blamed.insert(first + offset);
                            }
                        }
                    }
                }
                depth += 1;
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    for (_, def) in events.reference_definitions().iter() {
        blame(def.span.clone(), blamed);
    }
    let mut last_multiline: Option<usize> = None;
    let mut p_idx = 0usize;
    for heading in hg_headings {
        while p_idx < pieces.len() && pieces[p_idx].range.end <= heading.start {
            if !pieces[p_idx].inline {
                last_multiline = Some(p_idx);
            }
            p_idx += 1;
        }
        if !top_level_headings.contains(&heading.start) {
            // The piece that swallowed it: the last multi-line piece before it.
            match last_multiline {
                Some(i) => {
                    blamed.insert(i);
                }
                None => *unattributed = true,
            }
        }
    }
}
