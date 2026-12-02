//! A small JSONPath-like query over [`Node`] trees. It only selects; it never computes.
//!
//! ```text
//! $                     the document (each document of a YAML stream in turn)
//! .name  ['a.b/c']      a mapping key (brackets for keys with dots, slashes or spaces)
//! .*  [*]               every child: a sequence's elements or a mapping's values
//! [0]  [-1]             a sequence element
//! ..name  ..*           the key (or every child) at any depth below
//! [?path == 'v']        children whose relative `path` equals `v`; also `!=` (a missing key is
//!                       unequal), `=~ 'regex'`, `[?path]` (has it), `[?!path]` (lacks it),
//!                       and `&&` / `||`. A path may reach through arrays (`to[*].port`): it
//!                       holds when any node it reaches does. Directly after `$` it filters
//!                       documents.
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

/// `a && b || c`: alternatives of conjunctions.
#[derive(Debug, Clone)]
struct Filter {
    any_of: Vec<Vec<Atom>>,
}

/// One test of a relative path. The path is a query from the tested node (`@`), so it can
/// reach through arrays: `to[*].podSelector.matchLabels.app` holds when any element does.
#[derive(Debug, Clone)]
struct Atom {
    path: Box<Query>,
    test: Test,
}

#[derive(Debug, Clone)]
enum Test {
    Exists,
    Missing,
    Eq(String),
    /// No selected node equals the value; a missing key is unequal.
    Ne(String),
    Matches(Regex),
}

impl Filter {
    fn holds(&self, node: &Node) -> bool {
        self.any_of.iter().any(|all| all.iter().all(|a| a.holds(node)))
    }
}

impl Atom {
    fn holds(&self, node: &Node) -> bool {
        let found = self.path.select(node);
        let present = || found.iter().any(|n| n.value != Value::Null);
        match &self.test {
            Test::Exists => present(),
            Test::Missing => !present(),
            Test::Eq(v) => found.iter().any(|n| &n.canonical() == v),
            Test::Ne(v) => !found.iter().any(|n| &n.canonical() == v),
            Test::Matches(re) => found.iter().any(|n| re.is_match(&n.canonical())),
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
    let (mut quote, mut depth) = (None, 0);
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(c),
            (None, '[') => depth += 1,
            (None, ']') if depth == 0 => return Some(i),
            (None, ']') => depth -= 1,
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
    let f = f.trim();
    let f = if f.starts_with('(') && f.ends_with(')') {
        &f[1..f.len() - 1]
    } else {
        f
    };
    let any_of = split_outside_quotes(f, "||")
        .into_iter()
        .map(|alt| split_outside_quotes(alt, "&&").into_iter().map(atom).collect())
        .collect::<std::result::Result<_, _>>()?;
    Ok(Filter { any_of })
}

fn atom(a: &str) -> std::result::Result<Atom, String> {
    let a = a.trim();
    let (path, test) = if let Some(rest) = a.strip_prefix('!').filter(|r| !r.starts_with('=')) {
        (rest, Test::Missing)
    } else if let Some((p, v)) = split_op(a, "==") {
        (p, Test::Eq(literal(v)?))
    } else if let Some((p, v)) = split_op(a, "!=") {
        (p, Test::Ne(literal(v)?))
    } else if let Some((p, v)) = split_op(a, "=~") {
        let re = literal(v)?;
        (p, Test::Matches(Regex::new(&re).map_err(|e| e.to_string())?))
    } else {
        (a, Test::Exists)
    };
    let path = path.trim();
    let rel = path.strip_prefix('@').unwrap_or(path);
    if rel.is_empty() {
        return Err("a filter needs a key to test".into());
    }
    let rel = if rel.starts_with(['.', '[']) {
        rel.to_string()
    } else {
        format!(".{rel}")
    };
    let path = Query::parse(&format!("${rel}")).map_err(|e| e.to_string())?;
    Ok(Atom {
        path: Box::new(path),
        test,
    })
}

/// `s` split at `op` where it is outside quotes and brackets.
fn split_outside_quotes<'s>(s: &'s str, op: &str) -> Vec<&'s str> {
    let mut parts = Vec::new();
    let (mut quote, mut depth, mut start) = (None, 0i32, 0);
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i] as char;
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(c),
            (None, '[' | '(') => depth += 1,
            (None, ']' | ')') => depth -= 1,
            (None, _) if depth == 0 && s[i..].starts_with(op) => {
                parts.push(&s[start..i]);
                i += op.len();
                start = i;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    parts.push(&s[start..]);
    parts
}

/// `path <op> value`, with `op` outside quotes and brackets.
fn split_op<'s>(s: &'s str, op: &str) -> Option<(&'s str, &'s str)> {
    let parts = split_outside_quotes(s, op);
    (parts.len() == 2).then(|| (parts[0], parts[1]))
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
        docs.iter().flat_map(|d| q.select(d)).map(|n| n.canonical()).collect()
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
        // Compound, negated and nested filters.
        assert_eq!(
            texts("$[?kind=='Deployment' && metadata.name=='api']..image", K8S),
            ["x:1", "y:2"]
        );
        assert_eq!(
            texts("$[?kind=='Job' || metadata.name=='reader'].kind", K8S),
            ["ScaledJob"]
        );
        assert_eq!(texts("$[?!spec.template].kind", K8S), ["ScaledJob"]);
        assert_eq!(
            texts("$[?spec.template.spec.containers[*].name == 'b'].kind", K8S),
            ["Deployment"]
        );
        assert_eq!(
            texts("$[?metadata.labels['app.kubernetes.io/name'] != 'x'].kind", K8S),
            ["Deployment", "ScaledJob"]
        );
        // A subtree's value is its canonical flow form.
        assert_eq!(texts("$[?kind=='Deployment'].metadata", K8S), ["{name: api}"]);
        assert_eq!(texts("$[?metadata == '{name: api}'].kind", K8S), ["Deployment"]);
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
