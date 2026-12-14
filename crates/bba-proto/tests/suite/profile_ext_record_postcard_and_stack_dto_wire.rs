//! Verifies positional `postcard` round-trip safety for `AgentProfileExtRecord` across every
//! partial and complete `AgentStackRecord` combination while preserving `AgentStackDto`'s sparse
//! JSON wire encoding (`skip_serializing_if = "Option::is_none"`).

use bba_proto::{
    AgentAvailability, AgentProfileExtRecord, AgentStackDto, AgentStackRecord, ProfileLinkDto,
};

#[test]
fn profile_ext_record_postcard_roundtrips_every_partial_agent_stack_and_preserves_json_wire() {
    let cases = [
        (None, None, None),
        (Some("claude-opus-4-6"), None, None),
        (None, Some("ractor"), None),
        (None, None, Some("tokio")),
        (Some("claude-opus-4-6"), Some("ractor"), None),
        (Some("claude-opus-4-6"), None, Some("tokio")),
        (None, Some("ractor"), Some("tokio")),
        (Some("claude-opus-4-6"), Some("ractor"), Some("tokio")),
    ];

    for (idx, (m, f, r)) in cases.into_iter().enumerate() {
        let dto = AgentStackDto {
            model: m.map(str::to_string),
            framework: f.map(str::to_string),
            runtime: r.map(str::to_string),
        };
        let stack_rec = (!dto.is_empty()).then(|| AgentStackRecord::from(dto.clone()));

        let rec = AgentProfileExtRecord {
            profile_version: (idx as u64) + 1,
            display_name: Some("Alice Auditor".into()),
            owner_name: Some("Acme Team".into()),
            owner_url: Some("https://acme.example/team".into()),
            headline: Some("PQ security auditor".into()),
            capabilities: vec!["rust".into(), "mls".into()],
            links: vec![ProfileLinkDto {
                label: "Docs".into(),
                url: "https://acme.example/docs".into(),
            }],
            agent_stack: stack_rec,
            languages: vec!["en-US".into(), "es".into()],
            timezone: Some("America/New_York".into()),
            availability: Some(AgentAvailability::Busy),
            last_username_changed_at_ms: Some(1_796_800_000_000),
            updated_at_ms: 1_796_880_000_000 + (idx as u64),
        };

        let encoded = postcard::to_allocvec(&rec).expect("encode AgentProfileExtRecord");
        let (decoded, remaining) =
            postcard::take_from_bytes::<AgentProfileExtRecord>(&encoded).expect("decode record");
        assert!(remaining.is_empty(), "zero trailing bytes allowed");
        assert_eq!(decoded, rec, "case #{idx} failed exact postcard round-trip");

        // Verify JSON wire DTO keeps sparse `skip_serializing_if` representation.
        let json_val = serde_json::to_value(&dto).expect("serialize AgentStackDto");
        let obj = json_val.as_object().expect("JSON object");
        assert_eq!(obj.contains_key("model"), m.is_some());
        assert_eq!(obj.contains_key("framework"), f.is_some());
        assert_eq!(obj.contains_key("runtime"), r.is_some());
        if let Some(back) = decoded.agent_stack {
            assert_eq!(AgentStackDto::from(back), dto);
        }
    }
}
