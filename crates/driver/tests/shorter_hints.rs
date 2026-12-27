//! Hints for code with a shorter form that means the same, and their fixes. Each test is one
//! program: where the hint is said, the near misses where it isn't, and what its fix writes.

use som_driver::{Options, Warning, analyze, program_root};

/// A program of `files`, the first `main.som`, in a folder of its own.
fn program(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, source) in files {
        std::fs::write(dir.path().join(name), source).unwrap();
    }
    dir
}

/// The text each hint of `kind` in `files` is about.
fn found(files: &[(&str, &str)], kind: &str) -> Vec<String> {
    let dir = program(files);
    let analysis = analyze(
        &program_root(&dir.path().join("main.som")),
        &Options::default(),
    );
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    (analysis.warnings.iter())
        .filter_map(|w| match w {
            Warning::Shorter(s) if format!("{:?}", s.kind) == kind => {
                Some(s.at.get_text().to_string())
            }
            _ => None,
        })
        .collect()
}

/// `files` with the fix of each hint of `kind` written, as `som check --fix` writes them: one
/// that overlaps a fix taken already is left out. What comes out has to check.
fn fixed(files: &[(&str, &str)], kind: &str) -> Vec<String> {
    let dir = program(files);
    let main = dir.path().join("main.som");
    let analysis = analyze(&program_root(&main), &Options::default());
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    let mut taken: Vec<(String, usize, usize, String)> = Vec::new();
    for w in &analysis.warnings {
        let Warning::Shorter(s) = w else { continue };
        if format!("{:?}", s.kind) != kind {
            continue;
        }
        let Some(fix) = w.to_diagnostic().fixes.into_iter().next() else {
            continue;
        };
        let edits: Vec<(String, usize, usize, String)> = (fix.edits.into_iter())
            .map(|(span, text)| {
                let file = span.source.path().unwrap().file_name().unwrap();
                let file = file.to_string_lossy().to_string();
                (
                    file,
                    span.start_offset,
                    span.start_offset + span.length,
                    text,
                )
            })
            .collect();
        let overlaps = edits.iter().any(|(file, start, end, _)| {
            (taken.iter()).any(|(f, s, e, _)| {
                f == file
                    && ((start < e && s < end)
                        || ((start == end || s == e) && s <= end && start <= e))
            })
        });
        if !overlaps {
            taken.extend(edits);
        }
    }
    taken.sort_by_key(|(_, start, ..)| std::cmp::Reverse(*start));
    let out: Vec<String> = (files.iter())
        .map(|(name, source)| {
            let mut text = source.to_string();
            for (_, start, end, new) in taken.iter().filter(|(f, ..)| f == name) {
                text.replace_range(*start..*end, new);
            }
            text
        })
        .collect();
    let again: Vec<(&str, &str)> = (files.iter().zip(&out))
        .map(|((name, _), text)| (*name, text.as_str()))
        .collect();
    let dir = program(&again);
    let analysis = analyze(
        &program_root(&dir.path().join("main.som")),
        &Options::default(),
    );
    assert!(
        analysis.errors.is_empty(),
        "the fixed program doesn't check:\n{out:?}\n{:?}",
        analysis.errors
    );
    out
}

#[test]
fn loop_condition() {
    // Not with an `else`, a comment, or anything else in the loop.
    let source = "\
fn count(xs: &[i32]) -> i32 {
    let mut n = 0
    for x in xs {
        if x > 2 {
            n += x
        }
    }
    for x in xs {
        if x > 2 { n += 1 } else { n -= 1 }
    }
    for x in xs {
        // Counted.
        if x > 2 { n += 1 }
    }
    for x in xs {
        n += 1
        if x > 2 { n += 1 }
    }
    n
}
fn main() -> i32 = count(&[1, 5])
";
    let main = [("main.som", source)];
    assert_eq!(found(&main, "LoopCondition"), ["if x > 2"]);
    assert_eq!(
        fixed(&main, "LoopCondition")[0],
        source.replace(
            "    for x in xs {\n        if x > 2 {\n            n += x\n        }\n    }\n",
            "    for x in xs if x > 2 {\n        n += x\n    }\n"
        )
    );
}

