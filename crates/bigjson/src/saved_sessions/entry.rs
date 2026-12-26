//! An object in a state that anybody can have written: its fields stay text until they
//! are asked for, and those that nobody asks for stay text for good. So they take no
//! more memory than in the file.

use std::collections::BTreeMap;
use std::collections::btree_map;
use std::fmt;

use bigjson_text::sessions;
use serde::de::{Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::value::RawValue;

pub(super) struct Entry<'a>(BTreeMap<String, &'a RawValue>);

impl<'a> Entry<'a> {
    pub fn read(text: &'a str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|error| sessions::not_as_expected(error).into())
    }

    /// Takes a field out. `null` is as good as none.
    pub fn take<T: Deserialize<'a>>(&mut self, name: &str) -> Result<Option<T>, String> {
        let value = self.0.remove(name).filter(|value| value.get() != "null");
        let read = value.map(|value| serde_json::from_str(value.get()));
        read.transpose()
            .map_err(|error| sessions::field_not_as_expected(error, name).into())
    }

    pub fn need<T: Deserialize<'a>>(&mut self, name: &str) -> Result<T, String> {
        self.take(name)?
            .ok_or_else(|| sessions::field_missing(name).into())
    }

    /// The objects in a list, one after the other. None when there is no list.
    pub fn list(&mut self, name: &str) -> Result<Vec<Self>, String> {
        let list: Vec<&RawValue> = self.take(name)?.unwrap_or_default();
        list.into_iter()
            .map(|entry| Self::read(entry.get()))
            .collect()
    }

    /// Reads a field and leaves it there. `None` also when it is of another kind.
    pub fn peek<T: Deserialize<'a>>(&self, name: &str) -> Option<T> {
        let value = self.0.get(name)?;
        serde_json::from_str(value.get()).ok()
    }

    /// The fields that nobody has taken.
    pub fn others(&mut self) -> BTreeMap<String, Box<RawValue>> {
        let others = std::mem::take(&mut self.0).into_iter();
        others
            .map(|(name, value)| (name, value.to_owned()))
            .collect()
    }
}

impl<'de: 'a, 'a> Deserialize<'de> for Entry<'a> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Fields;

        impl<'de> Visitor<'de> for Fields {
            type Value = Entry<'de>;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str(sessions::AN_OBJECT.as_str())
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut fields = BTreeMap::new();
                while let Some(name) = map.next_key::<String>()? {
                    match fields.entry(name) {
                        btree_map::Entry::Vacant(place) => place.insert(map.next_value()?),
                        btree_map::Entry::Occupied(_) => {
                            return Err(A::Error::custom(&sessions::FIELD_TWICE));
                        }
                    };
                }
                Ok(Entry(fields))
            }
        }

        deserializer.deserialize_map(Fields)
    }
}

/// About how many values a JSON text has, and never fewer: one more than the commas and
/// the brackets that open something.
pub(super) fn values(text: &str) -> usize {
    let (mut count, mut in_text, mut is_escaped) = (1, false, false);
    for byte in text.bytes() {
        if in_text {
            match byte {
                _ if is_escaped => is_escaped = false,
                b'\\' => is_escaped = true,
                b'"' => in_text = false,
                _ => {}
            }
        } else {
            match byte {
                b'"' => in_text = true,
                b',' | b'[' | b'{' => count += 1,
                _ => {}
            }
        }
    }
    count
}
