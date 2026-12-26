//! What each formatter takes from an `.editorconfig`: which keys, by which syntax, for which files.

use super::sections::{self, Section};
use std::collections::BTreeSet;
use std::path::Path;

/// The formatter that reads it. Biome takes only `indent_size` for a width, and neither quotes nor
/// a line length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    Biome,
    Prettier { major: u64 },
}

/// Any version: they take the same keys.
pub const PRETTIER: Reader = Reader::Prettier { major: 3 };

/// The formatter option a key sets.
pub fn option(key: &str, reader: Reader) -> Option<&'static str> {
    Some(match key {
        "indent_style" => "indent-style",
        "indent_size" => "indent-width",
        "tab_width" if reader != Reader::Biome => "indent-width",
        "quote_type" if reader != Reader::Biome => "quote-style",
        "max_line_length" if reader != Reader::Biome => "line-width",
        "end_of_line" => "line-ending",
        _ => return None,
    })
}

/// Its sections; `None` where the formatter cannot parse it, and so ignores it.
pub fn parse(text: &str, reader: Reader) -> Option<Vec<Section>> {
    match reader {
        Reader::Prettier { major: 1 | 2 } => Some(sections::lenient(text)),
        Reader::Prettier { .. } => sections::strict(text),
        Reader::Biome => sections::biome(text),
    }
}

/// The options an `.editorconfig` sets for a file, given from its directory.
pub fn set_for(text: &str, file: &Path, reader: Reader) -> BTreeSet<&'static str> {
    let sections = parse(text, reader).unwrap_or_default();
    let named = sections.iter().filter(|s| s.names(file)).flat_map(|s| &s.pairs);
    named.filter_map(|(k, _)| option(k, reader)).collect()
}

/// Whether it is a root of its own: what is above it does not apply.
pub fn is_root(text: &str, reader: Reader) -> bool {
    let bare = |l: &str| l.to_lowercase().split_whitespace().collect::<String>();
    let mut top = text.lines().map(bare).take_while(|l| !l.starts_with('['));
    parse(text, reader).is_some() && top.any(|l| l == "root=true")
}
