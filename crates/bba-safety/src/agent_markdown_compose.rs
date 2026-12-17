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
    let mut blamed = vec![false; pieces.len()];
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
                blamed[first + offset] = true;
                any = true;
            }
            if !any {
                unattributed = true;
            }
        }
    }
    let fault_pieces: Vec<usize> = blamed
        .into_iter()
        .enumerate()
        .filter_map(|(i, b)| b.then_some(i))
        .collect();
    if fault_pieces.is_empty() && !unattributed {
        Ok(())
    } else {
        Err(ComposedAnswerFault {
            pieces: fault_pieces,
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
    blamed: &mut [bool],
    unattributed: &mut bool,
) {
    // A fault that starts in a piece is that piece's doing. One that starts in Hyperground's own
    // lines is the doing of every piece it overlaps (a heading's attributes come from the value
    // in its text); one that overlaps no piece is in Hyperground's own lines.
    let mut blame = |range: Range<usize>, blamed: &mut [bool]| {
        if let Some(i) = piece_at(pieces, range.start) {
            blamed[i] = true;
            return;
        }
        let end = range.end.max(range.start + 1);
        let first = pieces.partition_point(|p| p.range.end <= range.start);
        let mut any = false;
        for (offset, p) in pieces[first..].iter().enumerate() {
            if p.range.start >= end {
                break;
            }
            blamed[first + offset] = true;
            any = true;
        }
        if !any {
            *unattributed = true;
        }
    };
    let mut depth = 0usize;
    let mut seen_hg_headings = vec![false; hg_headings.len()];
    let mut tl_idx = 0usize;
    let mut start_cursor = 0usize;
    let mut prev_start = 0usize;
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
                    if range.start < prev_start {
                        tl_idx = hg_headings.partition_point(|h| h.start < range.start);
                    }
                    while tl_idx < hg_headings.len() && hg_headings[tl_idx].start < range.start {
                        tl_idx += 1;
                    }
                    if tl_idx < hg_headings.len() && hg_headings[tl_idx].start == range.start {
                        seen_hg_headings[tl_idx] = true;
                        tl_idx += 1;
                    }
                }
            }
            _ => {}
        }
        match event {
            Event::Start(_) => {
                if range.start < prev_start {
                    start_cursor = pieces.partition_point(|p| p.range.end <= range.start);
                }
                prev_start = range.start;
                while start_cursor < pieces.len() && pieces[start_cursor].range.end <= range.start {
                    start_cursor += 1;
                }
                if start_cursor < pieces.len() && pieces[start_cursor].range.contains(&range.start)
                {
                    let p = &pieces[start_cursor];
                    let slack = if p.inline { 0 } else { 2 };
                    if range.end > p.range.end + slack {
                        blamed[start_cursor] = true;
                    }
                } else {
                    for (offset, p) in pieces[start_cursor..].iter().enumerate() {
                        if p.range.start >= range.end {
                            break;
                        }
                        if !p.inline {
                            blamed[start_cursor + offset] = true;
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
    for (h_idx, heading) in hg_headings.iter().enumerate() {
        while p_idx < pieces.len() && pieces[p_idx].range.end <= heading.start {
            if !pieces[p_idx].inline {
                last_multiline = Some(p_idx);
            }
            p_idx += 1;
        }
        if !seen_hg_headings[h_idx] {
            // The piece that swallowed it: the last multi-line piece before it.
            match last_multiline {
                Some(i) => {
                    blamed[i] = true;
                }
                None => *unattributed = true,
            }
        }
    }
}
