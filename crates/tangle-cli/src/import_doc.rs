//! Writes an import into `tangle.toml`, keeping its comments, order and values.

use anyhow::{Context, Result, bail};
use serde_json::Value;
use tangle_external::import::{Exempt, Fact, Plan};
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, TableLike};

/// `text` with everything `plan` writes added, each exemption for `reason`.
pub fn edited(text: &str, plan: &Plan, reason: Option<&str>) -> Result<String> {
    let mut doc: DocumentMut = text.parse().context("invalid tangle.toml")?;
    for fact in &plan.facts {
        add_fact(&mut doc, fact)?;
    }
    if let Some(reason) = reason {
        for e in &plan.exemptions {
            add_exemption(&mut doc, e, reason)?;
        }
    }
    Ok(doc.to_string())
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
    // An inline table (`format = { … }`) holds no comments, so its spacing can be redone.
    let parent = keys.iter().try_fold(doc.as_item_mut(), |item, k| item.get_mut(k));
    if let Some(inline) = parent.and_then(Item::as_inline_table_mut) {
        inline.fmt();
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
        array.push(InlineTable::from_iter(fields));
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
