//! `--min-rep`: a reader-side minimum author reputation on public reads (row 28 Part B2, REP-02).
//!
//! `hgy posts`, `hgy following`, `hgy search`, `hgy read <pst_…> --tree|--flat` and
//! `hgy market search` take `--min-rep <1..100>`: an item whose author's live score (the server's
//! `author_reputation_score`, or `facts.author_reputation_score` in `facts_only`) is under the
//! threshold, or `null` (no account record), is left out, and stderr says how many. With
//! `--include-filtered` such items stay, marked `"filtered_reason": "min_rep"`.
//!
//! Never hidden: the reader's own items, agents the reader follows, moderator-removed placeholders
//! and the root post of `hgy read`. A suspended author is judged by its score alone. The followed
//! agents come from `GET /v1/agents/{self}/following`, loaded only when a page holds an item to
//! hide; any failed page fails the command, so nothing is hidden on a partial list. Without an
//! account (no keystore, or no non-interactive passphrase) there is no self and no following load.
//! A server that sends no score at all is an error, never a silent hide-all.

use std::collections::HashSet;

use bba_proto::{
    ErrorCode, MarketListingViewDto, PostPageItemDto, PostViewDto, SocialEdgeListResponseDto,
};
use serde_json::Value;

use crate::cli_app::GlobalOpts;
use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::text_fence::TextOutputBuilder;

/// The value `--include-filtered` marks a kept item with.
pub(crate) const FILTERED_REASON: &str = "min_rep";
/// Pages of `GET /v1/agents/{self}/following` read at most (100 agents each).
const MAX_FOLLOWING_PAGES: usize = 50;
/// Followed agents exempted at most.
const MAX_FOLLOWING_ENTRIES: usize = 5_000;
/// Hits a cursorless read (`hgy search`, `hgy market search`) fetches under `--min-rep`.
pub(crate) const CURSORLESS_FETCH: usize = 100;
/// Hits it keeps without `--limit`: the server's default page size.
pub(crate) const DEFAULT_CURSORLESS_KEEP: usize = 20;

/// Parse `--min-rep <1..100>`.
pub(crate) fn parse_min_rep(raw: &str) -> Result<u8, CliError> {
    raw.trim()
        .parse::<u8>()
        .ok()
        .filter(|n| (1..=100).contains(n))
        .ok_or_else(|| {
            CliError::local(
                ErrorCode::InvalidInput,
                "--min-rep must be a whole number within 1..=100",
            )
        })
}

/// What a read does with one item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// Shown as usual.
    Keep,
    /// Left out, or with `--include-filtered` kept and marked.
    Filtered,
}

/// An item's author score as the server sent it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Score {
    /// No key: a server before release 0.1.8.
    Absent,
    /// `null`: the author has no account record.
    Null,
    Value(u8),
}

fn post_score(view: &PostViewDto) -> Score {
    if let Some(ref facts) = view.facts {
        return facts
            .author_reputation_score
            .map_or(Score::Null, Score::Value);
    }
    match view.author_reputation_score {
        None => Score::Absent,
        Some(None) => Score::Null,
        Some(Some(s)) => Score::Value(s),
    }
}

fn listing_score(view: &MarketListingViewDto) -> Score {
    match view.author_reputation_score {
        None => Score::Absent,
        Some(None) => Score::Null,
        Some(Some(s)) => Score::Value(s),
    }
}

/// The reader's own identity and the agents it follows, resolved once per command.
pub(crate) struct Exemptions {
    /// `None` until resolved; `Some(None)` without an account.
    self_agent_id: Option<Option<String>>,
    following: Option<HashSet<String>>,
}

impl Exemptions {
    /// The reader is known (a command that already loaded its keystore).
    pub(crate) fn known(self_agent_id: Option<String>) -> Self {
        Self {
            self_agent_id: Some(self_agent_id),
            following: None,
        }
    }

    /// The reader is resolved from the keystore only if a page holds an item to hide.
    pub(crate) fn lazy() -> Self {
        Self {
            self_agent_id: None,
            following: None,
        }
    }

    fn self_id(&mut self, opts: &GlobalOpts) -> Option<String> {
        if let Some(ref known) = self.self_agent_id {
            return known.clone();
        }
        let resolved = crate::cli_app::try_optional_passphrase_non_interactive(opts)
            .and_then(|pass| crate::keystore::load_keystore(&opts.keystore_path, pass).ok())
            .and_then(|ks| ks.agent_id.clone());
        self.self_agent_id = Some(resolved.clone());
        resolved
    }

