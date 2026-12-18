//! Hints for what could be written more simply: a `T!` that never fails, a `T?` that always
//! gives a value, a `&mut` nothing changes through, an `any` only one type is, iterator
//! shortcuts, an index nothing reads, an `assert` known while compiling, and a value a
//! constant of its type names. Each is one program where it's given, with what's like it but
//! isn't beside it, and the program its fixes make.

use som_driver::{Options, Warning, check};
use std::path::{Path, PathBuf};

fn write(dir: &Path, source: &str) -> PathBuf {
    let path = dir.join("main.som");
    std::fs::write(&path, source).unwrap();
    path
}

/// The hints a program gets, each as `kind name: what it's shown on`.
fn hints(source: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let main = write(dir.path(), source);
    let checked = check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    (checked.warnings.iter())
        .filter_map(|w| match w {
            Warning::Signature(h) => {
                Some(format!("{} {}: {}", w.kind(), h.name, h.span.get_text()))
            }
            _ => None,
        })
        .collect()
}

/// `source` with the first fix of each of these hints made, as an editor would. Checks the
/// result still checks.
fn fixed(source: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let main = write(dir.path(), source);
    let checked = check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let mut edits: Vec<(std::ops::Range<usize>, String)> = (checked.warnings.iter())
        .filter(|w| matches!(w, Warning::Signature(_)))
        .flat_map(|w| w.to_diagnostic().fixes.into_iter().take(1))
        .flat_map(|fix| fix.edits)
        .map(|(span, text)| (span.start_offset..span.start_offset + span.length, text))
        .collect();
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut text = source.to_string();
    for (range, with) in edits {
        text.replace_range(range, &with);
    }
    let after = write(dir.path(), &text);
    if let Err(e) = check(&after, &Options::default()) {
        panic!("the fixed program doesn't check:\n{text}\n{e:?}");
    }
    text
}

#[test]
fn a_failable_function_that_never_fails() {
    // `half` and `twice` never fail, and their callers' `?` and `else` can go; `kept` never
    // fails either, but a caller keeps what it gives as a `T!`, so it has no fix. The rest
    // fail, themselves or through what they call, or are used as a value of their type.
    let source = "fn half(n: i32) -> i32! {\n    n / 2\n}\n\
fn twice(n: i32) -> i32! {\n    let h = half(n)?\n    h * 4\n}\n\
fn kept(n: i32) -> i32! = n\n\
fn parse(n: i32) -> i32! {\n    if n < 0 { fail \"negative\" }\n    n\n}\n\
fn through(n: i32) -> i32! = parse(n)\n\
fn passed(n: i32) -> i32! {\n    let v = parse(n)?\n    v + 1\n}\n\
fn halved(n: i32) -> i32! = n / 2\n\
fn apply(f: fn(i32) -> i32!, n: i32) -> i32 = f(n) else 0\n\
fn main() -> i32 {\n    let a = half(4) else 0\n    let b = twice(2) else e => 1\n    let r = kept(1)\n    let c = r else 0\n\
    a + b + c + (through(1) else 0) + (passed(2) else 0) + apply(halved, 4)\n}\n";
    assert_eq!(
        hints(source),
        [
            "NeverFails half: i32!",
            "NeverFails twice: i32!",
            "NeverFails kept: i32!"
        ]
    );
    let expected = source
        .replacen("fn half(n: i32) -> i32!", "fn half(n: i32) -> i32", 1)
        .replacen("fn twice(n: i32) -> i32!", "fn twice(n: i32) -> i32", 1)
        .replacen("half(n)?", "half(n)", 1)
        .replacen("half(4) else 0", "half(4)", 1)
        .replacen("twice(2) else e => 1", "twice(2)", 1);
    assert_eq!(fixed(source), expected);
}

