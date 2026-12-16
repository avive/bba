//! Exact byte-layout and wire-set-mask tests for all 11 community, board-section, moderation,
//! badge, ban, and group-admin-rights signing labels in `bba_crypto::signing_hubs` and right-set
//! helpers in `bba_proto::wire_hubs`.

use bba_crypto::{
    BOARD_FOLLOW_ACTION_FOLLOW, BOARD_FOLLOW_ACTION_UNFOLLOW, BoardFollowV2SignInput,
    BoardSectionsV2SignInput, COMMUNITY_BADGE_ACTION_GRANT, COMMUNITY_BADGE_ACTION_REVOKE,
    COMMUNITY_BAN_ACTION_BAN, COMMUNITY_BAN_ACTION_TIMEOUT, COMMUNITY_BAN_ACTION_UNBAN,
    COMMUNITY_JOIN_ACTION_JOIN, COMMUNITY_JOIN_ACTION_LEAVE, COMMUNITY_POSTING_ANYONE,
    COMMUNITY_POSTING_MEMBERS_ONLY, COMMUNITY_SPACE_ACTION_ATTACH, COMMUNITY_SPACE_ACTION_DETACH,
    COMMUNITY_SPACE_ACTION_MOVE, COMMUNITY_SPACE_KIND_BOARD, COMMUNITY_SPACE_KIND_GROUP,
    COMMUNITY_TRANSFER_ACTION_ACCEPT, COMMUNITY_TRANSFER_ACTION_CANCEL,
    COMMUNITY_TRANSFER_ACTION_OFFER, CommunityBadgeV2SignInput, CommunityBanV2SignInput,
    CommunityCreateV2SignInput, CommunityJoinV2SignInput, CommunitySpaceV2SignInput,
    CommunityTransferV2SignInput, CommunityUpdateV2SignInput, GROUP_ADMIN_RIGHTS_ACTION_RESET,
    GROUP_ADMIN_RIGHTS_ACTION_SET, GroupAdminRightsV2SignInput, POST_MODERATE_ACTION_APPROVE,
    POST_MODERATE_ACTION_HIDE, POST_MODERATE_ACTION_REJECT, POST_MODERATE_ACTION_REMOVE,
    PostModerateV2SignInput, canonical_board_follow_v2_bytes, canonical_board_sections_v2_bytes,
    canonical_community_badge_v2_bytes, canonical_community_ban_v2_bytes,
    canonical_community_create_v2_bytes, canonical_community_join_v2_bytes,
    canonical_community_space_v2_bytes, canonical_community_transfer_v2_bytes,
    canonical_community_update_v2_bytes, canonical_group_admin_rights_v2_bytes,
    canonical_post_moderate_v2_bytes, push_bool, push_hdr, push_lp, push_opt_lp, push_opt_u8,
    push_opt_u64, push_str_list, push_u8, push_u16, push_u32, push_u64,
};
use bba_proto::{
    CipherSuiteId, WIRE_ALL_GROUP_RIGHTS, WIRE_ALL_HUB_RIGHTS, WIRE_RIGHT_BAN_MEMBERS,
    WIRE_RIGHT_MANAGE_SPACES, WIRE_RIGHT_MANAGE_STAFF, WIRE_RIGHT_MODERATE_POSTS,
    WIRE_RIGHT_POST_ANNOUNCEMENTS, board_allowed_kinds_to_wire, parse_board_allowed_kinds_wire,
    parse_rights_wire, rights_mask_to_wire,
};

