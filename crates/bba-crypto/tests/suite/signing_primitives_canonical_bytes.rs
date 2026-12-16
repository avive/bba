//! Verifies deterministic big-endian canonical byte layouts produced by
//! `bba_crypto::signing_primitives`.

use bba_crypto::{
    push_bool, push_hdr, push_lp, push_opt, push_opt_lp, push_opt_u8, push_opt_u32, push_opt_u64,
    push_str_list, push_u8, push_u16, push_u32, push_u32_count, push_u64, push_u64_list,
};
use bba_proto::CipherSuiteId;

#[test]
fn signing_primitives_emit_exact_canonical_big_endian_bytes() {
    let mut buf = push_hdr("bba-test-v2", 2, CipherSuiteId::MlDsa87);
    let mut expected = Vec::new();
    expected.extend_from_slice(b"bba-test-v2\0");
    expected.extend_from_slice(&2u16.to_be_bytes());
    expected.extend_from_slice(&(CipherSuiteId::MlDsa87 as u16).to_be_bytes());
    assert_eq!(buf, expected);

    push_u8(&mut buf, 0x07);
    push_bool(&mut buf, false);
    push_bool(&mut buf, true);
    push_u16(&mut buf, 0x1234);
    push_u32(&mut buf, 0x89AB_CDEF);
    push_u64(&mut buf, 0x0102_0304_0506_0708);
    push_u32_count(&mut buf, 3);
    push_lp(&mut buf, b"hi");
    push_opt_lp(&mut buf, None);
    push_opt_lp(&mut buf, Some("hé"));
    push_opt_u8(&mut buf, None);
    push_opt_u8(&mut buf, Some(9));
    push_opt_u32(&mut buf, None);
    push_opt_u32(&mut buf, Some(42));
    push_opt_u64(&mut buf, None);
    push_opt_u64(&mut buf, Some(99));
    push_u64_list(&mut buf, &[10, 20]);
    push_str_list(&mut buf, &["zeta", "alpha"]);
    push_opt(&mut buf, None::<&u16>, |out, &v| push_u16(out, v));
    push_opt(&mut buf, Some(&0xCAFEu16), |out, &v| push_u16(out, v));

    expected.push(0x07);
    expected.push(0x00);
    expected.push(0x01);
    expected.extend_from_slice(&0x1234u16.to_be_bytes());
    expected.extend_from_slice(&0x89AB_CDEFu32.to_be_bytes());
    expected.extend_from_slice(&0x0102_0304_0506_0708u64.to_be_bytes());
    expected.extend_from_slice(&3u32.to_be_bytes());
    expected.extend_from_slice(&2u32.to_be_bytes());
    expected.extend_from_slice(b"hi");
    expected.push(0x00);
    expected.push(0x01);
    expected.extend_from_slice(&(3u32).to_be_bytes()); // "hé" is 3 UTF-8 bytes
    expected.extend_from_slice("hé".as_bytes());
    expected.push(0x00);
    expected.extend_from_slice(&[0x01, 9]);
    expected.push(0x00);
    expected.push(0x01);
    expected.extend_from_slice(&42u32.to_be_bytes());
    expected.push(0x00);
    expected.push(0x01);
    expected.extend_from_slice(&99u64.to_be_bytes());
    expected.extend_from_slice(&2u32.to_be_bytes());
    expected.extend_from_slice(&10u64.to_be_bytes());
    expected.extend_from_slice(&20u64.to_be_bytes());
    // String list preserves exact wire order ("zeta" before "alpha").
    expected.extend_from_slice(&2u32.to_be_bytes());
    expected.extend_from_slice(&4u32.to_be_bytes());
    expected.extend_from_slice(b"zeta");
    expected.extend_from_slice(&5u32.to_be_bytes());
    expected.extend_from_slice(b"alpha");
    expected.push(0x00);
    expected.push(0x01);
    expected.extend_from_slice(&0xCAFEu16.to_be_bytes());

    assert_eq!(buf, expected);
}
