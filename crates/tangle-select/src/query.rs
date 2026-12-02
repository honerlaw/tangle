//! A small JSONPath-like query over [`Node`] trees. It only selects; it never computes.
//!
//! ```text
//! $                     the document (each document of a YAML stream in turn)
//! .name  ['a.b/c']      a mapping key (brackets for keys with dots, slashes or spaces)
//! .*  [*]               every child: a sequence's elements or a mapping's values
//! [0]  [-1]             a sequence element
//! ..name  ..*           the key (or every child) at any depth below
//! [?path == 'v']        children whose relative `path` equals `v` (also `!=`, `=~ 'regex'`,
//!                       or `[?path]` for "has it"); directly after `$` it filters documents
//! ~                     the keys of a mapping instead of its values (last segment only)
//! ```

use crate::doc::{Node, Value};
use anyhow::{Result, anyhow};
use regex::Regex;

#[derive(Debug, Clone)]
pub struct Query {
    segments: Vec<Segment>,
    keys: bool,
    source: String,
}

#[derive(Debug, Clone)]
enum Segment {
    Child(String),
    Wildcard,
    Index(i64),
    Descend(Box<Segment>),
    Filter(Filter),
}

#[derive(Debug, Clone)]
struct Filter {
    path: Vec<String>,
    test: Test,
}

#[derive(Debug, Clone)]
enum Test {
    Exists,
    Eq(String),
    Ne(String),
    Matches(Regex),
}

impl Filter {
    fn holds(&self, node: &Node) -> bool {
        let mut at = Some(node);
        for key in &self.path {
            at = at.and_then(|n| n.get(key));
        }
        match (&self.test, at) {
            (Test::Exists, found) => found.is_some_and(|n| n.value != Value::Null),
            (Test::Eq(v), Some(n)) => n.text() == Some(v),
            (Test::Ne(v), found) => found.and_then(Node::text) != Some(v),
            (Test::Matches(re), Some(n)) => n.text().is_some_and(|t| re.is_match(t)),
            (_, None) => false,
        }
    }
}

impl Query {
    pub fn parse(source: &str) -> Result<Query> {
        let fail = |why: &str| anyhow!("query `{source}`: {why}");
        let s = source.trim();
        let mut rest = s.strip_prefix('$').ok_or_else(|| fail("must start with `$`"))?;
        let mut segments = Vec::new();
        let mut keys = false;
        while !rest.is_empty() {
            if keys {
                return Err(fail("`~` must be the last segment"));
            }
            if let Some(r) = rest.strip_prefix('~') {
                keys = true;
                rest = r;
            } else if let Some(r) = rest.strip_prefix("..") {
                let (seg, r) = if let Some(r) = r.strip_prefix('*') {
                    (Segment::Wildcard, r)
                } else if r.starts_with('[') {
                    let (seg, r) = bracket(r).map_err(|e| fail(&e))?;
                    (seg, r)
                } else {
                    let (name, r) = name(r);
                    if name.is_empty() {
                        return Err(fail("`..` needs a key or `*`"));
                    }
                    (Segment::Child(name.to_string()), r)
                };
                segments.push(Segment::Descend(Box::new(seg)));
                rest = r;
            } else if let Some(r) = rest.strip_prefix('.') {
                if let Some(r) = r.strip_prefix('*') {
                    segments.push(Segment::Wildcard);
                    rest = r;
                } else {
                    let (name, r) = name(r);
                    if name.is_empty() {
                        return Err(fail("`.` needs a key or `*`"));
                    }
                    segments.push(Segment::Child(name.to_string()));
                    rest = r;
                }
            } else if rest.starts_with('[') {
                let (seg, r) = bracket(rest).map_err(|e| fail(&e))?;
                segments.push(seg);
                rest = r;
            } else {
                return Err(fail(&format!("unexpected `{rest}`")));
            }
        }
        Ok(Query {
            segments,
            keys,
            source: s.to_string(),
        })
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    /// The nodes the query selects in one document, in document order.
    pub fn select<'a>(&self, doc: &'a Node) -> Vec<&'a Node> {
        let mut current = vec![doc];
        for (i, seg) in self.segments.iter().enumerate() {
            // A filter right after `$` tests the document itself.
            if i == 0
                && let Segment::Filter(f) = seg
            {
                current.retain(|n| f.holds(n));
                continue;
            }
            current = current.into_iter().flat_map(|n| step(seg, n)).collect();
        }
        if self.keys {
            current
                .into_iter()
                .flat_map(|n| match &n.value {
                    Value::Map(entries) => entries.iter().map(|(k, _)| k).collect(),
                    _ => Vec::new(),
                })
                .collect()
        } else {
            current
        }
    }
}

