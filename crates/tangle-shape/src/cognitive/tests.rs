//! Each increment, counted and not counted, in each language. TypeScript's numbers are what
//! eslint-plugin-sonarjs 4.2.2 reports (checked by the parity run recorded in the work unit);
//! Python and Rust follow the same model and have no outside oracle.

use super::score;
use crate::lang::Lang;

fn scores(lang: Lang, src: &str) -> Vec<(String, u32)> {
    score(lang, src)
        .expect("parses")
        .into_iter()
        .map(|u| (u.name, u.score))
        .collect()
}

fn one(lang: Lang, src: &str) -> u32 {
    let all = scores(lang, src);
    assert_eq!(all.len(), 1, "{all:?}");
    all[0].1
}

#[test]
fn the_whitepaper_examples_in_every_language() {
    let ts = "function sumOfPrimes(max: number) {\n  let total = 0;\n  OUT: for (let i = 1; i <= max; ++i) {\n    for (let j = 2; j < i; ++j) {\n      if (i % j === 0) {\n        continue OUT;\n      }\n    }\n    total += i;\n  }\n  return total;\n}\n";
    assert_eq!(one(Lang::TypeScript, ts), 7);
    // Python has no labels; the idiomatic for-else carries the same structure and scores 7.
    let py = "def sum_of_primes(max):\n    total = 0\n    for i in range(1, max + 1):\n        for j in range(2, i):\n            if i % j == 0:\n                break\n        else:\n            total += i\n    return total\n";
    assert_eq!(one(Lang::Python, py), 7);
    let rs = "fn sum_of_primes(max: u32) -> u32 {\n    let mut total = 0;\n    'outer: for i in 1..=max {\n        for j in 2..i {\n            if i % j == 0 {\n                continue 'outer;\n            }\n        }\n        total += i;\n    }\n    total\n}\n";
    assert_eq!(one(Lang::Rust, rs), 7);

    let ts = "function getWords(n: number) {\n  switch (n) {\n    case 1: return 'one';\n    case 2: return 'a couple';\n    default: return 'lots';\n  }\n}\n";
    assert_eq!(one(Lang::TypeScript, ts), 1);
    let py = "def get_words(n):\n    match n:\n        case 1:\n            return 'one'\n        case 2:\n            return 'a couple'\n        case _:\n            return 'lots'\n";
    assert_eq!(one(Lang::Python, py), 1);
    let rs = "fn get_words(n: u32) -> &'static str {\n    match n {\n        1 => \"one\",\n        2 => \"a couple\",\n        _ => \"lots\",\n    }\n}\n";
    assert_eq!(one(Lang::Rust, rs), 1);
}

#[test]
fn if_else_if_and_else() {
    // if +1, else if +1, else +1; a nested if +2.
    let ts = "function f(a: number) {\n  if (a > 1) { return 1; } else if (a > 0) { if (a === 1) { return 2; } } else { return 3; }\n  return 0;\n}\n";
    assert_eq!(one(Lang::TypeScript, ts), 5);
    let py = "def f(a):\n    if a > 1:\n        return 1\n    elif a > 0:\n        if a == 1:\n            return 2\n    else:\n        return 3\n    return 0\n";
    assert_eq!(one(Lang::Python, py), 5);
    let rs = "fn f(a: i32) -> i32 {\n    if a > 1 { 1 } else if a > 0 { if a == 1 { 2 } else { 4 } } else { 3 }\n}\n";
    // if 1, else if 1, nested if 2, its else 1, outer else 1.
    assert_eq!(one(Lang::Rust, rs), 6);
    // Not counted: a function with no branches.
    assert_eq!(one(Lang::TypeScript, "function g(a: number) { return a + 1; }\n"), 0);
    assert_eq!(one(Lang::Python, "def g(a):\n    return a + 1\n"), 0);
    assert_eq!(one(Lang::Rust, "fn g(a: i32) -> i32 { a + 1 }\n"), 0);
}