#[test]
fn guarded_jump() {
    // Not with an `else`, nor with more than the jump, nor after `@variant`, which goes before an
    // `if`. On a line with more after it, the
    // jump takes the `;` the `}` stood for.
    let source = "\
fn first(xs: &[i32]) -> i32 {
    let mut n = 0
    if xs.len == 0 { return -1 }
    if xs.len == 1 {
        return 0
    }
    loop {
        n += 1
        if n > 3 { break }
        if n == 2 { continue } n += 1
    }
    if n > 9 { return 1 } else { n += 1 }
    if n > 8 { n += 1; return 2 }
    n
}
fn say(n: i32) {
    if n == 0 { return }
}
fn half(n: i32) -> i32 {
    @variant if n == 7 { return 1 }
    2
}
fn main() -> i32 { say(1)\n first(&[1, 5]) + half(3) }
";
    let main = [("main.som", source)];
    assert_eq!(
        found(&main, "GuardedJump"),
        [
            "if xs.len == 0",
            "if xs.len == 1",
            "if n > 3",
            "if n == 2",
            "if n == 0"
        ]
    );
    let expected = source
        .replace("if xs.len == 0 { return -1 }", "return -1 if xs.len == 0")
        .replace(
            "if xs.len == 1 {\n        return 0\n    }",
            "return 0 if xs.len == 1",
        )
        .replace("if n > 3 { break }", "break if n > 3")
        .replace("if n == 2 { continue } n", "continue if n == 2; n")
        .replace("if n == 0 { return }", "return if n == 0");
    assert_eq!(fixed(&main, "GuardedJump")[0], expected);
}

#[test]
fn self_dot() {
    // Not `0..self.len`, which `0...len` would read otherwise; nor `0 self.at`, where `.at`
    // would be a field of what's before it; nor `self.get<i32>()`, whose type arguments
    // don't read after a `.`.
    let source = "\
struct Row { len: i32, at: i32 }
impl Row {
    fn size(&self) -> i32 = self.len
    fn get<T>(&self) -> i32 = .at
    fn last(&self) -> i32 {
        let mut k = 0
        for i in 0..self.len { k = i }
        k + self.size() + self.get<i32>()
    }
    fn told(&self) -> string = \"{self.len}\"
    fn pick(&self) -> i32 = if self.len > 0 self.at else 0
}
fn main() -> i32 { let r = Row { len: 3, at: 0 }\n r.last() + r.pick() + r.told().len as i32 }
";
    let main = [("main.som", source)];
    assert_eq!(found(&main, "SelfDot"), ["self", "self", "self", "self"]);
    let expected = source
        .replace("= self.len\n", "= .len\n")
        .replace("k + self.size()", "k + .size()")
        .replace("{self.len}", "{.len}")
        .replace("if self.len > 0", "if .len > 0");
    assert_eq!(fixed(&main, "SelfDot")[0], expected);
}

#[test]
fn field_shorthand() {
    // Not a field given another name, nor the first on a line of its own: `Point {` then
    // `x` doesn't read as making one.
    let source = "\
struct Point { x: i32, y: i32 }
fn main() -> i32 {
    let x = 1
    let y = 2
    let a = Point { x: x, y }
    let b = Point { x: y, y: x }
    let c = Point {
        x: x
        y: y
    }
    a.x + b.y + c.x
}
";
    let main = [("main.som", source)];
    assert_eq!(found(&main, "FieldShorthand"), ["x: x", "y: y"]);
    let expected = source
        .replace("Point { x: x, y }", "Point { x, y }")
        .replace("        y: y\n", "        y\n");
    assert_eq!(fixed(&main, "FieldShorthand")[0], expected);
}

