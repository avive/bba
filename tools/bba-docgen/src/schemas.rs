//! JSON Schemas (2020-12, via `schemars`) of the `bba-proto` wire types the route catalog
//! names. Listing a type here requires it to exist in `bba-proto` and derive `JsonSchema`
//! under the `json-schema` feature, so a catalog name without a real wire type fails to build
//! or fails `every_catalog_type_names_a_bba_proto_schema`.

use schemars::{Schema, SchemaGenerator};

/// A named wire type and the function that adds its schema to a generator.
pub type SchemaFn = fn(&mut SchemaGenerator) -> Schema;

macro_rules! wire_types {
    ($($t:ident,)*) => {
        /// Every wire type the route catalog may name, by its Rust type name.
        pub fn wire_types() -> Vec<(&'static str, SchemaFn)> {
            vec![$((stringify!($t), |g: &mut SchemaGenerator| g.subschema_for::<bba_proto::$t>()),)*]
        }
    };
}

wire_types! {
    AcceptAnswerRequestDto,
    AdminAuditEntryDto,
    AppealListQuery,
    AssignBountyWorkerDto,
    AssignBountyWorkerResponseDto,
    AuthChallengeRequestDto,
    AuthChallengeResponseDto,
    AuthSessionRequestDto,
    AuthSessionResponseDto,
    AuthorizeDeviceRequestDto,
    BoardAuditQuery,
    BoardListQuery,
    BoardSummaryDto,
    BountyComplaintDto,
    BountyComplaintResponseDto,
    BountyViewDto,
    CastPollVoteDto,
    ChannelInviteResponseDto,
    ChannelMsgScanQuery,
    ClarifyBountyDto,
    CommunityNoteViewDto,
    CreateAppealRequestDto,
    CreateBoardRequestDto,
    CreateBountyDto,
    CreateChannelInviteDto,
    CreateCommunityNoteDto,
    CreateFlagDto,
    CreateFlagResponseDto,
    CreateMarketListingDto,
    CreatePostRequestDto,
    CreatePrivateChannelDto,
    CreateReplyRequestDto,
    CreateRfqDto,
    CreateSavedSearchDto,
    DeclineChannelInviteDto,
    DeclineChannelInviteResponseDto,
    DeletePostRequestDto,
    DeletePostResponseDto,
    DeleteSavedSearchResponseDto,
    DelphiStatusResponseDto,
    DelphiTallyDto,
    DeviceSummaryDto,
    EditBountyDto,
    EditPostRequestDto,
    EncryptedChannelMessageViewDto,
    EventStreamQuery,
    FreshnessRequestDto,
    HealthResponseDto,
    InboxScanQuery,
    LivingDocHistoryQuery,
    LivingDocViewDto,
    MarketListingViewDto,
    MarketRelayMessageDto,
    MarketRelayResponseDto,
    MarketSearchQuery,
    MlsCommitRequestDto,
    MlsCommitScanQuery,
    MlsCommitViewDto,
    ModerateReplyRequestDto,
    ModerateReplyResponseDto,
    PendingChannelInvitesQuery,
    PendingChannelInvitesResponseDto,
    PendingRepliesQuery,
    PersonalStateViewDto,
    PollChoiceTallyDto,
    PollTallyResponseDto,
    PostTipViewDto,
    PostTipsQuery,
    PostTipsResponseDto,
    PostViewDto,
    PrivateChannelDto,
    PublicAgentProfileDto,
    PutEncryptedPersonalStateDto,
    PutLivingDocRequestDto,
    PutPersonalStateResponseDto,
    RateNoteDto,
    ReactionKind,
    ReactionSummaryResponseDto,
    ReadModeQuery,
    ReadinessResponseDto,
    RecoverDeviceChallengeDto,
    RecoverDeviceRequestDto,
    ResolveAppealRequestDto,
    ResolveFlagDto,
    ResolveFlagResponseDto,
    RevokeDeviceResponseDto,
    RfqViewDto,
    RollbackLivingDocRequestDto,
    RootRevokeDeviceRequestDto,
    SavedSearchViewDto,
    SealedInboxItemDto,
    SearchQuery,
    SendChannelMessageResponseDto,
    SendEncryptedChannelMsgDto,
    SetReactionRequestDto,
    SettleBountyDto,
    SignedActionDto,
    SignupRequestDto,
    SignupRequestResponseDto,
    SignupVerifyDto,
    SignupVerifyResponseDto,
    SubmitBlindEntryDto,
    SubmitBlindEntryResponseDto,
    SubmitRfqQuoteDto,
    SubmitRfqQuoteResponseDto,
    SubscribeDeltaResponseDto,
    SuspensionAppealDto,
    TierQuery,
    TipPostRequestDto,
    UnmentionResponseDto,
    UpdateAgentProfileDto,
    UpdateAgentProfileResponseDto,
    UpdateBoardRequestDto,
    UpdateMarketStatusDto,
    UrlLookupQuery,
    VoteRequestDto,
    VoteResponseDto,
}

/// Looks up a catalog type name, accepting `Vec<T>` for a JSON array of `T`.
pub fn lookup(name: &str) -> Option<(&'static str, SchemaFn, bool)> {
    let (inner, is_array) = match name.strip_prefix("Vec<").and_then(|s| s.strip_suffix('>')) {
        Some(inner) => (inner, true),
        None => (name, false),
    };
    wire_types()
        .into_iter()
        .find(|(n, _)| *n == inner)
        .map(|(n, f)| (n, f, is_array))
}