#[test]
fn only_and_runs_count() {
    // `a && b && c` one run: +1. `||` and `??` never count. `a && b || c && d`: +2.
    for (src, want) in [
        ("function f(a, b, c) { return a && b && c; }\n", 1),
        ("function f(a, b, c) { return a || b || c; }\n", 0),
        ("function f(a, b) { return a ?? b; }\n", 0),
        ("function f(a, b, c, d) { return a && b || c && d; }\n", 2),
        ("function f(a, b, c, d) { return (a && (b || c)) && d; }\n", 2),
        ("function f(a, b) { let t = a; t &&= b; t ||= a; return t; }\n", 0),
    ] {
        assert_eq!(one(Lang::TypeScript, src), want, "{src}");
    }
    assert_eq!(one(Lang::Python, "def f(a, b, c):\n    return a and b and c\n"), 1);
    assert_eq!(one(Lang::Python, "def f(a, b, c):\n    return a or b or c\n"), 0);
    assert_eq!(
        one(Lang::Python, "def f(a, b, c, d):\n    return a and b or c and d\n"),
        2
    );
    assert_eq!(
        one(Lang::Rust, "fn f(a: bool, b: bool, c: bool) -> bool { a && b && c }\n"),
        1
    );
    assert_eq!(
        one(Lang::Rust, "fn f(a: bool, b: bool, c: bool) -> bool { a || b || c }\n"),
        0
    );
    assert_eq!(
        one(
            Lang::Rust,
            "fn f(a: bool, b: bool, c: bool, d: bool) -> bool { (a && b) || (c && d) }\n"
        ),
        2
    );
}

#[test]
fn loops_catch_and_conditionals_nest() {
    // for +1, while +2, ternary in the while +3.
    let ts = "function f(xs: number[]) {\n  for (const x of xs) {\n    while (x > 0) {\n      const y = x > 1 ? 1 : 0;\n    }\n  }\n}\n";
    assert_eq!(one(Lang::TypeScript, ts), 6);
    let py = "def f(xs):\n    for x in xs:\n        while x > 0:\n            y = 1 if x > 1 else 0\n";
    assert_eq!(one(Lang::Python, py), 6);
    let rs = "fn f(xs: &[i32]) {\n    for x in xs {\n        while *x > 0 {\n            loop { break; }\n        }\n    }\n}\n";
    assert_eq!(one(Lang::Rust, rs), 6);
    // try +0, catch +1 (+ nesting), finally +0.
    let ts = "function f() { try { g(); } catch (e) { if (e) { h(); } } finally { k(); } }\n";
    assert_eq!(one(Lang::TypeScript, ts), 3);
    let py = "def f():\n    try:\n        g()\n    except ValueError:\n        if x:\n            h()\n    else:\n        k()\n    finally:\n        m()\n";
    // except +1, its if +2, try-else +1.
    assert_eq!(one(Lang::Python, py), 4);
    // A loop's header is not nested: the ternary in the condition is at the loop's level.
    let ts = "function f(a: number) { while (a > 0 ? true : false) { a--; } }\n";
    assert_eq!(one(Lang::TypeScript, ts), 2);
}

#[test]
fn labelled_jumps_count_and_plain_ones_do_not() {
    let ts = "function f(g: number[][]) {\n  outer: for (const r of g) {\n    for (const c of r) {\n      if (c) { break outer; }\n      if (!c) { continue; }\n    }\n  }\n}\n";
    // for 1, for 2, if 3 + break outer 1, if 3.
    assert_eq!(one(Lang::TypeScript, ts), 10);
    let rs = "fn f(g: &[Vec<i32>]) {\n    'outer: for r in g {\n        for c in r {\n            if *c > 0 { break 'outer; }\n            if *c < 0 { continue; }\n        }\n    }\n}\n";
    assert_eq!(one(Lang::Rust, rs), 10);
}

#[test]
fn nested_functions_are_their_own_units_and_reset_nesting() {
    let ts = "function outer(rows: number[][]) {\n  rows.forEach((row) => {\n    if (row.length) { g(); }\n  });\n  if (rows.length) { h(); }\n}\n";
    assert_eq!(
        scores(Lang::TypeScript, ts),
        [("outer".to_string(), 1), ("outer/<anonymous #1>".to_string(), 1)]
    );
    let py = "def outer(rows):\n    def inner(row):\n        if row:\n            return 1\n    f = lambda r: 1 if r else 0\n    if rows:\n        return 2\n";
    assert_eq!(
        scores(Lang::Python, py),
        [
            ("outer".to_string(), 1),
            ("outer/inner".to_string(), 1),
            ("outer/f".to_string(), 1)
        ]
    );
    let rs = "fn outer(v: &[i32]) -> usize {\n    let keep = |x: &i32| if *x > 0 { true } else { false };\n    if v.is_empty() { 0 } else { v.iter().filter(|x| keep(x)).count() }\n}\n";
    assert_eq!(
        scores(Lang::Rust, rs),
        [
            ("outer".to_string(), 2),
            ("outer/keep".to_string(), 2),
            ("outer/<anonymous #1>".to_string(), 0)
        ]
    );
}

