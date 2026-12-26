//! Where a new key goes in an inline table (`format = { … }`), so that the table keeps its
//! comments and, if it is on one line, stays on it.

use toml_edit::{InlineTable, Item, RawString, Value};

/// Space `added`, a key just put in the table at `path`, when that table is inline.
pub fn place(root: &mut Item, path: &[&str], added: &str) {
    // In `{ format.quote-style = "single" }`, `format` has no braces: they are its parent's.
    let mut braces = path.len();
    while braces > 0 && at(root, &path[..braces]).is_some_and(|t| t.is_dotted()) {
        braces -= 1;
    }
    let Some(host) = at(root, &path[..braces]) else {
        return;
    };
    if !several_lines(host) {
        if braces == path.len() {
            close_up(host);
            host.fmt();
            host.set_trailing("");
            host.set_trailing_comma(false);
        } else {
            behind(root, path, added);
        }
        return;
    }
    // Among dotted keys, a new one is written behind its siblings, which need not be last.
    let ends = (braces..path.len())
        .all(|n| at(root, &path[..n]).is_some_and(|t| t.iter().last().is_some_and(|(k, _)| k == path[n])));
    if ends {
        on_its_own_line(root, path, braces, added);
    }
}

/// Drop the space behind each value of a dotted key, which `fmt` does not reach.
fn close_up(table: &mut InlineTable) {
    for (_, value) in table.iter_mut() {
        if let Some(dotted) = value.as_inline_table_mut().filter(|t| t.is_dotted()) {
            close_up(dotted);
        } else {
            value.decor_mut().set_suffix("");
        }
    }
}

/// Give a dotted key the space its last sibling had before what follows.
fn behind(root: &mut Item, path: &[&str], added: &str) {
    let Some(table) = at(root, path) else {
        return;
    };
    let before = table.iter().map(|(k, _)| k.to_string()).filter(|k| k != added).last();
    let Some(last) = before.and_then(|k| table.get_mut(&k)) else {
        return;
    };
    let space = text(last.decor().suffix()).to_string();
    last.decor_mut().set_suffix("");
    if let Some(value) = table.get_mut(added) {
        value.decor_mut().set_prefix(" ");
        value.decor_mut().set_suffix(space);
    }
}

/// Behind the comment of the key that was last, if it has one.
fn on_its_own_line(root: &mut Item, path: &[&str], braces: usize, added: &str) {
    let Some(host) = at(root, &path[..braces]) else {
        return;
    };
    let after = text(Some(host.trailing())).trim_end().to_string();
    host.set_trailing("\n");
    host.set_trailing_comma(true);
    let Some(table) = at(root, path) else {
        return;
    };
    let before = table.iter().map(|(k, _)| k.to_string()).filter(|k| k != added).last();
    if let Some(value) = before.and_then(|k| table.get_mut(&k)) {
        // The line end before `}` when there was no comma; a comment there stays.
        if text(value.decor().suffix()).trim().is_empty() {
            value.decor_mut().set_suffix("");
        }
    }
    if let Some(mut key) = table.key_mut(added) {
        // It holds the space before the whole of a dotted key, too.
        key.leaf_decor_mut().set_prefix(format!("{after}\n  "));
        key.leaf_decor_mut().set_suffix(" ");
    }
    if let Some(value) = table.get_mut(added) {
        value.decor_mut().set_prefix(" ");
        value.decor_mut().set_suffix("");
    }
}

/// The inline table at `path`.
fn at<'a>(root: &'a mut Item, path: &[&str]) -> Option<&'a mut InlineTable> {
    path.iter()
        .try_fold(root, |item, k| item.get_mut(k))?
        .as_inline_table_mut()
}

fn text(raw: Option<&RawString>) -> &str {
    raw.and_then(RawString::as_str).unwrap_or_default()
}

/// Whether there is a line end or a comment between the keys of a table; one inside a value, or
/// behind the closing brace, does not count.
fn several_lines(table: &InlineTable) -> bool {
    let breaks = |raw: Option<&RawString>| text(raw).contains(['\n', '#']);
    breaks(Some(table.trailing()))
        || table.iter().any(|(name, value)| {
            let key = table.key(name).is_some_and(|k| {
                [k.leaf_decor(), k.dotted_decor()]
                    .iter()
                    .any(|d| breaks(d.prefix()) || breaks(d.suffix()))
            });
            let dotted = matches!(value, Value::InlineTable(t) if t.is_dotted() && several_lines(t));
            key || dotted || breaks(value.decor().prefix()) || breaks(value.decor().suffix())
        })
}