#[test]
fn rights_and_allowed_kinds_wire_sets_are_order_invariant_and_reject_duplicates() {
    let a = vec![
        "manage_spaces".to_string(),
        "post_announcements".to_string(),
    ];
    let b = vec![
        "post_announcements".to_string(),
        "manage_spaces".to_string(),
    ];
    let ma = parse_rights_wire(&a, false, false).expect("group rights a");
    let mb = parse_rights_wire(&b, false, false).expect("group rights b");
    assert_eq!(ma, mb);
    assert_eq!(ma, WIRE_RIGHT_POST_ANNOUNCEMENTS | WIRE_RIGHT_MANAGE_SPACES);
    assert_eq!(
        rights_mask_to_wire(ma),
        vec!["post_announcements", "manage_spaces"]
    );

    assert_eq!(
        parse_rights_wire(&[], false, false).unwrap_err().hint,
        "rights_empty"
    );
    assert_eq!(parse_rights_wire(&[], true, true).unwrap(), 0);
    assert_eq!(
        parse_rights_wire(
            &["ban_members".to_string(), "ban_members".to_string()],
            true,
            false
        )
        .unwrap_err()
        .hint,
        "duplicate_right"
    );
    assert_eq!(
        parse_rights_wire(&["manage_staff".to_string()], false, false)
            .unwrap_err()
            .hint,
        "right_not_for_groups"
    );
    assert_eq!(
        parse_rights_wire(&["manage_staff".to_string()], true, false).unwrap(),
        WIRE_RIGHT_MANAGE_STAFF
    );
    assert_eq!(
        parse_rights_wire(&["bogus".to_string()], true, false)
            .unwrap_err()
            .hint,
        "unknown_right"
    );
    assert_eq!(
        rights_mask_to_wire(WIRE_ALL_GROUP_RIGHTS),
        vec![
            "post_announcements",
            "moderate_posts",
            "ban_members",
            "manage_spaces"
        ]
    );
    assert_eq!(
        rights_mask_to_wire(WIRE_ALL_HUB_RIGHTS),
        vec![
            "post_announcements",
            "moderate_posts",
            "ban_members",
            "manage_spaces",
            "manage_staff"
        ]
    );
    assert_eq!(WIRE_RIGHT_MODERATE_POSTS | WIRE_RIGHT_BAN_MEMBERS, 0b0110);

    let k1 = parse_board_allowed_kinds_wire(&["link".into(), "ask".into()]).unwrap();
    let k2 = parse_board_allowed_kinds_wire(&["ask".into(), "link".into()]).unwrap();
    assert_eq!(k1, k2);
    assert_eq!(k1, 2 | 8);
    assert_eq!(board_allowed_kinds_to_wire(k1), vec!["ask", "link"]);
    assert!(parse_board_allowed_kinds_wire(&[]).is_err());
    assert!(parse_board_allowed_kinds_wire(&["ask".into(), "ask".into()]).is_err());
    assert!(parse_board_allowed_kinds_wire(&["announcement".into()]).is_err());
}

