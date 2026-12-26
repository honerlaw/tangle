//! What each formatter takes from an `.editorconfig`: which keys, by which syntax, for which files.

use super::sections::{self, Section};

/// The formatter that reads it. Biome takes only `indent_size` for a width, and neither quotes nor
/// a line length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    Biome,
    Prettier { major: u64 },
}

impl Reader {
    /// Prettier 1 and 2, which read an `.editorconfig` otherwise than 3.
    pub fn is_old(self) -> bool {
        matches!(self, Reader::Prettier { major: 1 | 2 })
    }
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

/// Whether it is a root of its own: what is above it does not apply. Prettier 3 takes any value
/// but these for a yes, and the last line counts.
pub fn is_root(text: &str, reader: Reader) -> bool {
    let top = text.lines().map(str::trim).take_while(|l| !l.starts_with('['));
    let said = top.filter_map(|l| {
        if reader.is_old() {
            let (key, value) = l.split(['#', ';']).next()?.split_once(['=', ':'])?;
            (key.trim() == "root").then(|| value.trim().eq_ignore_ascii_case("true"))
        } else {
            let (key, value) = l.split_once('=')?;
            let no = ["", "\"\"", "0", "false"].contains(&value.trim().to_lowercase().as_str());
            key.trim().eq_ignore_ascii_case("root").then_some(!no)
        }
    });
    said.last().unwrap_or(false)
}