#[test]
fn recursion_adds_nothing() {
    assert_eq!(
        one(
            Lang::TypeScript,
            "function f(n: number): number { return n <= 1 ? 1 : n * f(n - 1); }\n"
        ),
        1
    );
    assert_eq!(
        one(Lang::Python, "def f(n):\n    return 1 if n <= 1 else n * f(n - 1)\n"),
        1
    );
}

#[test]
fn jsx_short_circuits_are_free_unless_mixed() {
    let tsx = "function L({ a, b }) {\n  return (\n    <ul>\n      {a && <li />}\n      {a && b && <li />}\n      {(a || b) && <li />}\n      {a && (b ? <li /> : null)}\n    </ul>\n  );\n}\n";
    // Free, free, mixed (&& after ||: +1), conditional in the chain (&& +1, ternary +1).
    assert_eq!(one(Lang::Tsx, tsx), 3);
}

#[test]
fn rust_let_else_and_match_and_question_mark() {
    let rs = "fn f(v: Option<i32>) -> Result<i32, ()> {\n    let Some(x) = v else { return Err(()); };\n    let y = g()?;\n    Ok(match x { 0 => y, _ => x })\n}\n";
    // let-else +1, `?` 0, match +1.
    assert_eq!(one(Lang::Rust, rs), 2);
}

#[test]
fn names_qualify_methods_and_number_anonymous_functions() {
    let ts = "class A { m() { if (x) {} } static s = () => 1; }\nconst o = { k() {}, v: function () {} };\nexport default function () {}\n[1].map((n) => n);\n";
    let names: Vec<String> = scores(Lang::TypeScript, ts).into_iter().map(|(n, _)| n).collect();
    assert_eq!(
        names,
        [
            "A.m",
            "A.s",
            "o.k",
            "o.v",
            "<module>/<anonymous #1>",
            "<module>/<anonymous #2>"
        ]
    );
    let py = "class A:\n    def m(self):\n        pass\n\n    @staticmethod\n    def s():\n        pass\n\n    class Meta:\n        def get(self):\n            pass\n";
    let names: Vec<String> = scores(Lang::Python, py).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["A.m", "A.s", "A.Meta.get"]);
    let rs = "struct S;\nimpl S { fn new() -> S { S } }\ntrait T { fn t(&self) {} fn sig(&self); }\nfn free() {}\nimpl<'a> m::W<'a> { fn w(&self) {} }\nimpl fmt::Display for S { fn fmt(&self) {} }\nimpl fmt::Debug for S { fn fmt(&self) {} }\nfn g() { let (a, b) = (|| 1, || 2); }\n";
    let names: Vec<String> = scores(Lang::Rust, rs).into_iter().map(|(n, _)| n).collect();
    assert_eq!(
        names,
        [
            "S::new",
            "T::t",
            "free",
            "W::w",
            "<S as Display>::fmt",
            "<S as Debug>::fmt",
            "g",
            "g/<anonymous #1>",
            "g/<anonymous #2>"
        ]
    );
}

#[test]
fn accessors_class_expressions_and_patterns_name_as_written() {
    let ts = "class A { get x() { return 1; } set x(v) {} }\nconst K = class { m() {} };\nconst { a, b } = () => 1;\n";
    let names: Vec<String> = scores(Lang::TypeScript, ts).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["A.get x", "A.set x", "K.m", "<module>/<anonymous #1>"]);
}

#[test]
fn a_deep_else_if_chain_is_flat_and_fast() {
    // 5,000 `else if`s: each +1, found without walking up the tree from every `if`.
    let mut src = String::from("function f(a: number) {\n  if (a === 0) {}\n");
    for i in 1..=5_000 {
        src.push_str(&format!("  else if (a === {i}) {{}}\n"));
    }
    src.push_str("}\n");
    let started = std::time::Instant::now();
    assert_eq!(one(Lang::TypeScript, &src), 5_001);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn code_outside_every_function_belongs_to_no_unit() {
    assert!(scores(Lang::TypeScript, "if (a) { b(); }\nconst c = d ? 1 : 2;\n").is_empty());
    assert!(scores(Lang::Python, "if a:\n    b()\n").is_empty());
}

#[test]
fn a_minified_chain_does_not_overflow_the_stack() {
    // 20,000 operators, scored on a thread with rayon's default 2 MiB stack.
    let chain = (0..20_000).map(|i| format!("a{i}")).collect::<Vec<_>>().join(" && ");
    let src = format!("function f() {{ return {chain} || b; }}\n");
    let got = std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || one(Lang::TypeScript, &src))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(got, 1);
}