#[test]
fn an_optional_function_that_always_gives_a_value() {
    // `first` and `found` always give a value; `found`'s caller checks it with an `if`, so it
    // has no fix. The rest can give `none`: by `return none`, by `?`, or by passing one on.
    let source = "fn first(xs: &[i32]) -> i32? {\n    if xs.len == 0 { return 0 }\n    7\n}\n\
fn found(n: i32) -> i32? = n\n\
fn nothing(xs: &[i32]) -> i32? {\n    if xs.len == 0 { return none }\n    7\n}\n\
fn get(xs: &[i32]) -> i32? = xs.get(0)?\n\
fn passed(xs: &[i32]) -> i32? = nothing(xs)\n\
fn main() -> i32 {\n    let xs = [1, 2]\n    let a = first(&xs) else 3\n    let f = found(2)\n    if f { return f }\n\
    a + (nothing(&xs) else 0) + (get(&xs) else 0) + (passed(&xs) else 0)\n}\n";
    assert_eq!(
        hints(source),
        ["NeverNone first: i32?", "NeverNone found: i32?"]
    );
    let expected = source
        .replacen(
            "fn first(xs: &[i32]) -> i32?",
            "fn first(xs: &[i32]) -> i32",
            1,
        )
        .replacen("first(&xs) else 3", "first(&xs)", 1);
    assert_eq!(fixed(source), expected);
}

#[test]
fn a_mut_reference_nothing_changes_through() {
    // `total`'s `p` and `get`'s `self` are only read. The others change what they're lent,
    // pass it on to be changed, lend it `&mut`, are filled by `out`, or are named unused.
    let source = "struct Point { x: i32, y: i32 }\n\
struct Counter { n: i32 }\n\
impl Counter {\n    fn get(&mut self) -> i32 = .n\n}\n\
fn total(p: &mut Point) -> i32 = p.x + p.y\n\
fn set(p: &mut Point) { p.x = 3 }\n\
fn passes(p: &mut Point) { set(p) }\n\
fn grows(xs: &mut List<i32>) { xs.push(1) }\n\
fn whole(p: &mut Point) { *p = Point { x: 0, y: 0 } }\n\
fn lends(p: &mut Point) { let r = &mut p.y; *r = 2 }\n\
fn untouched(value: &mut i32) {}\n\
fn kept(_value: &mut i32) {}\n\
fn main() -> i32 {\n    let mut p = Point { x: 1, y: 2 }\n    let mut c = Counter { n: 1 }\n    let t = total(&mut p)\n\
    set(&mut p)\n    passes(&mut p)\n    whole(&mut p)\n    lends(&mut p)\n\
    let mut xs: List<i32> = List::empty()\n    grows(&mut xs)\n    untouched(out n)\n    let mut m = 1\n    kept(&mut m)\n\
    t + c.get() + p.x + n + m\n}\n";
    assert_eq!(
        hints(source),
        [
            "NeedlessMutRef self: &mut self",
            "NeedlessMutRef p: &mut Point"
        ]
    );
    let expected = source
        .replacen("fn get(&mut self)", "fn get(&self)", 1)
        .replacen("fn total(p: &mut Point)", "fn total(p: &Point)", 1)
        .replacen("total(&mut p)", "total(&p)", 1);
    assert_eq!(fixed(source), expected);
}

#[test]
fn an_any_only_one_type_becomes() {
    // Only a `Dog` is ever an `any Speak`; an `any Sound` is a `Dog` or a `Cat`. No fix.
    let source = "trait Speak {\n    pub fn speak(&self) -> i32\n}\n\
trait Sound {\n    pub fn sound(&self) -> i32\n}\n\
struct Dog {}\n\
struct Cat {}\n\
impl Speak for Dog { fn speak(&self) -> i32 = 1 }\n\
impl Sound for Dog { fn sound(&self) -> i32 = 1 }\n\
impl Sound for Cat { fn sound(&self) -> i32 = 2 }\n\
fn pick() -> any Speak = Dog {}\n\
fn hear(dog: bool) -> any Sound {\n    if dog { return Dog {} }\n    Cat {}\n}\n\
fn main() -> i32 = pick().speak() + hear(true).sound()\n";
    assert_eq!(hints(source), ["OneAnyType any Speak: any Speak"]);
    assert_eq!(fixed(source), source);
}

#[test]
fn an_iterator_call_with_a_shorter_form() {
    // `where(…).first()` is `first(…)`, and `nth(0)` is `first()`; not a `where` before any
    // other call, nor `nth` of another place.
    let source = "fn main() -> i32 {\n    let xs = [1, 2, 3]\n    let a = xs.where(x => *x > 1).first() else 0\n    let b = xs.nth(0) else 0\n\
    let c = xs.where(x => *x > 1).count(x => *x > 2)\n    let d = xs.nth(1) else 0\n    a + b + c as i32 + d\n}\n";
    assert_eq!(
        hints(source),
        [
            "IteratorShortcut where(x => *x > 1).first(): where(x => *x > 1).first()",
            "IteratorShortcut nth(0): nth(0)"
        ]
    );
    let expected = source
        .replacen("xs.where(x => *x > 1).first()", "xs.first(x => *x > 1)", 1)
        .replacen("xs.nth(0)", "xs.first()", 1);
    assert_eq!(fixed(source), expected);
}