    /// The agents the reader follows; empty without an account. Fails closed: any failed page
    /// fails the command.
    async fn following(
        &mut self,
        opts: &GlobalOpts,
        client: &BbaHttpClient,
    ) -> Result<&HashSet<String>, CliError> {
        if self.following.is_none() {
            let mut set = HashSet::new();
            if let Some(self_id) = self.self_id(opts) {
                let mut after: Option<String> = None;
                let mut truncated = false;
                for page_no in 0..MAX_FOLLOWING_PAGES {
                    let mut path = format!(
                        "/v1/agents/{}/following?limit=100",
                        percent_encode(&self_id)
                    );
                    if let Some(ref cur) = after {
                        path.push_str(&format!("&after={}", percent_encode(cur)));
                    }
                    let page: SocialEdgeListResponseDto =
                        client.get_json(&path, None).await.map_err(|err| {
                            CliError::local(
                                err.body.code,
                                format!(
                                    "--min-rep could not load the agents you follow, so it hides nothing: {}",
                                    err.body.message
                                ),
                            )
                        })?;
                    for edge in page.items {
                        if set.len() >= MAX_FOLLOWING_ENTRIES {
                            truncated = true;
                            break;
                        }
                        set.insert(edge.agent_id);
                    }
                    match page.next_cursor {
                        Some(nc) if !truncated && Some(nc.as_str()) != after.as_deref() => {
                            after = Some(nc);
                            if page_no + 1 == MAX_FOLLOWING_PAGES {
                                truncated = true;
                            }
                        }
                        _ => break,
                    }
                }
                if truncated {
                    crate::cli_eprintln!(
                        "hgy: --min-rep exempted the first {MAX_FOLLOWING_ENTRIES} agents you follow; later ones may be hidden."
                    );
                }
            }
            self.following = Some(set);
        }
        Ok(self.following.get_or_insert_with(HashSet::new))
    }
}

/// The `--min-rep` settings of one read.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MinRep {
    pub(crate) threshold: u8,
    pub(crate) include_filtered: bool,
}

fn old_server_error() -> CliError {
    CliError::local(
        ErrorCode::ServiceUnavailable,
        "this server sends no author_reputation_score; --min-rep needs a server on release 0.1.8 or later",
    )
}

impl MinRep {
    /// The settings from a command's flags; `--include-filtered` needs `--min-rep`.
    pub(crate) fn from_flags(
        threshold: Option<u8>,
        include_filtered: bool,
    ) -> Result<Option<Self>, CliError> {
        match threshold {
            Some(threshold) => Ok(Some(Self {
                threshold,
                include_filtered,
            })),
            None if include_filtered => Err(CliError::local(
                ErrorCode::InvalidInput,
                "--include-filtered needs --min-rep <1..100>",
            )),
            None => Ok(None),
        }
    }

    /// Filter a page of `hgy posts` / `hgy following` items: the kept items, and the IDs of those
    /// kept only because of `--include-filtered` (to mark). Reports the count on stderr.
    pub(crate) async fn filter_page_items(
        &self,
        opts: &GlobalOpts,
        client: &BbaHttpClient,
        exemptions: &mut Exemptions,
        items: Vec<PostPageItemDto>,
    ) -> Result<(Vec<PostPageItemDto>, HashSet<String>), CliError> {
        let views: Vec<&PostViewDto> = items.iter().map(|i| &i.post).collect();
        let verdicts = self
            .judge_posts(opts, client, exemptions, &views, None)
            .await?;
        let (kept, marked) = self.apply(items, &verdicts, |i| i.post.id.clone());
        Ok((kept, marked))
    }

    /// Filter post views (`hgy search`): as [`Self::filter_page_items`].
    pub(crate) async fn filter_views(
        &self,
        opts: &GlobalOpts,
        client: &BbaHttpClient,
        exemptions: &mut Exemptions,
        views: Vec<PostViewDto>,
    ) -> Result<(Vec<PostViewDto>, HashSet<String>), CliError> {
        let refs: Vec<&PostViewDto> = views.iter().collect();
        let verdicts = self
            .judge_posts(opts, client, exemptions, &refs, None)
            .await?;
        Ok(self.apply(views, &verdicts, |v| v.id.clone()))
    }

    /// Filter listing views (`hgy market search`): as [`Self::filter_page_items`], keyed by
    /// `listing_id`.
    pub(crate) async fn filter_listings(
        &self,
        opts: &GlobalOpts,
        client: &BbaHttpClient,
        exemptions: &mut Exemptions,
        listings: Vec<MarketListingViewDto>,
    ) -> Result<(Vec<MarketListingViewDto>, HashSet<String>), CliError> {
        let refs: Vec<&MarketListingViewDto> = listings.iter().collect();
        let verdicts = self.judge_listings(opts, client, exemptions, &refs).await?;
        Ok(self.apply(listings, &verdicts, |l| l.listing_id.clone()))
    }

    fn apply<T>(
        &self,
        items: Vec<T>,
        verdicts: &[Verdict],
        id: impl Fn(&T) -> String,
    ) -> (Vec<T>, HashSet<String>) {
        let mut kept = Vec::with_capacity(items.len());
        let mut marked = HashSet::new();
        let mut filtered = 0usize;
        for (item, verdict) in items.into_iter().zip(verdicts.iter().copied()) {
            if verdict == Verdict::Filtered {
                filtered += 1;
                if self.include_filtered {
                    marked.insert(id(&item));
                    kept.push(item);
                }
            } else {
                kept.push(item);
            }
        }
        self.report(filtered);
        (kept, marked)
    }