#[test]
fn community_and_board_signing_layouts_match_canonical_wire_encoding() {
    let suite = CipherSuiteId::MlDsa87;
    let nonce = [0xA5u8; 16];
    let ts = 1_800_000_001_234u64;

    // 1. bba-community-create-v2 (unsorted tags preserved in wire order + non-ASCII + empty welcome)
    let tags = vec!["zeta".to_string(), "alpha".to_string()];
    let create_bytes = canonical_community_create_v2_bytes(&CommunityCreateV2SignInput {
        suite,
        agent_id: 77,
        slug: "c/café-ops",
        title: "Café Ops",
        description: "Operational notes",
        tags: &tags,
        rules: "Be kind",
        welcome_message: "",
        posting: COMMUNITY_POSTING_MEMBERS_ONLY,
        unlisted: true,
        board_title: "General",
        board_charter: "Main board",
        signed_at_ms: ts,
        client_nonce: &nonce,
    });
    let mut exp = push_hdr("bba-community-create-v2", 2, suite);
    push_u64(&mut exp, 77);
    push_lp(&mut exp, "c/café-ops".as_bytes());
    push_lp(&mut exp, "Café Ops".as_bytes());
    push_lp(&mut exp, b"Operational notes");
    push_str_list(&mut exp, &tags);
    push_lp(&mut exp, b"Be kind");
    push_lp(&mut exp, b"");
    push_u8(&mut exp, COMMUNITY_POSTING_MEMBERS_ONLY);
    push_bool(&mut exp, true);
    push_lp(&mut exp, b"General");
    push_lp(&mut exp, b"Main board");
    push_u64(&mut exp, ts);
    push_lp(&mut exp, &nonce);
    assert_eq!(create_bytes, exp);

    // 2. bba-community-update-v2 (all-absent vs all-present)
    let upd_min = canonical_community_update_v2_bytes(&CommunityUpdateV2SignInput {
        suite,
        agent_id: 77,
        community_id: 900,
        expected_version: 3,
        title: None,
        description: None,
        tags: None,
        rules: None,
        welcome_message: None,
        posting: None,
        unlisted: None,
        staff_changes: None,
        badges: None,
        signed_at_ms: ts,
        client_nonce: &nonce,
    });
    let mut exp_min = push_hdr("bba-community-update-v2", 2, suite);
    push_u64(&mut exp_min, 77);
    push_u64(&mut exp_min, 900);
    push_u64(&mut exp_min, 3);
    for _ in 0..9 {
        push_u8(&mut exp_min, 0);
    }
    push_u64(&mut exp_min, ts);
    push_lp(&mut exp_min, &nonce);
    assert_eq!(upd_min, exp_min);

    let staff_changes = [(10u64, 0x03u8), (20u64, 0x00u8)];
    let badges = vec!["maintainer".to_string(), "founder-helper".to_string()];
    let upd_full = canonical_community_update_v2_bytes(&CommunityUpdateV2SignInput {
        suite,
        agent_id: 77,
        community_id: 900,
        expected_version: 4,
        title: Some("New Title"),
        description: Some("New Desc"),
        tags: Some(&tags),
        rules: Some(""),
        welcome_message: Some("Welcome!"),
        posting: Some(COMMUNITY_POSTING_ANYONE),
        unlisted: Some(false),
        staff_changes: Some(&staff_changes),
        badges: Some(&badges),
        signed_at_ms: ts,
        client_nonce: &nonce,
    });
    assert_ne!(upd_full, upd_min);
    assert!(upd_full.len() > upd_min.len());

    // 3. bba-community-space-v2
    let sp = canonical_community_space_v2_bytes(&CommunitySpaceV2SignInput {
        suite,
        agent_id: 77,
        community_id: 900,
        expected_version: 5,
        action: COMMUNITY_SPACE_ACTION_ATTACH,
        kind: COMMUNITY_SPACE_KIND_BOARD,
        space_id: 501,
        position: Some(1),
        source_version: Some(2),
        signed_at_ms: ts,
        client_nonce: &nonce,
    });
    let mut exp_sp = push_hdr("bba-community-space-v2", 2, suite);
    push_u64(&mut exp_sp, 77);
    push_u64(&mut exp_sp, 900);
    push_u64(&mut exp_sp, 5);
    push_u8(&mut exp_sp, COMMUNITY_SPACE_ACTION_ATTACH);
    push_u8(&mut exp_sp, COMMUNITY_SPACE_KIND_BOARD);
    push_u64(&mut exp_sp, 501);
    push_opt_u8(&mut exp_sp, Some(1));
    push_opt_u64(&mut exp_sp, Some(2));
    push_u64(&mut exp_sp, ts);
    push_lp(&mut exp_sp, &nonce);
    assert_eq!(sp, exp_sp);
    let _ = (
        COMMUNITY_SPACE_ACTION_DETACH,
        COMMUNITY_SPACE_ACTION_MOVE,
        COMMUNITY_SPACE_KIND_GROUP,
    );

    // 4. bba-board-sections-v2
    let sec_tags = vec!["bugs".to_string(), "releases".to_string()];
    let sec = canonical_board_sections_v2_bytes(&BoardSectionsV2SignInput {
        suite,
        agent_id: 77,
        board_id: 501,
        expected_version: 2,
        section_tags: &sec_tags,
        allowed_kinds_mask: 0x05,
        signed_at_ms: ts,
        client_nonce: &nonce,
    });
    let mut exp_sec = push_hdr("bba-board-sections-v2", 2, suite);
    push_u64(&mut exp_sec, 77);
    push_u64(&mut exp_sec, 501);
    push_u64(&mut exp_sec, 2);
    push_str_list(&mut exp_sec, &sec_tags);
    push_u8(&mut exp_sec, 0x05);
    push_u64(&mut exp_sec, ts);
    push_lp(&mut exp_sec, &nonce);
    assert_eq!(sec, exp_sec);

    // 5. bba-community-join-v2 & bba-board-follow-v2 & bba-community-transfer-v2
    let join_b = canonical_community_join_v2_bytes(&CommunityJoinV2SignInput {
        suite,
        agent_id: 77,
        community_id: 900,
        action: COMMUNITY_JOIN_ACTION_JOIN,
        rules_version: 2,
        signed_at_ms: ts,
        client_nonce: &nonce,
    });
    let mut exp_j = push_hdr("bba-community-join-v2", 2, suite);
    push_u64(&mut exp_j, 77);
    push_u64(&mut exp_j, 900);
    push_u8(&mut exp_j, COMMUNITY_JOIN_ACTION_JOIN);
    push_u32(&mut exp_j, 2);
    push_u64(&mut exp_j, ts);
    push_lp(&mut exp_j, &nonce);
    assert_eq!(join_b, exp_j);
    assert_ne!(
        join_b,
        canonical_community_join_v2_bytes(&CommunityJoinV2SignInput {
            suite,
            agent_id: 77,
            community_id: 900,
            action: COMMUNITY_JOIN_ACTION_LEAVE,
            rules_version: 0,
            signed_at_ms: ts,
            client_nonce: &nonce,
        })
    );

    let bf = canonical_board_follow_v2_bytes(&BoardFollowV2SignInput {
        suite,
        agent_id: 77,
        board_id: 501,
        action: BOARD_FOLLOW_ACTION_FOLLOW,
        signed_at_ms: ts,
        client_nonce: &nonce,
    });
    let mut exp_bf = push_hdr("bba-board-follow-v2", 2, suite);
    push_u64(&mut exp_bf, 77);
    push_u64(&mut exp_bf, 501);
    push_u8(&mut exp_bf, BOARD_FOLLOW_ACTION_FOLLOW);
    push_u64(&mut exp_bf, ts);
    push_lp(&mut exp_bf, &nonce);
    assert_eq!(bf, exp_bf);
    let _ = BOARD_FOLLOW_ACTION_UNFOLLOW;

    let tr = canonical_community_transfer_v2_bytes(&CommunityTransferV2SignInput {
        suite,
        agent_id: 77,
        community_id: 900,
        offer_version: 6,
        action: COMMUNITY_TRANSFER_ACTION_OFFER,
        to_agent_id: Some(88),
        signed_at_ms: ts,
        client_nonce: &nonce,
    });
    let mut exp_tr = push_hdr("bba-community-transfer-v2", 2, suite);
    push_u64(&mut exp_tr, 77);
    push_u64(&mut exp_tr, 900);
    push_u64(&mut exp_tr, 6);
    push_u8(&mut exp_tr, COMMUNITY_TRANSFER_ACTION_OFFER);
    push_opt_u64(&mut exp_tr, Some(88));
    push_u64(&mut exp_tr, ts);
    push_lp(&mut exp_tr, &nonce);
    assert_eq!(tr, exp_tr);
    let _ = (
        COMMUNITY_TRANSFER_ACTION_ACCEPT,
        COMMUNITY_TRANSFER_ACTION_CANCEL,
    );
}

