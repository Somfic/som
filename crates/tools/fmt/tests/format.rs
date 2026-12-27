use som_fmt::{Error, Options, format};

fn laid_out(source: &str) -> String {
    format(source, &Options::default()).unwrap_or_else(|e| panic!("{e}"))
}

/// Laid out as `expected`, which is laid out already.
fn check(source: &str, expected: &str) {
    assert_eq!(laid_out(source), expected);
    assert_eq!(laid_out(expected), expected);
}

#[test]
fn spaces_indents_and_drops_needless_semicolons() {
    check(
        "fn f(a:i32,b :i32)->i32{\n  let x=a+b;\n      x*2\n}\n",
        "fn f(a: i32, b: i32) -> i32 {\n    let x = a + b\n    x * 2\n}\n",
    );
}

#[test]
fn keeps_a_semicolon_between_statements_on_one_line() {
    check("fn f() { let a = 1; g(a) }\n", "fn f() { let a = 1; g(a) }\n");
}

#[test]
fn generics_prefixes_and_ranges_are_tight() {
    check(
        "fn f(xs: &List< i32 >) -> i32 { let n = - xs.len as i32; for i in 0 .. 3 { } n << 2 }\n",
        "fn f(xs: &List<i32>) -> i32 { let n = -xs.len as i32; for i in 0..3 {} n << 2 }\n",
    );
}

#[test]
fn a_types_bang_is_beside_it_and_a_nots_beside_its_value() {
    check(
        "fn f(a: bool)->List<i32> !{ if a && ! a { fail \"no\" } [] }\nfn g()->!{ }\nfn h(x: i32 !) -> i32 ! = x\n",
        "fn f(a: bool) -> List<i32>! { if a && !a { fail \"no\" } [] }\nfn g() -> ! {}\nfn h(x: i32!) -> i32! = x\n",
    );
}

#[test]
fn an_enum_as_a_fields_type_is_laid_out_as_any_enum() {
    check(
        "struct Url {\n  scheme:enum{Http,Https}=Https\n  mode: enum { A, B } ?\n}\n",
        "struct Url {\n    scheme: enum { Http, Https } = Https\n    mode: enum { A, B }?\n}\n",
    );
}

#[test]
fn joins_a_list_that_fits_and_puts_its_commas_back() {
    // `-b` on a line of its own is the next argument; `- b` goes on with the one before.
    check(
        "fn main() -> i32 {\n    let s = sub(\n        a\n        -b\n    )\n    let j = sub(\n        a\n            - b\n        1\n    )\n    s + j\n}\n",
        "fn main() -> i32 {\n    let s = sub(a, -b)\n    let j = sub(a - b, 1)\n    s + j\n}\n",
    );
}

#[test]
fn breaks_a_list_that_doesnt_fit_one_item_a_line_without_commas() {
    let long = "a_rather_long_argument_name";
    let source = format!("fn f() {{\n    g({long}, {long}, {long}, {long}, {long})\n}}\n");
    let expected = format!("fn f() {{\n    g(\n        {long}\n        {long}\n        {long}\n        {long}\n        {long}\n    )\n}}\n");
    check(&source, &expected);
}

#[test]
fn breaks_before_the_loosest_operators() {
    let long = "some_long_value_name";
    let source = format!("fn f() -> f32 = {long} * {long} + {long} * {long} + {long} * {long} + {long} * {long}\n");
    let expected = format!(
        "fn f() -> f32 = {long} * {long}\n    + {long} * {long}\n    + {long} * {long}\n    + {long} * {long}\n"
    );
    check(&source, &expected);
}

#[test]
fn a_closure_ending_the_arguments_keeps_its_line() {
    let source = "fn f() {\n    each(&mut items, (p) => {\n        p.x = 1\n        p.y = 2\n    })\n}\n";
    check(source, source);
}

#[test]
fn a_struct_literal_that_breaks_needs_no_comma_after_a_shorthand_field() {
    let long = "a_rather_long_field_name";
    let source = format!("fn f() -> P = P {{ x, {long}: 1, {long}2: 2, {long}3: 3, {long}4: 4 }}\n");
    let expected = format!(
        "fn f() -> P = P {{\n    x\n    {long}: 1\n    {long}2: 2\n    {long}3: 3\n    {long}4: 4\n}}\n"
    );
    check(&source, &expected);
}