#[test]
fn expression_body() {
    // Not with a comment or a statement inside, nor `thrown`: without a `->` its block gives
    // nothing, and `= given()` would give an `i32`.
    let source = "\
use som::io
fn add(a: i32, b: i32) -> i32 {
    a + b
}
fn pick(n: i32) -> i32 {
    match n {
        0 => 1,
        _ => 2,
    }
}
fn noted(a: i32) -> i32 {
    // The same.
    a
}
fn kept(a: i32) -> i32 {
    let b = a
    b
}
fn given() -> i32 = 1
fn say() { io::println(\"hi\") }
fn thrown() { given() }
fn main() -> i32 { say()\n thrown()\n add(1, 2) + pick(0) + noted(1) + kept(1) }
";
    let main = [("main.som", source)];
    assert_eq!(found(&main, "ExpressionBody"), ["{", "{", "{"]);
    let expected = source
        .replace("-> i32 {\n    a + b\n}", "-> i32 = a + b")
        .replace(
            "-> i32 {\n    match n {\n        0 => 1,\n        _ => 2,\n    }\n}",
            "-> i32 = match n {\n    0 => 1,\n    _ => 2,\n}",
        )
        .replace("fn say() { io::println(\"hi\") }", "fn say() = io::println(\"hi\")");
    assert_eq!(fixed(&main, "ExpressionBody")[0], expected);
}

#[test]
fn negated_comparison() {
    // Not of floats, where NaN is neither; not where `==` around it would take it apart.
    let source = "\
fn f(a: i32, b: i32, x: f64, y: f64, s: string, done: bool) -> bool {
    let one = !(a < b)
    let two = !(a == b) && !(s == \"x\")
    let three = !(x < y)
    let four = !(a <= b) == done
    one && two && three && four
}
fn main() -> i32 = if f(1, 2, 1.0, 2.0, \"a\", true) 1 else 0
";
    let main = [("main.som", source)];
    assert_eq!(
        found(&main, "NegatedComparison"),
        ["!(a < b)", "!(a == b)", "!(s == \"x\")"]
    );
    let expected = source
        .replace("!(a < b)", "a >= b")
        .replace("!(a == b) && !(s == \"x\")", "a != b && s != \"x\"");
    assert_eq!(fixed(&main, "NegatedComparison")[0], expected);
}

#[test]
fn double_not() {
    // Not of an optional, where `!!` says whether it holds one.
    let source = "\
fn f(done: bool, maybe: i32?) -> bool = !!done && !!maybe
fn main() -> i32 = if f(true, none) 1 else 0
";
    let main = [("main.som", source)];
    assert_eq!(found(&main, "DoubleNot"), ["!!"]);
    assert_eq!(
        fixed(&main, "DoubleNot")[0],
        source.replace("!!done", "done")
    );
}

#[test]
fn set_by_if() {
    // Not where a branch reads it, nor without an `else`. A number written out in a branch
    // takes the variable's type with it, unless it's an `i32`.
    let source = "\
fn f(n: i32) -> i32 {
    let mut k = 0
    if n > 5 {
        k = 1
    } else if n > 2 {
        k = 2
    } else {
        k = 3
    }
    let mut wide = 0u64
    if n > 1 { wide = 4 } else { wide = 5 }
    let mut read = 1
    if n > 1 { read = read + 1 } else { read = 2 }
    let mut half = 0
    if n > 1 { half = 1 }
    k + wide as i32 + read + half
}
fn main() -> i32 = f(3)
";
    let main = [("main.som", source)];
    assert_eq!(found(&main, "SetByIf"), ["k", "wide"]);
    let expected = source
        .replace(
            "k = 0\n    if n > 5 {\n        k = 1\n    } else if n > 2 {\n        k = 2\n    } else {\n        k = 3\n",
            "k = if n > 5 {\n        1\n    } else if n > 2 {\n        2\n    } else {\n        3\n",
        )
        .replace(
            "wide = 0u64\n    if n > 1 { wide = 4 } else { wide = 5 }",
            "wide: u64 = if n > 1 { 4 } else { 5 }",
        );
    assert_eq!(fixed(&main, "SetByIf")[0], expected);
}

#[test]
fn empty_drop() {
    let source = "\
struct Holder { n: i32 }

impl Drop for Holder {
    fn drop(&mut self) {}
}

struct Loud { n: i32 }
impl Drop for Loud {
    fn drop(&mut self) { .n = 0 }
}
fn main() -> i32 = Holder { n: 1 }.n + Loud { n: 1 }.n
";
    let main = [("main.som", source)];
    assert_eq!(found(&main, "EmptyDrop"), ["impl Drop for Holder"]);
    assert_eq!(
        fixed(&main, "EmptyDrop")[0],
        source.replace(
            "\nimpl Drop for Holder {\n    fn drop(&mut self) {}\n}\n",
            ""
        )
    );
}

#[test]
fn passed_on() {
    // Not `else return 0`; not in an anonymous function, whose `return` is its own; not of
    // what an `if` around it checked; and not `else fail "…"`, which says more.
    let source = "\
fn second(xs: &List<i32>) -> i32? {
    let v = xs.get(1) else return none
    let w = xs.get(0) else return 0
    let f = (n: i32) => {
        let k = xs.get(0) else return none
        let r: i32? = *k + n
        r
    }
    let mut best: i32? = none
    if xs.len > 3 { best = 2 }
    let z = if best { let c = best else return none; c } else { 0 }
    *v + *w + (f(1) else 0) + z
}
fn may(t: i32) -> i32! {
    if t == 0 { fail \"zero\" }
    t
}
fn parse(t: i32) -> i32! {
    let n = may(t) else e => fail e
    let m = may(t) else fail \"reading it\"
    n + m
}
fn main() -> i32 {
    let mut list: List<i32> = List::empty()
    list.push(1)
    (second(&list) else 0) + (parse(1) else 0)
}
";
    let main = [("main.som", source)];
    assert_eq!(
        found(&main, "PassedOn"),
        [" else return none", " else e => fail e"]
    );
    let expected = source
        .replace("xs.get(1) else return none", "xs.get(1)?")
        .replace("may(t) else e => fail e", "may(t)?");
    assert_eq!(fixed(&main, "PassedOn")[0], expected);
}

#[test]
fn if_else() {
    // Not where the branch gives something else, nor where the optional isn't the branch.
    let source = "\
fn pick(o: i32?, p: i32?) -> i32 {
    let a = if o { o } else { 3 }
    let b = if o { 1 } else { 3 }
    let c = if o { p else 0 } else { 3 }
    a + b + c
}
fn main() -> i32 = pick(none, 2)
";
    let main = [("main.som", source)];
    assert_eq!(found(&main, "IfElse"), ["if o"]);
    assert_eq!(
        fixed(&main, "IfElse")[0],
        source.replace("if o { o } else { 3 }", "o else 3")
    );
}

/// Text is shared out of a field behind a reference, written either way.
#[test]
fn if_else_of_a_field_behind_a_reference() {
    let source = "\
struct Url { path: string? }
impl Url {
    fn target(&self) -> string {
        let target = if .path { .path } else { \"/\" }
        target
    }
}
fn main() -> i32 = Url { path: \"/a\" }.target().len as i32
";
    let main = [("main.som", source)];
    let fixed = fixed(&main, "IfElse");
    assert_eq!(
        fixed[0],
        source.replace("if .path { .path } else { \"/\" }", ".path else \"/\"")
    );
}

#[test]
fn needless_interpolation() {
    // Not of what isn't a `string`, nor with more text around it.
    let source = "\
fn show(s: string, n: i32) -> string {
    let a = \"{s}\"
    let b = \"{n}\"
    let c = \"{s}!\"
    a + b + c + s
}
fn main() -> i32 = show(\"a\", 1).len as i32
";
    let main = [("main.som", source)];
    assert_eq!(found(&main, "NeedlessInterpolation"), ["\"{s}\""]);
    assert_eq!(
        fixed(&main, "NeedlessInterpolation")[0],
        source.replace("let a = \"{s}\"", "let a = s")
    );
}

#[test]
fn copy_attribute() {
    // Of a generic type only where the impl's parameters are the type's, bounds and all, not
    // of one with a field `@Copy` would need to be `Copy`. The attribute goes where the type
    // is, in its own file, joining any attributes it has.
    let main = "\
impl Copy for Point {}

@Eq
struct Size { w: i32 }

impl Copy for Size {}

struct Pair<T> { a: T }
impl Copy for Pair where T is Copy {}
struct Raw { at: * }
impl Copy for Raw {}

struct Handle<T> { id: u32 }

impl Copy for Handle {}
fn main() -> i32 {
    let p = Point { x: 1 }
    let q = p
    let s = Size { w: 2 }
    let t = s
    let r = Pair { a: 1 }
    let u = r
    p.x + q.x + s.w + t.w + r.a + u.a
}
";
    let point = "/// A point.\nmod struct Point { mod x: i32 }\n";
    let files = [("main.som", main), ("point.som", point)];
    assert_eq!(
        found(&files, "CopyAttribute"),
        [
            "impl Copy for Point",
            "impl Copy for Size",
            "impl Copy for Handle"
        ]
    );
    let expected_main = main
        .replace("impl Copy for Point {}\n\n", "")
        .replace("@Eq\n", "@Copy @Eq\n")
        .replace("\nimpl Copy for Size {}\n", "")
        .replace(
            "struct Handle<T> { id: u32 }\n\nimpl Copy for Handle {}\n",
            "@Copy\nstruct Handle<T> { id: u32 }\n\n",
        );
    assert_eq!(
        fixed(&files, "CopyAttribute"),
        [
            expected_main,
            "/// A point.\n@Copy\nmod struct Point { mod x: i32 }\n".to_string()
        ]
    );
}

#[test]
fn min_and_max() {
    // Not of floats (NaN), nor where a side does something when worked out, nor where the
    // branches are the two sides in no order that `min` or `max` gives.
    let source = "\
fn pick(a: i32, b: i32, x: f32, y: f32) -> i32 {
    let m = if a > b { a } else { b }
    let n = if a < b { a } else { b }
    let o = if a < b { b } else { a }
    let p = if a >= b { b } else { a }
    let q = if x > y { x } else { y }
    let r = if a > b { a } else { b + 1 }
    let s = if next(a) > b { next(a) } else { b }
    m + n + o + p + r + s + q as i32
}
fn next(a: i32) -> i32 = a + 1
fn main() -> i32 = pick(1, 2, 1.0, 2.0)
";
    let main = [("main.som", source)];
    assert_eq!(
        found(&main, "MinMax"),
        [
            "if a > b",
            "if a < b",
            "if a < b",
            "if a >= b"
        ]
    );
    let fixed = &fixed(&main, "MinMax")[0];
    assert!(fixed.contains("let m = a.max(b)\n"), "{fixed}");
    assert!(fixed.contains("let n = a.min(b)\n"), "{fixed}");
    assert!(fixed.contains("let o = b.max(a)\n"), "{fixed}");
    assert!(fixed.contains("let p = b.min(a)\n"), "{fixed}");
}

#[test]
fn clamp() {
    // Not of limits that aren't numbers written out, nor ones the wrong way round.
    let source = "\
fn keep(x: i32, lo: i32) -> i32 {
    let a = if x < 0 { 0 } else if x > 9 { 9 } else { x }
    let b = if x > 9 { 9 } else if x < 0 { 0 } else { x }
    let c = if x < lo { lo } else if x > 9 { 9 } else { x }
    let d = if x < 9 { 9 } else if x > 0 { 0 } else { x }
    a + b + c + d
}
fn main() -> i32 = keep(5, 1)
";
    let main = [("main.som", source)];
    assert_eq!(found(&main, "Clamp"), ["if x < 0", "if x > 9"]);
    let fixed = &fixed(&main, "Clamp")[0];
    assert_eq!(fixed.matches("x.clamp(0, 9)").count(), 2, "{fixed}");
}

#[test]
fn saturating_subtract() {
    // Not of signed numbers, which stop at their least number, not 0.
    let source = "\
fn rest(a: u32, b: u32, c: i32, d: i32) -> u32 {
    let x = if a > b { a - b } else { 0 }
    let y = if a < b { 0 } else { a - b }
    let z = if c > d { c - d } else { 0 }
    let w = if a > b { b - a } else { 0 }
    x + y + z as u32 + w
}
fn main() -> i32 = rest(3, 1, 3, 1) as i32
";
    let main = [("main.som", source)];
    assert_eq!(
        found(&main, "SaturatingSubtract"),
        ["if a > b", "if a < b"]
    );
    let fixed = &fixed(&main, "SaturatingSubtract")[0];
    assert_eq!(fixed.matches("let x = a -| b\n").count(), 1, "{fixed}");
    assert_eq!(fixed.matches("let y = a -| b\n").count(), 1, "{fixed}");
}