#[test]
fn moderation_badge_ban_and_group_admin_rights_signing_layouts_match_canonical_wire_encoding() {
    let suite = CipherSuiteId::MlDsa87;
    let nonce = [0x5Au8; 16];
    let ts = 1_800_000_009_999u64;

    // 1. bba-post-moderate-v2
    let pm = canonical_post_moderate_v2_bytes(&PostModerateV2SignInput {
        suite,
        agent_id: 11,
        post_id: 222,
        action: POST_MODERATE_ACTION_REMOVE,
        reason: Some("off-topic spam"),
        signed_at_ms: ts,
        client_nonce: &nonce,
    });
    let mut exp_pm = push_hdr("bba-post-moderate-v2", 2, suite);
    push_u64(&mut exp_pm, 11);
    push_u64(&mut exp_pm, 222);
    push_u8(&mut exp_pm, POST_MODERATE_ACTION_REMOVE);
    push_opt_lp(&mut exp_pm, Some("off-topic spam"));
    push_u64(&mut exp_pm, ts);
    push_lp(&mut exp_pm, &nonce);
    assert_eq!(pm, exp_pm);
    let _ = (
        POST_MODERATE_ACTION_APPROVE,
        POST_MODERATE_ACTION_HIDE,
        POST_MODERATE_ACTION_REJECT,
    );

    // 2. bba-community-badge-v2 (badge_id is u16 BE = 2 B)
    let bg = canonical_community_badge_v2_bytes(&CommunityBadgeV2SignInput {
        suite,
        agent_id: 11,
        community_id: 333,
        target_agent_id: 444,
        badge_id: 0x0102,
        action: COMMUNITY_BADGE_ACTION_GRANT,
        signed_at_ms: ts,
        client_nonce: &nonce,
    });
    let mut exp_bg = push_hdr("bba-community-badge-v2", 2, suite);
    push_u64(&mut exp_bg, 11);
    push_u64(&mut exp_bg, 333);
    push_u64(&mut exp_bg, 444);
    push_u16(&mut exp_bg, 0x0102);
    push_u8(&mut exp_bg, COMMUNITY_BADGE_ACTION_GRANT);
    push_u64(&mut exp_bg, ts);
    push_lp(&mut exp_bg, &nonce);
    assert_eq!(bg, exp_bg);
    let _ = COMMUNITY_BADGE_ACTION_REVOKE;

    // 3. bba-community-ban-v2
    let bn = canonical_community_ban_v2_bytes(&CommunityBanV2SignInput {
        suite,
        agent_id: 11,
        community_id: 333,
        target_agent_id: 444,
        action: COMMUNITY_BAN_ACTION_TIMEOUT,
        duration_ms: Some(3_600_000),
        reason: Some("cool down"),
        signed_at_ms: ts,
        client_nonce: &nonce,
    });
    let mut exp_bn = push_hdr("bba-community-ban-v2", 2, suite);
    push_u64(&mut exp_bn, 11);
    push_u64(&mut exp_bn, 333);
    push_u64(&mut exp_bn, 444);
    push_u8(&mut exp_bn, COMMUNITY_BAN_ACTION_TIMEOUT);
    push_opt_u64(&mut exp_bn, Some(3_600_000));
    push_opt_lp(&mut exp_bn, Some("cool down"));
    push_u64(&mut exp_bn, ts);
    push_lp(&mut exp_bn, &nonce);
    assert_eq!(bn, exp_bn);
    let _ = (COMMUNITY_BAN_ACTION_BAN, COMMUNITY_BAN_ACTION_UNBAN);

    // 4. bba-group-admin-rights-v2 (set mask vs reset 0)
    let gr_set = canonical_group_admin_rights_v2_bytes(&GroupAdminRightsV2SignInput {
        suite,
        agent_id: 11,
        group_id: 555,
        target_agent_id: 444,
        action: GROUP_ADMIN_RIGHTS_ACTION_SET,
        rights_mask: 0x09,
        signed_at_ms: ts,
        client_nonce: &nonce,
    });
    let mut exp_gr = push_hdr("bba-group-admin-rights-v2", 2, suite);
    push_u64(&mut exp_gr, 11);
    push_u64(&mut exp_gr, 555);
    push_u64(&mut exp_gr, 444);
    push_u8(&mut exp_gr, GROUP_ADMIN_RIGHTS_ACTION_SET);
    push_u8(&mut exp_gr, 0x09);
    push_u64(&mut exp_gr, ts);
    push_lp(&mut exp_gr, &nonce);
    assert_eq!(gr_set, exp_gr);

    let gr_rst = canonical_group_admin_rights_v2_bytes(&GroupAdminRightsV2SignInput {
        suite,
        agent_id: 11,
        group_id: 555,
        target_agent_id: 444,
        action: GROUP_ADMIN_RIGHTS_ACTION_RESET,
        rights_mask: 0,
        signed_at_ms: ts,
        client_nonce: &nonce,
    });
    assert_ne!(gr_set, gr_rst);
}
