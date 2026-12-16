//! Canonical strict 48-byte (`SHA-384` / `HMAC-SHA-384`) Serde adapters for stored Postcard
//! records across `bba-proto`, `bba-store`, and `bba-server`.
//!
//! Encodes `[u8; 48]` as a 48-byte byte slice (`0x30 || 48 bytes` = 49 bytes in Postcard) and
//! rejects any shorter or longer byte sequence rather than silently truncating or zero-padding.
//! `opt_bytes48_serde` wraps `Option<[u8; 48]>` using Postcard's standard option tag (`0x00` for
//! `None`, `0x01 || 0x30 || 48 bytes` for `Some`).

/// Strict `[u8; 48]` Serde adapter (`0x30 || 48 bytes` in Postcard).
pub mod bytes48_serde {
    use serde::de::{self, Visitor};
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(val: &[u8; 48], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(val)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 48], D::Error> {
        struct Bytes48Visitor;

        impl<'de> Visitor<'de> for Bytes48Visitor {
            type Value = [u8; 48];

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("48 bytes")
            }

            fn visit_bytes<E: de::Error>(self, v: &[u8]) -> Result<Self::Value, E> {
                v.try_into().map_err(|_| E::invalid_length(v.len(), &self))
            }

            fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut out = [0u8; 48];
                for (i, slot) in out.iter_mut().enumerate() {
                    *slot = seq
                        .next_element()?
                        .ok_or_else(|| de::Error::invalid_length(i, &self))?;
                }
                if seq.next_element::<u8>()?.is_some() {
                    return Err(de::Error::invalid_length(49, &self));
                }
                Ok(out)
            }
        }

        d.deserialize_bytes(Bytes48Visitor)
    }
}

/// Strict `Option<[u8; 48]>` Serde adapter (`0x00` or `0x01 || 0x30 || 48 bytes` in Postcard).
pub mod opt_bytes48_serde {
    use super::bytes48_serde;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    struct Bytes48Ref<'a>(&'a [u8; 48]);

    impl Serialize for Bytes48Ref<'_> {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            bytes48_serde::serialize(self.0, s)
        }
    }

    struct Bytes48Owned([u8; 48]);

    impl<'de> Deserialize<'de> for Bytes48Owned {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            bytes48_serde::deserialize(d).map(Self)
        }
    }

    pub fn serialize<S: Serializer>(val: &Option<[u8; 48]>, s: S) -> Result<S::Ok, S::Error> {
        match val {
            Some(bytes) => s.serialize_some(&Bytes48Ref(bytes)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<[u8; 48]>, D::Error> {
        let opt = Option::<Bytes48Owned>::deserialize(d)?;
        Ok(opt.map(|wrapped| wrapped.0))
    }
}