fn step<'a>(seg: &Segment, node: &'a Node) -> Vec<&'a Node> {
    match seg {
        Segment::Child(key) => node.get(key).into_iter().collect(),
        Segment::Wildcard => node.children(),
        Segment::Index(i) => match &node.value {
            Value::Seq(items) => {
                let len = items.len() as i64;
                let at = if *i < 0 { len + i } else { *i };
                (0..len)
                    .contains(&at)
                    .then(|| &items[at as usize])
                    .into_iter()
                    .collect()
            }
            _ => Vec::new(),
        },
        Segment::Filter(f) => node.children().into_iter().filter(|n| f.holds(n)).collect(),
        Segment::Descend(inner) => {
            let mut out = Vec::new();
            descend(inner, node, &mut out);
            out
        }
    }
}

/// `inner` applied at `node` and every node below it, in document order.
fn descend<'a>(inner: &Segment, node: &'a Node, out: &mut Vec<&'a Node>) {
    out.extend(step(inner, node));
    for child in node.children() {
        descend(inner, child, out);
    }
}

/// A bare key: up to the next `.`, `[` or `~`.
fn name(s: &str) -> (&str, &str) {
    let end = s.find(['.', '[', '~']).unwrap_or(s.len());
    (&s[..end], &s[end..])
}

fn bracket(s: &str) -> std::result::Result<(Segment, &str), String> {
    let inner_start = &s[1..];
    // A quoted key may contain `]`, so find the closing bracket after the quote.
    let close = match inner_start.chars().next() {
        Some(q @ ('\'' | '"')) => {
            let end = inner_start[1..].find(q).ok_or("unterminated quoted key")? + 1;
            end + inner_start[end..].find(']').ok_or("missing `]`")?
        }
        _ => closing(inner_start).ok_or("missing `]`")?,
    };
    let body = inner_start[..close].trim();
    let rest = &inner_start[close + 1..];
    let seg = if body == "*" {
        Segment::Wildcard
    } else if let Some(f) = body.strip_prefix('?') {
        Segment::Filter(filter(f.trim())?)
    } else if let Some(key) = unquote(body) {
        Segment::Child(key)
    } else if let Ok(i) = body.parse::<i64>() {
        Segment::Index(i)
    } else {
        return Err(format!("cannot read `[{body}]`"));
    };
    Ok((seg, rest))
}

/// The index of the `]` that closes a bracket, skipping quoted text.
fn closing(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(c),
            (None, ']') => return Some(i),
            _ => {}
        }
    }
    None
}

fn unquote(s: &str) -> Option<String> {
    let q = s.chars().next()?;
    if (q == '\'' || q == '"') && s.len() >= 2 && s.ends_with(q) {
        Some(s[1..s.len() - 1].to_string())
    } else {
        None
    }
}

