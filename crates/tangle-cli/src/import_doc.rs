//! Writes an import into `tangle.toml`, keeping its comments, order and values.

use anyhow::{Context, Result, bail};
use serde_json::Value;
use tangle_external::import::{Exempt, Fact, Plan};
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, TableLike};

/// `text` with everything `plan` writes added, each exemption for `reason`.
pub fn edited(text: &str, plan: &Plan, reason: Option<&str>) -> Result<String> {
    if plan.facts.is_empty() && (plan.exemptions.is_empty() || reason.is_none()) {
        return Ok(text.to_string());
    }
    let mut doc: DocumentMut = text.parse().context("invalid tangle.toml")?;
    for fact in &plan.facts {
        add_fact(&mut doc, fact)?;
    }
    if let Some(reason) = reason {
        for e in &plan.exemptions {
            add_exemption(&mut doc, e, reason)?;
        }
    }
    Ok(as_before(text, &doc.to_string()))
}

/// `after` with the line ends and byte order mark `before` has, which the parser drops.
fn as_before(before: &str, after: &str) -> String {
    const MARK: char = '\u{feff}';
    let mut out = after.replace("\r\n", "\n");
    if before.contains("\r\n") {
        out = out.replace('\n', "\r\n");
    }
    if before.starts_with(MARK) && !out.starts_with(MARK) {
        out.insert(0, MARK);
    }
    out
}

/// The table at `keys`, made where there is none; only the last one made gets a header.
fn table_at<'a>(root: &'a mut dyn TableLike, keys: &[&str]) -> Result<&'a mut dyn TableLike> {
    let Some((key, rest)) = keys.split_first() else {
        return Ok(root);
    };
    let item = root.entry(key).or_insert_with(|| {
        let mut table = Table::new();
        table.set_implicit(true);
        Item::Table(table)
    });
    let Some(next) = item.as_table_like_mut() else {
        bail!("`{key}` in tangle.toml is not a table");
    };
    table_at(next, rest)
}

fn add_fact(doc: &mut DocumentMut, fact: &Fact) -> Result<()> {
    let Some((name, above)) = fact.at.split_last() else {
        bail!("a fact names no key");
    };
    let keys: Vec<&str> = ["external", fact.tool]
        .into_iter()
        .chain(above.iter().map(String::as_str))
        .collect();
    let table = table_at(doc.as_table_mut(), &keys)?;
    table.insert(name, Item::Value(value(&fact.value)?));
    let parent = keys.iter().try_fold(doc.as_item_mut(), |item, k| item.get_mut(k));
    if let Some(inline) = parent.and_then(Item::as_inline_table_mut) {
        space(inline, name);
    }
    Ok(())
}

/// Space an inline table (`format = { … }`) that `added` is new in. One written over several
/// lines may hold comments: the new key goes on a line of its own, behind the last one's.
fn space(inline: &mut InlineTable, added: &str) {
    if !inline.to_string().contains(['\n', '#']) {
        inline.fmt();
        return;
    }
    let after = inline.trailing().as_str().unwrap_or_default().to_string();
    if let Some(mut key) = inline.key_mut(added) {
        key.leaf_decor_mut().set_prefix(format!("{}\n  ", after.trim_end()));
        key.leaf_decor_mut().set_suffix(" ");
    }
    if let Some(value) = inline.get_mut(added) {
        value.decor_mut().set_prefix(" ");
        value.decor_mut().set_suffix("");
    }
    inline.set_trailing("\n");
    inline.set_trailing_comma(true);
}

fn add_exemption(doc: &mut DocumentMut, e: &Exempt, reason: &str) -> Result<()> {
    let fields = [("rule", e.rule.as_str()), ("path", e.path.as_str()), ("reason", reason)];
    let item = doc
        .entry("exemptions")
        .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
    if let Some(tables) = item.as_array_of_tables_mut() {
        let mut table = Table::new();
        for (k, v) in fields {
            table.insert(k, toml_edit::value(v));
        }
        tables.push(table);
    } else if let Some(array) = item.as_array_mut() {
        let mut entry = toml_edit::Value::from(InlineTable::from_iter(fields));
        let after = array.trailing().as_str().unwrap_or_default().to_string();
        if after.contains('\n') {
            // One entry per line: a comment behind the last one stays there.
            entry.decor_mut().set_prefix(format!("{}\n  ", after.trim_end()));
            array.set_trailing("\n");
            array.set_trailing_comma(true);
            array.push_formatted(entry);
        } else {
            array.push(entry);
        }
    } else {
        bail!("`exemptions` in tangle.toml is not a list");
    }
    Ok(())
}

fn value(v: &Value) -> Result<toml_edit::Value> {
    Ok(match v {
        Value::Null => bail!("TOML has no null"),
        Value::Bool(b) => (*b).into(),
        Value::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(i), _) => i.into(),
            (None, Some(f)) => f.into(),
            _ => bail!("{n} is not a TOML number"),
        },
        Value::String(s) => s.as_str().into(),
        Value::Array(items) => items.iter().map(value).collect::<Result<Array>>()?.into(),
        Value::Object(map) => map
            .iter()
            .map(|(k, v)| Ok((k.as_str(), value(v)?)))
            .collect::<Result<InlineTable>>()?
            .into(),
    })
}