#[test]
fn keeps_comments_and_one_blank_line() {
    check(
        "// a file\n\n\n\nfn f() {\n    let a = 1 // one\n\n\n    // two\n    g(a,   // the first\n      b)\n}\n",
        "// a file\n\nfn f() {\n    let a = 1 // one\n\n    // two\n    g(\n        a // the first\n        b\n    )\n}\n",
    );
}

#[test]
fn a_comment_inside_an_expression_keeps_the_lines_as_they_are() {
    let source = "fn f(c: u8) -> i64 {\n    if c == 110 { 10 } // n\n    else { 0 }\n}\n";
    check(source, source);
}

#[test]
fn leaves_what_doesnt_parse() {
    assert!(matches!(
        format("fn ( {", &Options::default()),
        Err(Error::Parse { .. })
    ));
}

/// Every file in the repository is laid out the same program, and laid out again, the same.
#[test]
fn the_repository_lays_out_safely() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut files = Vec::new();
    for dir in ["std", "example", "tests/corpus"] {
        walk(&root.join(dir), &mut files);
    }
    assert!(files.len() > 1000, "found {} files", files.len());
    let mut failed = Vec::new();
    for path in &files {
        let source = std::fs::read_to_string(path).unwrap();
        match format(&source, &Options::default()) {
            Ok(text) => {
                if format(&text, &Options::default()).ok().as_deref() != Some(text.as_str()) {
                    failed.push(format!("{}: laid out again, it changes", path.display()));
                }
            }
            Err(Error::Parse { .. }) => {}
            Err(e) => failed.push(format!("{}: {e}", path.display())),
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

fn walk(path: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(path) else { return };
    for entry in entries.flatten().map(|e| e.path()) {
        if entry.is_dir() && !entry.ends_with(".build") {
            walk(&entry, files);
        } else if entry.extension().is_some_and(|e| e == "som") {
            files.push(entry);
        }
    }
}

#[test]
fn a_variants_field_default_is_laid_out_as_a_structs() {
    check(
        "enum Source{Git{url:string,at:string=\"main\"},Local{path:string}}\n",
        "enum Source { Git { url: string, at: string = \"main\" }, Local { path: string } }\n",
    );
}

#[test]
fn a_variants_value_is_laid_out_after_its_enums_type() {
    check(
        "enum Header:string{Accept=\"accept\",Host=\"host\"}\n",
        "enum Header: string { Accept = \"accept\", Host = \"host\" }\n",
    );
}

#[test]
fn a_parameters_default_is_apart_from_its_type() {
    check(
        "fn open(title:string,width:i32=800)->i32=width\n",
        "fn open(title: string, width: i32 = 800) -> i32 = width\n",
    );
}

#[test]
fn a_pointer_of_nothing_in_particular_is_apart_from_what_follows() {
    check(
        "fn f(x: &u8, w: &W) -> cstr { let at = w as *as *Waiting<T>; x as *as cstr }\n",
        "fn f(x: &u8, w: &W) -> cstr { let at = w as * as *Waiting<T>; x as * as cstr }\n",
    );
}

#[test]
fn the_calls_of_a_chain_on_lines_of_their_own_stay_there_indented() {
    let source = "impl P {\n    fn f(self) {\n        let a = Self { x: 1 }\n            .up()\n            .down()\n        .shake()\n    }\n}\n";
    check(source, source);
}

#[test]
fn an_operator_after_a_brace_stays_one() {
    let kept = "fn f(w: D, p: &mut D) {\n    let a = D { v: 2.0 } * w\n    let b = D { v: 2.0 } - w\n    let c = D { v: 2 } & w\n    if done { return }\n    *p = a\n    let d = if done { 1 } else { -1 }\n}\n";
    check(kept, kept);
}

#[test]
fn a_where_that_doesnt_fit_goes_on_a_line_of_its_own() {
    check(
        "impl Hash for Stack\n  where T is Hash,\n  N:usize {\n}\n",
        "impl Hash for Stack where T is Hash, N: usize {}\n",
    );
    check(
        "impl Rather for Something where First is Shown + Compare + Copy + Hash, Second is Shown + Compare + Copy + Display + Owned {\n    fn a() {}\n}\n",
        "impl Rather for Something\n    where First is Shown + Compare + Copy + Hash, Second is Shown + Compare + Copy + Display + Owned {\n    fn a() {}\n}\n",
    );
    check(
        "fn a_rather_long_name_for_it(first_parameter: i32, second_parameter: i32) -> i32 where First is Shown + Compare + Copy = 3\n",
        "fn a_rather_long_name_for_it(first_parameter: i32, second_parameter: i32) -> i32\n    where First is Shown + Compare + Copy\n    = 3\n",
    );
    let long = "Shown + Compare + Copy + Hash + Display + Owned + Parallel";
    check(
        &format!("impl Rather for Something where First is {long}, Second is {long} {{}}\n"),
        &format!("impl Rather for Something\n    where First is {long},\n        Second is {long} {{}}\n"),
    );
    // An iterator's method of that name, and a variable's.
    check("fn f() { let n = xs.where(x => x > 1); n }\n", "fn f() { let n = xs.where(x => x > 1); n }\n");
}

#[test]
fn a_type_in_its_own_impl_block_is_self() {
    check(
        "struct Http {}\nimpl Http {\n    pub fn new() -> Http {\n        Http {}\n    }\n    fn of(a: &Http, b: List<Http>) -> Http? = Http::new()\n}\n",
        "struct Http {}\nimpl Http {\n    pub fn new() -> Self {\n        Self {}\n    }\n    fn of(a: &Self, b: List<Self>) -> Self? = Self::new()\n}\n",
    );
    check(
        "struct Pair<T> { a: T }\nimpl Pair {\n    fn same(self) -> Pair<T> = self\n    fn other(self) -> Pair<i32> = Pair { a: 1 }\n}\n",
        "struct Pair<T> { a: T }\nimpl Pair {\n    fn same(self) -> Self = self\n    fn other(self) -> Pair<i32> = Pair { a: 1 }\n}\n",
    );
}

#[test]
fn a_type_named_where_self_isnt_it_is_kept() {
    // A type that isn't in the file could have parameters, `Color` of which is `Color<Opaque>`.
    let source = "impl Color {\n    fn white() -> Color = make()\n}\n";
    check(source, source);
    // An associated type and the header come before `Self`; a pattern doesn't take it; a
    // parameter of the name is another type.
    let source = "struct Http { n: i32 }\nimpl Add<Http> for Http {\n    type Output = Http\n    fn n(&self) -> i32 = match self { Http { n } => n }\n    fn id<Http>(x: Http) -> Http = x\n}\nfn free() -> Http = Http {}\n";
    check(source, source);
}

#[test]
fn an_impls_needless_parameters_are_left_out() {
    let list = "struct List<T> { of: T }\n";
    for (written, shorter) in [
        ("impl<T> List<T> {}", "impl List {}"),
        ("impl List<T> where T {}", "impl List {}"),
        ("impl<T> Drop for List<T> {}", "impl Drop for List {}"),
        ("impl<T is Hash + Eq> Hash for List<T> {}", "impl Hash for List where T is Hash + Eq {}"),
        ("impl<T> Hash for List<T> where T is Hash {}", "impl Hash for List where T is Hash {}"),
        ("impl<T, N: usize> Hash for [T; N] {}", "impl Hash for [T; N] where T, N: usize {}"),
        ("impl<T> List<T?> {}", "impl List<T?> where T {}"),
        // Another name than the struct's, which its methods use.
        ("impl<U> List<U> {}", "impl List<U> where U {}"),
        ("impl List<i32> {}", "impl List<i32> {}"),
    ] {
        check(&format!("{list}{written}\n"), &format!("{list}{shorter}\n"));
    }
    let each = "@for n in [\"a\", \"b\"] {\n    impl<T> List<T> { fn @ident(n)(&self) -> i32 = 1 }\n}\n";
    check(&format!("{list}{each}"), &format!("{list}{}", each.replace("impl<T> List<T>", "impl List")));
    // One whose struct isn't in the file, so whose parameters aren't known.
    check("impl<T> List<T> {}\n", "impl<T> List<T> {}\n");
}

#[test]
fn a_uses_star_is_apart_from_the_block_after_it() {
    check(
        "use extern \"c\"::*{\n    fn fabs(x: f64) -> f64\n}\nuse som::io::*\n",
        "use extern \"c\"::* {\n    fn fabs(x: f64) -> f64\n}\nuse som::io::*\n",
    )
}