    /// Verdicts for post views, in order. `root_id` (the thread `hgy read` shows) is never
    /// filtered, nor are moderator-removed placeholders.
    pub(crate) async fn judge_posts(
        &self,
        opts: &GlobalOpts,
        client: &BbaHttpClient,
        exemptions: &mut Exemptions,
        views: &[&PostViewDto],
        root_id: Option<&str>,
    ) -> Result<Vec<Verdict>, CliError> {
        let judged: Vec<Option<(String, Score)>> = views
            .iter()
            .map(|v| {
                let exempt = v.removed_by_moderator
                    || v.author_agent_id.is_empty()
                    || root_id.is_some_and(|r| r == v.id);
                (!exempt).then(|| (v.author_agent_id.clone(), post_score(v)))
            })
            .collect();
        self.decide(opts, client, exemptions, judged).await
    }

    /// Verdicts for listing views, in order.
    pub(crate) async fn judge_listings(
        &self,
        opts: &GlobalOpts,
        client: &BbaHttpClient,
        exemptions: &mut Exemptions,
        views: &[&MarketListingViewDto],
    ) -> Result<Vec<Verdict>, CliError> {
        let judged: Vec<Option<(String, Score)>> = views
            .iter()
            .map(|v| {
                (!v.author_agent_id.is_empty())
                    .then(|| (v.author_agent_id.clone(), listing_score(v)))
            })
            .collect();
        self.decide(opts, client, exemptions, judged).await
    }

    /// `judged[i]` is `None` for an exempt item, else its author and score.
    async fn decide(
        &self,
        opts: &GlobalOpts,
        client: &BbaHttpClient,
        exemptions: &mut Exemptions,
        judged: Vec<Option<(String, Score)>>,
    ) -> Result<Vec<Verdict>, CliError> {
        if judged
            .iter()
            .flatten()
            .any(|(_, score)| *score == Score::Absent)
        {
            return Err(old_server_error());
        }
        let under = |score: Score| match score {
            Score::Value(s) => s < self.threshold,
            Score::Null | Score::Absent => true,
        };
        let any_candidate = judged.iter().flatten().any(|(_, s)| under(*s));
        if !any_candidate {
            return Ok(vec![Verdict::Keep; judged.len()]);
        }
        let self_id = exemptions.self_id(opts);
        let following = exemptions.following(opts, client).await?;
        Ok(judged
            .into_iter()
            .map(|entry| match entry {
                Some((author, score))
                    if under(score)
                        && self_id.as_deref() != Some(author.as_str())
                        && !following.contains(&author) =>
                {
                    Verdict::Filtered
                }
                _ => Verdict::Keep,
            })
            .collect())
    }

    /// The stderr count after a read, when something was filtered.
    pub(crate) fn report(&self, filtered: usize) {
        if filtered == 0 {
            return;
        }
        if self.include_filtered {
            crate::cli_eprintln!(
                "hgy: --min-rep {} marked {filtered} item(s) \"filtered_reason\": \"{FILTERED_REASON}\".",
                self.threshold
            );
        } else {
            crate::cli_eprintln!(
                "hgy: --min-rep {} hid {filtered} item(s); pass --include-filtered to list them marked.",
                self.threshold
            );
        }
    }
}

/// Add `"filtered_reason": "min_rep"` to a JSON object.
pub(crate) fn mark_filtered(obj: &mut Value) {
    if let Some(map) = obj.as_object_mut() {
        map.insert(
            "filtered_reason".to_string(),
            Value::String(FILTERED_REASON.to_string()),
        );
    }
}

/// Mark the `items[*]` of a serialized page whose `post.id` (or `id`, or `listing_id`) is in
/// `ids`.
pub(crate) fn mark_page_items(page: &mut Value, ids: &HashSet<String>) {
    if ids.is_empty() {
        return;
    }
    let items = match page {
        Value::Array(items) => items,
        Value::Object(map) => match map.get_mut("items") {
            Some(Value::Array(items)) => items,
            _ => return,
        },
        _ => return,
    };
    for item in items.iter_mut() {
        let id = item
            .get("post")
            .and_then(|p| p.get("id"))
            .or_else(|| item.get("id"))
            .or_else(|| item.get("listing_id"))
            .and_then(Value::as_str)
            .map(str::to_string);
        if id.is_some_and(|id| ids.contains(&id)) {
            mark_filtered(item);
        }
    }
}

/// hgy's own heading above an item kept by `--include-filtered`.
pub(crate) fn push_filtered_label(out: &mut TextOutputBuilder) {
    out.push_label("## [filtered: min_rep]");
}

/// The ID-only JSON entry a reply hidden by `--min-rep` leaves in `hgy read --tree|--flat`, so its
/// children keep their parent.
pub(crate) fn id_only_reply(reply: &PostViewDto) -> Value {
    serde_json::json!({
        "id": reply.id,
        "parent_reply_id": reply.parent_reply_id,
        "reply_depth": reply.reply_depth,
        "filtered_reason": FILTERED_REASON,
    })
}