fn filter(f: &str) -> std::result::Result<Filter, String> {
    let f = f.trim_start_matches('(').trim_end_matches(')').trim();
    let (path, test) = if let Some((p, v)) = f.split_once("==") {
        (p, Test::Eq(literal(v)?))
    } else if let Some((p, v)) = f.split_once("!=") {
        (p, Test::Ne(literal(v)?))
    } else if let Some((p, v)) = f.split_once("=~") {
        let re = literal(v)?;
        (p, Test::Matches(Regex::new(&re).map_err(|e| e.to_string())?))
    } else {
        (f, Test::Exists)
    };
    let path = path.trim();
    let path = path
        .strip_prefix("@.")
        .or_else(|| path.strip_prefix('@'))
        .unwrap_or(path);
    if path.is_empty() {
        return Err("a filter needs a key to test".into());
    }
    Ok(Filter {
        path: path.split('.').map(|k| k.trim().to_string()).collect(),
        test,
    })
}

/// A filter's right-hand side: a quoted string, or a bare number/boolean/word.
fn literal(v: &str) -> std::result::Result<String, String> {
    let v = v.trim();
    if v.is_empty() {
        return Err("a comparison needs a value".into());
    }
    Ok(unquote(v).unwrap_or_else(|| v.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Format, parse};

    fn texts(q: &str, yaml: &str) -> Vec<String> {
        let docs = parse(yaml, Format::Yaml).unwrap();
        let q = Query::parse(q).unwrap();
        docs.iter()
            .flat_map(|d| q.select(d))
            .map(|n| n.text().unwrap_or("<node>").to_string())
            .collect()
    }

    const K8S: &str = "kind: Deployment\nmetadata: {name: api}\nspec:\n  template:\n    spec:\n      containers:\n        - name: a\n          image: x:1\n        - name: b\n          image: y:2\n---\nkind: ScaledJob\nmetadata:\n  name: reader\n  labels: {app.kubernetes.io/name: reader}\nspec:\n  jobTargetRef:\n    template:\n      spec:\n        containers:\n          - image: z:3\n";

    #[test]
    fn paths_wildcards_and_indexes() {
        assert_eq!(texts("$.metadata.name", K8S), ["api", "reader"]);
        assert_eq!(texts("$.spec.template.spec.containers[*].image", K8S), ["x:1", "y:2"]);
        assert_eq!(texts("$.spec.template.spec.containers[-1].name", K8S), ["b"]);
        assert_eq!(texts("$..image", K8S), ["x:1", "y:2", "z:3"]);
        assert_eq!(texts("$.metadata.labels['app.kubernetes.io/name']", K8S), ["reader"]);
        assert_eq!(texts("$.metadata~", K8S), ["name", "name", "labels"]);
    }

    #[test]
    fn filters_select_documents_and_children() {
        assert_eq!(texts("$[?kind=='ScaledJob']..image", K8S), ["z:3"]);
        assert_eq!(texts("$[?kind!='ScaledJob'].metadata.name", K8S), ["api"]);
        assert_eq!(texts("$..containers[?name=='b'].image", K8S), ["y:2"]);
        assert_eq!(texts("$..containers[?name].image", K8S), ["x:1", "y:2"]);
        assert_eq!(texts("$..containers[?image =~ '^[xz]'].image", K8S), ["x:1", "z:3"]);
        // A mapping's values are its children too: jobs filtered by a key.
        let wf = "jobs:\n  a: {runs-on: x}\n  b: {runs-on: y}\n";
        assert_eq!(texts("$.jobs[?@.runs-on == \"y\"]~", wf), ["runs-on"]);
        assert_eq!(texts("$.jobs[?runs-on==y].runs-on", wf), ["y"]);
    }

    #[test]
    fn bad_queries_say_why() {
        for (q, why) in [
            ("metadata", "must start with `$`"),
            ("$.a[", "missing `]`"),
            ("$.a~.b", "`~` must be the last segment"),
            ("$..", "needs a key"),
        ] {
            let err = Query::parse(q).unwrap_err().to_string();
            assert!(err.contains(why), "{q}: {err}");
        }
    }
}