#[test]
fn an_index_nothing_reads() {
    // The first loop never reads `x.index`; the second does.
    let source = "fn main() -> i32 {\n    let mut xs: List<i32> = List::empty()\n    xs.push(2)\n    let mut total = 0\n\
    for x in xs.with_index() { total += x.value }\n\
    for y in xs.with_index() { total += y.value * y.index as i32 }\n    total + xs.len as i32\n}\n";
    assert_eq!(hints(source), ["NeedlessIndex x: xs.with_index()"]);
    let expected = source.replacen(
        "for x in xs.with_index() { total += x.value }",
        "for x in &xs { total += x }",
        1,
    );
    assert_eq!(fixed(source), expected);
}

#[test]
fn an_assert_known_to_hold_while_compiling() {
    // Of constants, and always true: not of a variable, nor one never true, nor in a test.
    let source = "@const SIZE = 4\n\
fn main() -> i32 {\n    assert(SIZE > 2)\n    assert(SIZE * 2 == 8, \"eight\")\n    let n = 3\n    assert(n > 2)\n    if n > 5 { assert(SIZE > 9) }\n    0\n}\n\
@test\nfn sizes() {\n    assert(SIZE == 4)\n}\n";
    assert_eq!(
        hints(source),
        [
            "ConstAssert assert(SIZE > 2): assert(SIZE > 2)",
            "ConstAssert assert(SIZE * 2 == 8, \"eight\"): assert(SIZE * 2 == 8, \"eight\")"
        ]
    );
    let expected = source
        .replacen("    assert(SIZE > 2)", "    @assert(SIZE > 2)", 1)
        .replacen("    assert(SIZE * 2", "    @assert(SIZE * 2", 1);
    assert_eq!(fixed(source), expected);
}

#[test]
fn a_value_a_constant_of_its_type_names() {
    // Written out as a struct literal, or a call given numbers, each worked out while
    // compiling: `Point::ZERO`, `Point::ONE`, the standard `Color::WHITE`. Not other values,
    // nor a call given nothing, nor a number, though `0.5` is `Point::HALF`'s value.
    let source = "struct Point { x: f32, y: f32 }\n\
impl Point {\n    @const ZERO: Point = Point { x: 0.0, y: 0.0 }\n    @const ONE: Point = make(1.0, 1.0)\n    @const HALF: f32 = 0.5\n}\n\
fn make(x: f32, y: f32) -> Point = Point { x, y }\n\
fn origin() -> Point = Point::ZERO\n\
fn main() -> i32 {\n    let a = Point { y: 0.0, x: 0.0 }\n    let b = make(1.0, 1)\n    let c = make(0.0, 0.0)\n\
    let d = make(1.5, 0.0)\n    let e = Point { x: 0.5, y: 0.0 }\n    let o = origin()\n    let h: f32 = 0.5\n\
    let white = rgb(1.0, 1.0, 1.0)\n    let other = rgb(0.25, 1.0, 1.0)\n\
    (a.x + b.x + c.x + d.x + e.x + o.x + h + white.r + other.r) as i32\n}\n";
    assert_eq!(
        hints(source),
        [
            "NamedConstant Point { y: 0.0, x: 0.0 }: Point { y: 0.0, x: 0.0 }",
            "NamedConstant make(1.0, 1): make(1.0, 1)",
            "NamedConstant make(0.0, 0.0): make(0.0, 0.0)",
            "NamedConstant rgb(1.0, 1.0, 1.0): rgb(1.0, 1.0, 1.0)"
        ]
    );
    let expected = source
        .replacen("let a = Point { y: 0.0, x: 0.0 }", "let a = Point::ZERO", 1)
        .replacen("let b = make(1.0, 1)", "let b = Point::ONE", 1)
        .replacen("let c = make(0.0, 0.0)", "let c = Point::ZERO", 1)
        .replacen(
            "let white = rgb(1.0, 1.0, 1.0)",
            "let white = Color::WHITE",
            1,
        );
    assert_eq!(fixed(source), expected);
}
