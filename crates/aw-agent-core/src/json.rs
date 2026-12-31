//! Bounded JSON ingress for untyped objects. Typed protocols keep their own readers.
use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{map::Entry, Map, Number, Value};
use std::fmt;

/// Container ceiling for provider objects, including nested arrays.
pub const MAX_DEPTH: usize = 64;

/// Parse exactly one object, counting the root as depth one. Compare decoded
/// keys before inserting values; never include the input in a diagnostic.
pub fn object(bytes: &[u8], max_bytes: usize, max_depth: usize) -> crate::Result<Value> {
    if bytes.len() > max_bytes {
        return Err(crate::Error::Limit("JSON object exceeds byte budget"));
    }
    let mut reader = serde_json::Deserializer::from_slice(bytes);
    (&mut reader)
        .deserialize_map(Depth(max_depth))
        .and_then(|object| reader.end().map(|()| object))
        .map_err(|_| crate::Error::Protocol("invalid or ambiguous JSON object"))
}

#[derive(Clone, Copy)]
struct Depth(usize);

impl Depth {
    fn descend<E: de::Error>(self) -> Result<Self, E> {
        self.0
            .checked_sub(1)
            .map(Self)
            .ok_or_else(|| E::custom("JSON nesting exceeds limit"))
    }
}

impl<'de> DeserializeSeed<'de> for Depth {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, reader: D) -> Result<Value, D::Error> {
        reader.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Depth {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a bounded JSON value")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Value, M::Error> {
        let child = self.descend::<M::Error>()?;
        let mut object = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            let Entry::Vacant(slot) = object.entry(key) else {
                return Err(de::Error::custom("duplicate JSON key"));
            };
            slot.insert(map.next_value_seed(child)?);
        }
        Ok(Value::Object(object))
    }

    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Value, S::Error> {
        let child = self.descend::<S::Error>()?;
        let mut array = Vec::new();
        while let Some(item) = seq.next_element_seed(child)? {
            array.push(item);
        }
        Ok(Value::Array(array))
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Value, E> {
        Number::from_f64(value)
            .map(Value::Number)
            .ok_or_else(|| E::custom("non-finite JSON number"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_unique_object_on_original_bytes() {
        let bytes = br#" {"x":[{"y":true},null,-1,2,3.5,"ok"]} "#;
        assert_eq!(
            object(bytes, bytes.len(), 3).unwrap(),
            serde_json::json!({"x":[{"y":true},null,-1,2,3.5,"ok"]})
        );
        assert!(object(bytes, bytes.len() - 1, 3).is_err());
        assert!(object(bytes, bytes.len(), 2).is_err());
        assert!(object(b"{}", 2, 0).is_err());
        assert!(object(b"{}", 2, 1).is_ok());
        for invalid in [
            "[]",
            "null",
            "{} {}",
            r#"{"secret":1,"secret":2}"#,
            r#"{"x":[{"secret":1,"\u0073ecret":2}]}"#,
        ] {
            let err = object(invalid.as_bytes(), 128, 3).unwrap_err();
            assert!(!err.to_string().contains("secret"));
        }
    }
}
