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

/// The table at `keys`, made where there is none: inside an inline table an inline one, else one
/// whose header is written only if it gets keys of its own.
fn table_at<'a>(item: &'a mut Item, keys: &[&str]) -> Result<&'a mut dyn TableLike> {
    let inline = item.is_inline_table();
    let Some(table) = item.as_table_like_mut() else {
        bail!("tangle.toml has a value where a table belongs");
    };
    let Some((key, rest)) = keys.split_first() else {
        return Ok(table);
    };
    let next = table.entry(key).or_insert_with(|| {
        if inline {
            return toml_edit::value(InlineTable::new());
        }
        let mut table = Table::new();
        table.set_implicit(true);
        Item::Table(table)
    });
    table_at(next, rest).with_context(|| format!("`{key}`"))
}

fn add_fact(doc: &mut DocumentMut, fact: &Fact) -> Result<()> {
    let keys = fact.at.iter().map(String::as_str);
    let path: Vec<&str> = ["external", fact.tool].into_iter().chain(keys).collect();
    let Some((name, above)) = path.split_last() else {
        bail!("a fact names no key");
    };
    // The first key on the way that is not there yet.
    let mut item = doc.as_item();
    let mut there = 0;
    while let Some(next) = path.get(there).and_then(|k| item.get(k)) {
        item = next;
        there += 1;
    }
    table_at(doc.as_item_mut(), above)?.insert(name, Item::Value(value(&fact.value)?));
    if let Some(added) = path.get(there) {
        crate::import_inline::place(doc.as_item_mut(), &path[..there], added);
    }
    Ok(())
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