#[test]
fn index_loop() {
    // Not where the index is used for anything else, nor of what the loop changes, nor of
    // what isn't a number, nor from anywhere but 0.
    let source = "\
fn total(numbers: &[i32], names: &[string], other: &[i32]) -> i32 {
    let mut t = 0
    for i in 0..numbers.len { t += numbers[i] * 2 }
    for i in 0..numbers.len { t += numbers[i] + i as i32 }
    for i in 1..numbers.len { t += numbers[i] }
    for i in 0..names.len { t += names[i].len as i32 }
    let item = 5
    for i in 0..numbers.len { t += numbers[i] + item }
    t
}
fn local() -> i32 {
    let values = [1, 2, 3]
    let mut mine = [1, 2, 3]
    let mut t = 0
    for i in 0..values.len { t += values[i] }
    for i in 0..mine.len { t += mine[i] }
    t
}
fn main() -> i32 = total(&[1, 2], &[\"a\"], &[3, 4]) + local()
";
    let main = [("main.som", source)];
    assert_eq!(
        found(&main, "IndexLoop"),
        [
            "for i in 0..numbers.len",
            "for i in 0..numbers.len",
            "for i in 0..values.len"
        ]
    );
    let fixed = &fixed(&main, "IndexLoop")[0];
    assert!(fixed.contains("for number in numbers { t += number * 2 }"), "{fixed}");
    assert!(fixed.contains("for value in values { t += value }"), "{fixed}");
    assert!(fixed.contains("for i in 0..mine.len"), "{fixed}");
}

#[test]
fn identity_operation() {
    // Not of a float, where `x + 0.0` is `0.0` for `-0.0`, nor `0 - x`, nor `x * 0`.
    let source = "\
fn f(a: i32, b: u8, x: f32) -> i32 {
    let c = a + 0
    let d = 1 * a
    let e = (b as i32) << 0
    let g = a * 1 + 0 - 0
    let h = 0 - a
    let k = a * 0
    let y = x + 0.0
    c + d + e + g + h + k + (y as i32) + (a / 1) + (a |  0)
}
fn main() -> i32 = f(1, 2, 3.0)
";
    let main = [("main.som", source)];
    assert_eq!(
        found(&main, "IdentityOperation"),
        ["a + 0", "1 * a", "(b as i32) << 0", "a * 1", "a / 1", "a |  0"]
    );
    let fixed = &fixed(&main, "IdentityOperation")[0];
    assert!(fixed.contains("let c = a\n"), "{fixed}");
    assert!(fixed.contains("let d = a\n"), "{fixed}");
    assert!(fixed.contains("let e = (b as i32)\n"), "{fixed}");
    assert!(fixed.contains("let h = 0 - a\n"), "{fixed}");
    assert!(fixed.contains("x + 0.0"), "{fixed}");
}

#[test]
fn same_branches() {
    // A condition that calls something isn't dropped by the fix, and branches that differ are left.
    let source = "\
fn noisy(n: i32) -> bool = n > 0
fn f(a: i32, b: i32) -> i32 {
    let x = if a > b { a + 1 } else { a + 1 }
    let y = if noisy(a) { b } else { b }
    let z = if a > b { a } else { b }
    x + y + z
}
fn g(a: i32) -> i32 {
    let mut n = 0
    if a > 3 {
        n += 1
        n += 2
    } else {
        n += 1
        n += 2
    }
    n
}
fn main() -> i32 = f(1, 2) + g(4)
";
    let main = [("main.som", source)];
    assert_eq!(
        found(&main, "SameBranches"),
        ["if a > b", "if noisy(a)", "if a > 3"]
    );
    let fixed = &fixed(&main, "SameBranches")[0];
    assert!(fixed.contains("let x = a + 1\n"), "{fixed}");
    assert!(fixed.contains("if noisy(a) { b } else { b }"), "{fixed}");
    assert!(fixed.contains("let z = if a > b { a } else { b }"), "{fixed}");
}
