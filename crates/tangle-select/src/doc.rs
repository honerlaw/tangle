//! Structured documents (YAML, JSON, TOML) parsed once into one tree shape with a line on every
//! node, so a query's results can be reported where they are.

use anyhow::{Context, Result, anyhow};
use saphyr::{LoadableYamlNode, MarkedYamlOwned, ScalarOwned, YamlDataOwned};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// One node of a document. `line` is 1-based.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub value: Value,
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    /// Every scalar as text: strings as written, numbers and booleans in their usual form.
    Scalar(String),
    Seq(Vec<Node>),
    /// Entries in document order; each key is a node, so a key has a line too.
    Map(Vec<(Node, Node)>),
}

impl Node {
    fn new(value: Value, line: u32) -> Self {
        Node { value, line }
    }

    /// The scalar text, or `None` for a sequence, mapping or null.
    pub fn text(&self) -> Option<&str> {
        match &self.value {
            Value::Scalar(s) => Some(s),
            _ => None,
        }
    }

    /// The node as one string: a scalar's text, `null`, or a sequence or mapping in flow
    /// form (`[a, b]`, `{k: v}`) with entries in document order, so a whole subtree can be
    /// compared with a pinned value.
    pub fn canonical(&self) -> String {
        match &self.value {
            Value::Null => "null".into(),
            Value::Scalar(s) => s.clone(),
            Value::Seq(items) => format!("[{}]", items.iter().map(Node::canonical).collect::<Vec<_>>().join(", ")),
            Value::Map(entries) => format!(
                "{{{}}}",
                entries
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k.canonical(), v.canonical()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }

    /// The value under `key` in a mapping.
    pub fn get(&self, key: &str) -> Option<&Node> {
        match &self.value {
            Value::Map(entries) => entries.iter().find(|(k, _)| k.text() == Some(key)).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Children in order: a sequence's elements or a mapping's values.
    pub fn children(&self) -> Vec<&Node> {
        match &self.value {
            Value::Seq(items) => items.iter().collect(),
            Value::Map(entries) => entries.iter().map(|(_, v)| v).collect(),
            _ => Vec::new(),
        }
    }
}

/// How a file is parsed, from its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Yaml,
    Json,
    Toml,
}

impl Format {
    pub fn for_path(path: &Path) -> Option<Format> {
        match path.extension()?.to_str()? {
            "yaml" | "yml" => Some(Format::Yaml),
            "json" => Some(Format::Json),
            "toml" => Some(Format::Toml),
            _ => None,
        }
    }
}

/// Parse `text` into its documents: a YAML stream may hold several, JSON and TOML hold one.
pub fn parse(text: &str, format: Format) -> Result<Vec<Node>> {
    match format {
        // JSON is read as YAML 1.2, of which it is a subset, so every node keeps its line.
        Format::Yaml | Format::Json => {
            let docs = MarkedYamlOwned::load_from_str(text).map_err(|e| anyhow!("{e}"))?;
            Ok(docs.iter().map(|d| from_yaml(d, text)).collect())
        }
        Format::Toml => {
            let doc = toml_edit::Document::parse(text).map_err(|e| anyhow!("{e}"))?;
            let lines = LineIndex::new(text);
            Ok(vec![from_toml_table(doc.as_table(), &lines, 1)])
        }
    }
}

fn from_yaml(y: &MarkedYamlOwned, source: &str) -> Node {
    let mut line = y.span.start.line() as u32;
    let value = match &y.data {
        YamlDataOwned::Value(s) => {
            // A block scalar (`|` or `>`) starts on the indicator's line; its text starts on
            // the next, which is where a regex over it counts lines from.
            if matches!(s, ScalarOwned::String(t) if t.contains('\n'))
                && matches!(source.chars().nth(y.span.start.index()), Some('|' | '>'))
            {
                line += 1;
            }
            scalar(s)
        }
        YamlDataOwned::Representation(s, _, _) => Value::Scalar(s.clone()),
        YamlDataOwned::Sequence(items) => Value::Seq(items.iter().map(|i| from_yaml(i, source)).collect()),
        YamlDataOwned::Mapping(m) => Value::Map(
            m.iter()
                .map(|(k, v)| (from_yaml(k, source), from_yaml(v, source)))
                .collect(),
        ),
        YamlDataOwned::Tagged(_, inner) => return from_yaml(inner, source),
        // An alias is not expanded: a query does not see through anchors.
        YamlDataOwned::Alias(_) | YamlDataOwned::BadValue => Value::Null,
    };
    Node::new(value, line.max(1))
}

fn scalar(s: &ScalarOwned) -> Value {
    match s {
        ScalarOwned::Null => Value::Null,
        ScalarOwned::Boolean(b) => Value::Scalar(b.to_string()),
        ScalarOwned::Integer(i) => Value::Scalar(i.to_string()),
        ScalarOwned::FloatingPoint(f) => Value::Scalar(f.to_string()),
        ScalarOwned::String(s) => Value::Scalar(s.clone()),
    }
}

/// Byte offset to 1-based line.
struct LineIndex(Vec<usize>);

impl LineIndex {
    fn new(text: &str) -> Self {
        LineIndex(
            std::iter::once(0)
                .chain(text.match_indices('\n').map(|(i, _)| i + 1))
                .collect(),
        )
    }

    fn line(&self, offset: usize) -> u32 {
        (self.0.partition_point(|&start| start <= offset)) as u32
    }
}

fn line_of(span: Option<std::ops::Range<usize>>, lines: &LineIndex, fallback: u32) -> u32 {
    span.map(|s| lines.line(s.start)).unwrap_or(fallback)
}

fn from_toml_table(t: &toml_edit::Table, lines: &LineIndex, line: u32) -> Node {
    let line = line_of(t.span(), lines, line);
    let entries = t
        .iter()
        .map(|(k, item)| {
            let key_line = t
                .key(k)
                .and_then(|key| key.span())
                .map(|s| lines.line(s.start))
                .unwrap_or(line);
            (
                Node::new(Value::Scalar(k.to_string()), key_line),
                from_toml_item(item, lines, key_line),
            )
        })
        .collect();
    Node::new(Value::Map(entries), line)
}

fn from_toml_item(item: &toml_edit::Item, lines: &LineIndex, line: u32) -> Node {
    match item {
        toml_edit::Item::None => Node::new(Value::Null, line),
        toml_edit::Item::Value(v) => from_toml_value(v, lines, line),
        toml_edit::Item::Table(t) => from_toml_table(t, lines, line),
        toml_edit::Item::ArrayOfTables(a) => {
            let line = line_of(a.span(), lines, line);
            Node::new(
                Value::Seq(a.iter().map(|t| from_toml_table(t, lines, line)).collect()),
                line,
            )
        }
    }
}

fn from_toml_value(v: &toml_edit::Value, lines: &LineIndex, line: u32) -> Node {
    use toml_edit::Value as V;
    let line = line_of(v.span(), lines, line);
    let value = match v {
        V::String(s) => Value::Scalar(s.value().clone()),
        V::Integer(i) => Value::Scalar(i.value().to_string()),
        V::Float(f) => Value::Scalar(f.value().to_string()),
        V::Boolean(b) => Value::Scalar(b.value().to_string()),
        V::Datetime(d) => Value::Scalar(d.value().to_string()),
        V::Array(a) => Value::Seq(a.iter().map(|x| from_toml_value(x, lines, line)).collect()),
        V::InlineTable(t) => Value::Map(
            t.iter()
                .map(|(k, x)| {
                    let key_line = t
                        .key(k)
                        .and_then(|key| key.span())
                        .map(|s| lines.line(s.start))
                        .unwrap_or(line);
                    (
                        Node::new(Value::Scalar(k.to_string()), key_line),
                        from_toml_value(x, lines, key_line),
                    )
                })
                .collect(),
        ),
    };
    Node::new(value, line)
}

/// Documents parsed on first use and shared by every selector of a run.
pub struct Documents {
    root: PathBuf,
    cache: Mutex<HashMap<PathBuf, Arc<Vec<Node>>>>,
}

impl Documents {
    pub fn new(root: &Path) -> Self {
        Documents {
            root: root.to_path_buf(),
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// The documents in `rel`, parsed by its extension (or `format` when given).
    pub fn load(&self, rel: &Path, format: Option<Format>) -> Result<Arc<Vec<Node>>> {
        if let Some(docs) = self.cache.lock().expect("documents lock").get(rel) {
            return Ok(docs.clone());
        }
        let format = format
            .or_else(|| Format::for_path(rel))
            .ok_or_else(|| anyhow!("{} is not YAML, JSON or TOML", rel.display()))?;
        let text =
            std::fs::read_to_string(self.root.join(rel)).with_context(|| format!("cannot read {}", rel.display()))?;
        let docs = Arc::new(parse(&text, format).with_context(|| format!("cannot parse {}", rel.display()))?);
        self.cache
            .lock()
            .expect("documents lock")
            .insert(rel.to_path_buf(), docs.clone());
        Ok(docs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaml_streams_keep_lines() {
        let docs = parse(
            "kind: A\nspec:\n  items: [1, two]\n---\nkind: B\nport: 8080\n",
            Format::Yaml,
        )
        .unwrap();
        assert_eq!(docs.len(), 2);
        assert_eq!(docs[0].get("kind").unwrap().text(), Some("A"));
        let items = docs[0].get("spec").unwrap().get("items").unwrap();
        assert_eq!(items.line, 3);
        assert_eq!(items.children()[1].text(), Some("two"));
        let port = docs[1].get("port").unwrap();
        assert_eq!((port.text(), port.line), (Some("8080"), 6));
    }

    #[test]
    fn json_and_toml_parse_to_the_same_shape() {
        let json = parse("{\n  \"a\": {\"b\": [true, 2]}\n}\n", Format::Json).unwrap();
        let toml = parse("[a]\nb = [true, 2]\n", Format::Toml).unwrap();
        for (doc, line) in [(&json[0], 2), (&toml[0], 2)] {
            let b = doc.get("a").unwrap().get("b").unwrap();
            assert_eq!(b.line, line);
            let texts: Vec<_> = b.children().iter().map(|n| n.text().unwrap().to_string()).collect();
            assert_eq!(texts, ["true", "2"]);
        }
        let tables = parse("[[x]]\nn = 1\n\n[[x]]\nn = 2\n", Format::Toml).unwrap();
        let x = tables[0].get("x").unwrap().children();
        assert_eq!(x[1].get("n").unwrap().line, 5);
    }
}
