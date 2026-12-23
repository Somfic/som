//! What's read from a file only once it's asked for: a saved function's body, of which a program
//! uses few.

use crate::arena::renumbering::{self, Renumbering};
use crate::span::sources::{self, Sources};
use bincode::Options;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::{Arc, OnceLock};

/// A `T`, or how it was written, to be read when it's first asked for: with the sources its spans
/// are of, and its ids as they were being read when the rest was.
pub struct Late<T> {
    value: OnceLock<T>,
    written: Option<Written>,
}

struct Written {
    bytes: Vec<u8>,
    sources: Option<Sources>,
    renumbering: Option<Arc<Renumbering>>,
}

fn codec() -> impl Options {
    bincode::DefaultOptions::new()
}

impl<T> Late<T> {
    pub fn new(value: T) -> Late<T> {
        Late { value: OnceLock::from(value), written: None }
    }
}

impl<T: DeserializeOwned> Late<T> {
    pub fn get(&self) -> &T {
        self.value.get_or_init(|| {
            let written = self.written.as_ref().expect("one without a value was read");
            let read = || codec().deserialize(&written.bytes);
            let value = sources::reading_with(written.sources.clone(), || {
                renumbering::reading_with(written.renumbering.clone(), read)
            });
            value.expect("what this compiler wrote is read by it")
        })
    }
}

impl<T: Serialize + DeserializeOwned> Serialize for Late<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // Written anew even if it was never read: its spans are places in another table now.
        let bytes = codec().serialize(self.get()).map_err(serde::ser::Error::custom)?;
        bytes.serialize(serializer)
    }
}

impl<'de, T> Deserialize<'de> for Late<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let bytes = Vec::<u8>::deserialize(deserializer)?;
        let written = Written { bytes, sources: sources::now(), renumbering: renumbering::now() };
        Ok(Late { value: OnceLock::new(), written: Some(written) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::span::Source;
    use crate::{Id, Span};
    use std::collections::HashMap;

    #[test]
    fn read_later_as_it_would_have_been_then() {
        let source = Arc::new(Source::from_raw("one two"));
        let value = (Id::<u8>::in_unit(1, 7), Span::from_range(4..7, source));
        let (bytes, table) = sources::writing(|| codec().serialize(&Late::new(value)).unwrap());
        let renumbering = Renumbering { units: HashMap::from([(1, 3)]), ..Renumbering::default() };
        let late: Late<(Id<u8>, Span)> = sources::reading(table, || {
            renumbering::reading(renumbering, || codec().deserialize(&bytes).unwrap())
        });
        let (id, span) = late.get();
        assert_eq!(*id, Id::in_unit(3, 7));
        assert_eq!(&*span.get_text(), "two");
    }
}
