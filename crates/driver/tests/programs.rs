//! Which program a file belongs to, as an editor opening it sees it.

use som_driver::{Options, analyze, program_root};

#[test]
fn a_file_in_a_subfolder_belongs_to_the_program_around_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("main.som"), "fn main() -> i32 { 0 }\n").unwrap();
    std::fs::create_dir(root.join("help")).unwrap();
    let file = root.join("help").join("test.som");
    std::fs::write(&file, "pub fn broken() -> i32 { true }\n").unwrap();

    // The nearest folder with a `main.som`, not the file's own.
    assert_eq!(program_root(&file), root);

    // Nothing uses `help`, but the open file's module is checked anyway.
    let options = Options {
        opened: Some(file.clone()),
        ..Default::default()
    };
    let analysis = analyze(&program_root(&file), &options);
    assert!(
        matches!(&analysis.errors[..], [e] if e.kind() == "Mismatch"),
        "the `bool` returned as an `i32` in test.som: {:?}",
        analysis.errors
    );
    // Without it open, `help` isn't part of the program.
    let unopened = analyze(&program_root(&file), &Options::default());
    assert!(unopened.errors.is_empty(), "{:?}", unopened.errors);
}

#[test]
fn a_file_in_a_subfolder_of_a_library_belongs_to_the_library() {
    let dir = tempfile::tempdir().unwrap();
    // The library is in a program's folder, and isn't the program's.
    std::fs::write(dir.path().join("main.som"), "fn main() -> i32 { 0 }\n").unwrap();
    let root = dir.path().join("creature");
    std::fs::create_dir_all(root.join("motion")).unwrap();
    std::fs::write(root.join("@package.som"), "Package { name: \"creature\" }\n").unwrap();
    std::fs::write(root.join("creature.som"), "pub use creature::motion\n").unwrap();
    let file = root.join("motion").join("fans.som");
    std::fs::write(&file, "pub fn broken() -> i32 { true }\n").unwrap();
    assert_eq!(program_root(&file), root);

    let options = Options {
        opened: Some(file.clone()),
        ..Default::default()
    };
    let analysis = analyze(&program_root(&file), &options);
    assert!(
        matches!(&analysis.errors[..], [e] if e.kind() == "Mismatch"),
        "the `bool` returned as an `i32` in fans.som, once: {:?}",
        analysis.errors
    );
    assert!(!root.join("motion").join(".build").exists());
}

#[test]
fn a_file_outside_any_program_is_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("lone.som");
    std::fs::write(&file, "fn main() -> i32 { 0 }\n").unwrap();
    assert_eq!(program_root(&file), dir.path());
}

#[test]
fn checks_run_while_compiling_are_reported_to_an_editor() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(
        &file,
        "@const TEST = 12;\n@assert(TEST == 0, \"TEST is not 0\");\nfn main() -> i32 = 0;\n",
    )
    .unwrap();
    let analysis = analyze(&program_root(&file), &Options::default());
    assert!(
        matches!(&analysis.errors[..], [e] if e.kind() == "ConstFailed"),
        "the failed `@assert`: {:?}",
        analysis.errors
    );
}

#[test]
fn an_unknown_built_in_in_an_at_for_is_the_only_error() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(
        &file,
        "enum Kind { A, B, C }\n\
         fn index(k: Kind) -> usize = match k {\n    @for (i, v) in @variants(Kind) { v => i, }\n};\n\
         fn main() -> i32 = 0;\n",
    )
    .unwrap();
    // What an editor's told: the same as `som build`, nothing more.
    let analysis = analyze(&program_root(&file), &Options::default());
    assert_eq!(analysis.errors.len(), 1, "{:?}", analysis.errors);
    assert!(
        analysis.errors[0]
            .to_diagnostic()
            .message
            .plain()
            .contains("can't find built-in"),
        "{:?}",
        analysis.errors
    );
}

#[test]
fn an_editor_works_out_constants_used_in_types() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(
        &file,
        "fn size() -> usize = 2 * 64;\n\
         @const SIZE = size();\n\
         struct Ring { slots: [i32; SIZE] }\n\
         fn main() -> i32 { let ring = Ring { slots: [0; SIZE] }; ring.slots[127] }\n",
    )
    .unwrap();
    // As `som build` sees it: `SIZE` is worked out, so `[i32; SIZE]` has 128 slots.
    let analysis = analyze(&program_root(&file), &Options::default());
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
}

/// The ` as T`s an editor shows faded: each converts nothing that wouldn't be without it.
fn needless_casts(source: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(&file, source).unwrap();
    let analysis = analyze(&program_root(&file), &Options::default());
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    (analysis.warnings.iter())
        .filter_map(|w| match w {
            som_driver::Warning::NeedlessCast(span) => {
                let line = span.start.line;
                Some(format!("{line}:{}", span.get_text()))
            }
            _ => None,
        })
        .collect()
}

/// The `From::from` calls an editor shows faded, each as `line:call`: each argument would be
/// converted without its call.
fn needless_froms(source: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(&file, source).unwrap();
    let analysis = analyze(&program_root(&file), &Options::default());
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    (analysis.warnings.iter())
        .filter_map(|w| match w {
            som_driver::Warning::NeedlessFrom { call, .. } => {
                Some(format!("{}:{}", call.start.line, call.get_text()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn froms_converting_what_would_be_anyway_are_needless() {
    let froms = needless_froms(
        "struct A { name: string }\n\
         fn named() -> string = string::from(\"a\")\n\
         fn take(s: string) -> usize = s.len\n\
         fn main() -> i32 {\n\
             let a = A { name: string::from(\"b\") }\n\
             let list: List = List::from([1, 2])\n\
             let mut names: List<string> = List::empty()\n\
             names.push(string::from(\"c\"))\n\
             let loose = string::from(\"d\")\n\
             let joined = string::from(\"e/\") + loose\n\
             (take(string::from(\"f\")) + a.name.len + named().len + list.len + names.len + joined.len) as i32\n\
         }\n",
    );
    // Not `loose`, whose type the call decides, nor the `+`'s left side, which isn't expected
    // to be anything.
    assert_eq!(
        froms,
        [
            "2:string::from(\"a\")",
            "5:string::from(\"b\")",
            // What it holds left to follow from the array, as it would without the call.
            "6:List::from([1, 2])",
            "8:string::from(\"c\")",
            "11:string::from(\"f\")",
        ]
    );
}

/// The conditions that are always true or never, each as `line:true|false:condition`.
fn settled_conditions(source: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(&file, source).unwrap();
    let analysis = analyze(&program_root(&file), &Options::default());
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    (analysis.warnings.iter())
        .filter_map(|w| match w {
            som_driver::Warning::SettledCondition(s) => Some(format!(
                "{}:{}:{}",
                s.span.start.line,
                s.truth,
                s.span.get_text()
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn conditions_known_already_are_settled() {
    let settled = settled_conditions(
        "fn get(xs: &[i32], i: usize) -> i32 {\n\
             if i >= xs.len { return 0; }\n\
             if i < xs.len { xs[i] } else { 0 }\n\
         }\n\
         fn sign(n: i32) -> i32 {\n\
             if n < 0 { -1 } else if n == 0 { 0 } else if n > 0 { 1 } else { 2 }\n\
         }\n\
         fn byte(b: u8) -> bool = b >= 0\n\
         fn both(i: i32, n: i32) -> bool = i < n && i < n + 1\n\
         fn counted(n: i32) -> i32 {\n\
             let mut total = 0\n\
             for i in 0..2 {\n\
                 if i == 0 { total += 1 } else { total += 2 }\n\
             }\n\
             let debug = false\n\
             if debug { total += 100 }\n\
             while true { break; }\n\
             if n > 3 { total += 1 }\n\
             assert(total >= 0, \"counted\")\n\
             total\n\
         }\n\
         fn main() -> i32 = get([1, 2], 1) + sign(3) + (if byte(1) && both(1, 2) { 1 } else { 0 }) + counted(5)\n",
    );
    // Not `i == 0` in a loop gone round twice, a flag set once, `while true`, what isn't known,
    // nor what an `assert` says.
    assert_eq!(
        settled,
        [
            "3:true:i < xs.len",
            "6:true:n > 0",
            "8:true:b >= 0",
            "9:true:i < n + 1",
        ]
    );
}

#[test]
fn casts_that_convert_nothing_are_needless() {
    let casts = needless_casts(
        "type Value = distinct u8;\n\
         fn take(n: u16) -> u16 = n;\n\
         fn main() -> i32 {\n\
             let byte: u8 = 200;\n\
             let total: u16 = 300;\n\
             let mut registers = [0 as Value; 4];\n\
             registers[1] = 3 as Value;\n\
             let wide: u16 = byte as u16;\n\
             let sum: u16 = byte as u16 + byte as u16;\n\
             let low: u8 = (total % 256) as u8;\n\
             let kept = byte as u16;\n\
             let wrapped: u8 = total as u8;\n\
             let index = 2 as u4;\n\
             let value = registers[index as usize];\n\
             take(byte as u16) as i32 + wide as i32 + sum as i32 + low as i32 + kept as i32 + wrapped as i32 + value as u8 as i32\n\
         }\n",
    );
    assert_eq!(
        casts,
        [
            "7: as Value",
            "8: as u16",
            "9: as u16",
            "9: as u16",
            "10: as u8",
            "14: as usize",
            "15: as u16",
            // Each widened to the `i32` the function gives anyway.
            "15: as i32",
            "15: as i32",
            "15: as i32",
            "15: as i32",
            "15: as i32",
            "15: as i32",
            "15: as i32",
        ]
    );
}

/// The hints an editor gets for calls that could be worked out while compiling.
fn could_be_const(source: &str) -> Vec<(String, Option<String>, String)> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(&file, source).unwrap();
    let analysis = analyze(&program_root(&file), &Options::default());
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    (analysis.warnings.iter())
        .filter_map(|w| match w {
            som_driver::Warning::CouldBeConst(c) => {
                Some((c.call.clone(), c.value.clone(), c.fix.clone()))
            }
            _ => None,
        })
        .collect()
}

const COUNT_PRIMES: &str = "fn count_primes(limit: i32) -> i32 {\n\
    let mut count = 0;\n\
    for n in 2..limit {\n\
        let mut prime = true;\n\
        for d in 2..n {\n\
            if n % d == 0 {\n\
                prime = false;\n\
                break;\n\
            }\n\
        }\n\
        if prime {\n\
            count = count + 1;\n\
        }\n\
    }\n\
    return count;\n\
}\n";

#[test]
fn a_call_that_does_work_with_known_arguments_is_hinted() {
    let hints = could_be_const(&format!(
        "{COUNT_PRIMES}fn main() -> i32 {{\n    let primes = count_primes(100);\n    return primes;\n}}\n"
    ));
    assert_eq!(
        hints,
        [(
            "count_primes(100)".to_string(),
            Some("25".to_string()),
            "@count_primes(100)".to_string()
        )]
    );
}

#[test]
fn a_local_set_once_to_a_number_is_written_in_the_fix() {
    let hints = could_be_const(&format!(
        "{COUNT_PRIMES}fn main() -> i32 {{\n    let n = 100;\n    return count_primes(n);\n}}\n"
    ));
    assert_eq!(
        hints,
        [(
            "count_primes(n)".to_string(),
            Some("25".to_string()),
            "@count_primes(100)".to_string()
        )]
    );
}

#[test]
fn calls_that_change_little_or_arent_known_are_not_hinted() {
    // Too little work; a local that changes; a parameter.
    let hints = could_be_const(&format!(
        "{COUNT_PRIMES}fn of(limit: i32) -> i32 = count_primes(limit);\n\
         fn main() -> i32 {{\n    let mut n = 100;\n    n = n + 1;\n    \
         return count_primes(5) + count_primes(n) + of(3);\n}}\n"
    ));
    assert_eq!(hints, []);
}

#[test]
fn a_call_in_a_test_is_not_hinted() {
    // A test checks what it calls as the program runs it: worked out while compiling, it would
    // check the interpreter instead.
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(
        &file,
        format!(
            "{COUNT_PRIMES}@test\nfn fifteen_below_fifty() {{\n    assert(count_primes(50) == 15, \"15\");\n}}\n\
             fn main() -> i32 = count_primes(100);\n"
        ),
    )
    .unwrap();
    let options = Options {
        test: true,
        ..Options::default()
    };
    let analysis = analyze(&program_root(&file), &options);
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    let hinted: Vec<String> = (analysis.warnings.iter())
        .filter_map(|w| match w {
            som_driver::Warning::CouldBeConst(c) => Some(c.call.clone()),
            _ => None,
        })
        .collect();
    assert!(
        !hinted.contains(&"count_primes(50)".to_string()),
        "{hinted:?}"
    );
}
#[test]
fn a_distinct_value_unwrapped_in_an_index_sum_is_needless() {
    let casts = needless_casts(
        "type RegistryAddress = distinct u4;\n\
         type MemoryAddress = distinct u12;\n\
         fn main() -> i32 {\n\
             let last = 15 as RegistryAddress;\n\
             let index_register = 0x200 as MemoryAddress;\n\
             let mut memory = [0 as u8; 4096];\n\
             let registers = [7 as u8; 16];\n\
             for i in 0..=last {\n\
                 memory[index_register as u12 + i as u12] = registers[i];\n\
             }\n\
             memory[0x200] as i32\n\
         }\n",
    );
    assert_eq!(casts, ["9: as u12"]);
}

/// The parentheses an editor shows faded, each group as written.
fn needless_parens(source: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(&file, source).unwrap();
    let analysis = analyze(&program_root(&file), &Options::default());
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    (analysis.warnings.iter())
        .filter_map(|w| match w {
            som_driver::Warning::NeedlessParens(group) => Some(group.get_text().to_string()),
            _ => None,
        })
        .collect()
}

#[test]
fn parentheses_that_change_nothing_are_needless() {
    let parens = needless_parens(
        "struct P { x: i32 }\n\
         fn main() -> i32 {\n\
             let a = 6;\n\
             let b = 7;\n\
             let byte: u8 = 3;\n\
             let p = P { x: 1 };\n\
             let sum = (a * b) + (a);\n\
             let kept = (a + b) * 2 - (a - b) - -(-a);\n\
             let shifted = (byte as u16) << 8 | (byte as u16);\n\
             let wrapped = (sum % 256) as u8;\n\
             let doubled = ((a));\n\
             if (a < b) { return (p.x); }\n\
             if (P { x: 1 }).x == 1 { return (5).abs(); }\n\
             if (a == b) == (b < a) { return 0; }\n\
             (sum + kept + shifted as i32 + wrapped as i32 + doubled)\n\
         }\n",
    );
    assert_eq!(
        parens,
        [
            "(a * b)",
            "(a)",
            "(byte as u16)",
            "(byte as u16)",
            "((a))",
            "(a)",
            "(a < b)",
            "(p.x)",
            "(sum + kept + shifted as i32 + wrapped as i32 + doubled)",
        ]
    );
}

/// The `;`s an editor shows faded, each as the line it's on.
fn needless_semicolons(source: &str) -> Vec<usize> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(&file, source).unwrap();
    let analysis = analyze(&program_root(&file), &Options::default());
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    (analysis.warnings.iter())
        .filter_map(|w| match w {
            som_driver::Warning::NeedlessSemicolon(at) => Some(at.start.line),
            _ => None,
        })
        .collect()
}

#[test]
fn semicolons_a_line_or_brace_ends_anyway_are_needless() {
    let semicolons = needless_semicolons(
        "fn main() -> i32 {\n\
             let a = 6;\n\
             let b = a\n\
                 + 1;\n\
             let c = a; let d = b;\n\
             if c > d { return 1; }\n\
             -c\n\
         }\n",
    );
    // Not the first on line 5: `let d` would read on as part of `let c`'s line.
    assert_eq!(semicolons, [2, 4, 5, 6]);
}

/// The `,`s between struct fields an editor shows faded, each as the line it's on.
fn needless_commas(source: &str) -> Vec<usize> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(&file, source).unwrap();
    let analysis = analyze(&program_root(&file), &Options::default());
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    (analysis.warnings.iter())
        .filter_map(|w| match w {
            som_driver::Warning::NeedlessComma(at) => Some(at.start.line),
            _ => None,
        })
        .collect()
}

#[test]
fn commas_a_line_or_closing_bracket_separates_items_without_are_needless() {
    let commas = needless_commas(
        "struct A {\n\
             x: i32,\n\
             y: i32\n\
             z: i32,\n\
         }\n\
         struct B { x: i32, y: i32, }\n\
         fn add(a: i32, b: i32,) -> i32 = a + b\n\
         fn main() -> i32 {\n\
             let a = A { x: 1, y: 2, z: 3 }\n\
             let b = B {\n\
                 x: 4,\n\
                 y: 5\n\
             }\n\
             let c = add(\n\
                 1,\n\
                 2,\n\
             )\n\
             let d = match c { 3 => 0, _ => 1, }\n\
             a.x + a.y + a.z + b.x + b.y + d - 15\n\
         }\n",
    );
    // Not the first on line 6, nor `add`'s first: what follows would read on as part of the
    // line's item before.
    assert_eq!(commas, [2, 4, 6, 7, 11, 15, 16, 18]);
}

/// The `Enum::`s an editor shows faded, as written.
fn needless_qualifiers(source: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(&file, source).unwrap();
    let analysis = analyze(&program_root(&file), &Options::default());
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    (analysis.warnings.iter())
        .filter_map(|w| match w {
            som_driver::Warning::NeedlessQualifier(at) => Some(at.get_text().to_string()),
            _ => None,
        })
        .collect()
}

#[test]
fn an_enum_named_where_its_variant_alone_would_do_is_needless() {
    let qualifiers = needless_qualifiers(
        "enum Shape { Circle(r: i32), Square(side: i32), Empty }\n\
         enum Light { Red, Green }\n\
         enum Paint { Red, Blue }\n\
         struct Square { side: i32 }\n\
         fn area(s: Shape) -> i32 = match s {\n\
             Shape::Circle(r) => r * r * 3,\n\
             Shape::Square { side } => side * side,\n\
             Shape::Empty => 0,\n\
         }\n\
         fn main() -> i32 {\n\
             let Empty = 1\n\
             let a = area(Shape::Circle(2))\n\
             let b = Shape::Empty\n\
             let red = Light::Red\n\
             let blue = Paint::Blue\n\
             a + Empty\n\
         }\n",
    );
    // Not `Shape::Square { side }`: `Square { side }` would be the struct. Not `Shape::Empty`
    // in `main`, where `Empty` is a local, nor `Light::Red`, which `Paint` has too.
    assert_eq!(qualifiers, ["Shape::", "Shape::", "Shape::", "Paint::"]);
}

#[test]
fn a_type_named_in_its_own_impl_block_could_be_self() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    let source = "struct Http { n: i32 }\n\
         impl Http {\n\
             fn new() -> Http { Http { n: 1 } }\n\
             fn size() -> usize = som::mem::size_of<Self>()\n\
         }\n\
         @attribute(Struct)\n\
         pub struct Marked {}\n\
         enum Shape { Circle(r: i32), Empty }\n\
         impl Shape { fn empty() -> Shape = Shape::Empty }\n\
         struct Held<T = i32> { it: T }\n\
         impl Held { fn same(self) -> Held<T> = self\n fn one() -> Held = Held { it: 1 } }\n\
         fn main() -> i32 { let _s = Shape::empty(); Http::new().n + Http::size() as i32 }\n";
    std::fs::write(&file, source).unwrap();
    let analysis = analyze(&program_root(&file), &Options::default());
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    let found: Vec<String> = (analysis.warnings.iter())
        .filter_map(|w| match w {
            som_driver::Warning::CouldBeSelf(at) => Some(at.get_text().to_string()),
            _ => None,
        })
        .collect();
    // Not `Shape::Empty`, of which `Empty` alone is said to do, nor `Held`, which is `Held<i32>`.
    assert_eq!(found, ["Http", "Http", "Shape", "Held<T>"]);
    assert_eq!(needless_qualifiers(source), ["Shape::"]);
}

#[test]
fn an_impls_parameters_that_are_its_structs_are_needless() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    let source = "use held\n\
         impl<T> held::Held<T> { pub fn get(&self) -> i32 = 1 }\n\
         trait Twice { pub fn twice(&self) -> i32 }\n\
         impl<T is Copy> Twice for held::Held<T> { fn twice(&self) -> i32 = 4 }\n\
         impl held::Held { pub fn two(&self) -> i32 = 2 }\n\
         fn main() -> i32 { let h = held::Held { it: 1 }; h.get() + h.two() + h.twice() }\n";
    std::fs::write(&file, source).unwrap();
    std::fs::create_dir(dir.path().join("held")).unwrap();
    std::fs::write(dir.path().join("held/held.som"), "pub struct Held<T> { pub it: T }\n").unwrap();
    let analysis = analyze(&program_root(&file), &Options::default());
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    let found: Vec<(Vec<String>, String)> = (analysis.warnings.iter())
        .filter_map(|w| match w {
            som_driver::Warning::NeedlessImplParams(p) => {
                let faded = w.faded().iter().map(|s| s.get_text().to_string()).collect();
                Some((faded, p.shorter.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(found, [
        (vec!["<T>".to_string(), "<T>".to_string()], " held::Held".to_string()),
        (Vec::new(), " Twice for held::Held where T is Copy".to_string()),
    ]);
}

/// What's faded as doing nothing, each as its kind and the text faded.
fn unused(files: &[(&str, &str)]) -> Vec<(String, String)> {
    let dir = tempfile::tempdir().unwrap();
    for (name, source) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    let analysis = analyze(
        &program_root(&dir.path().join("main.som")),
        &Options::default(),
    );
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    (analysis.warnings.iter())
        .filter_map(|w| match w {
            som_driver::Warning::Unused(u) => {
                Some((format!("{:?}", u.kind), u.faded[0].get_text().to_string()))
            }
            som_driver::Warning::NeedlessModule(at) | som_driver::Warning::NeedlessQualifier(at) => {
                Some((w.kind(), at.get_text().to_string()))
            }
            _ => None,
        })
        .collect()
}

fn kinds(found: &[(String, String)], kind: &str) -> Vec<String> {
    (found.iter())
        .filter(|(k, _)| k == kind)
        .map(|(_, text)| text.clone())
        .collect()
}

#[test]
fn variables_nothing_reads_and_muts_nothing_needs_are_unused() {
    let found = unused(&[(
        "main.som",
        "enum Shape { Circle(r: i32), Square { side: i32 } }\n\
         fn area(s: Shape, scale: i32, _ignored: i32) -> i32 = match s {\n\
             Circle(r) => 3,\n\
             Square { side } => side * side,\n\
         }\n\
         fn main() -> i32 {\n\
             let mut total = 0\n\
             let mut kept = 1\n\
             let spare = 2\n\
             for i in 0..3 { total += 1 }\n\
             for outer in 0..2 { for j in 0..2 { break outer } }\n\
             let mut xs = [1, 2]\n\
             xs[0] = kept\n\
             total + area(Shape::Square { side: 2 }, 1, 0) + xs[0]\n\
         }\n",
    )]);
    // Not `_ignored`, nor `outer`, the target of a `break`.
    assert_eq!(
        kinds(&found, "UnusedVariable"),
        ["scale", "r", "spare", "i", "j"]
    );
    // `kept` is only read; `total` and `xs` are changed.
    assert_eq!(kinds(&found, "NeedlessMut"), ["mut "]);
}

#[test]
fn private_items_nothing_names_are_unused() {
    let found = unused(&[(
        "main.som",
        "struct Point { x: i32 }\n\
         struct Unseen { y: i32 }\n\
         enum Dir { Up, Down, Left }\n\
         impl Dir { @const COUNT = 2 }\n\
         enum Only { A, B }\n\
         impl Point { fn new() -> Point = Point { x: 1 }\n fn spare(&self) -> i32 = 0 }\n\
         @const USED = 1\n\
         @const SPARE = 2\n\
         fn helper() -> i32 = 1\n\
         pub fn api() -> i32 = 2\n\
         fn main() -> i32 {\n\
             let d = Dir::Up\n\
             let o = Only::A\n\
             let p = Point::new()\n\
             let a = match o { A => 0, B => 1 }\n\
             let b = match d { Up => 0, _ => 1 }\n\
             a + b + Dir::COUNT + USED + p.x\n\
         }\n",
    )]);
    let items: Vec<(String, String)> = (found.into_iter())
        .filter(|(k, _)| k.starts_with("Unused") && k != "UnusedVariable")
        .collect();
    let expected = [
        ("UnusedStruct", "Unseen"),
        ("UnusedVariant", "Down"),
        ("UnusedVariant", "Left"),
        ("UnusedMethod", "spare"),
        ("UnusedConstant", "SPARE"),
        ("UnusedFunction", "helper"),
    ];
    let expected: Vec<(String, String)> = (expected.iter())
        .map(|(k, t)| (k.to_string(), t.to_string()))
        .collect();
    // `Dir` is named only through its constant and variants, `Point` through `new`. `B` is
    // matched, not made, which counts. Not `api`: it's `pub`.
    assert_eq!(items, expected);
}

#[test]
fn a_variant_with_a_value_nothing_names_is_unused() {
    let found = unused(&[(
        "main.som",
        "enum Header: string { Accept = \"accept\", Host = \"host\" }\n\
         fn main() -> i32 = (Header::Host as string).len as i32\n",
    )]);
    assert_eq!(kinds(&found, "UnusedVariant"), ["Accept"]);
}

#[test]
fn a_use_nothing_is_named_through_is_unused() {
    let found = unused(&[
        (
            "main.som",
            "use som::io\nuse som::shader\nuse shapes\nfn main() { io::println(\"{shapes::area()}\") }\n",
        ),
        ("shapes/lib.som", "pub fn area() -> i32 = 1\n"),
    ]);
    assert_eq!(kinds(&found, "UnusedImport"), ["use som::shader"]);
}

#[test]
fn a_module_named_where_the_name_alone_would_do_is_needless() {
    let main = ("main.som", "use shapes\nfn main() -> i32 = shapes::two(1) + shapes::Kind::A.n()\n");
    let one = (
        "shapes/one.som",
        "mod fn helper() -> i32 = 1\n\
         mod @const LIMIT: i32 = 3\n\
         pub enum Kind { A, B }\n\
         impl Kind { pub fn n(&self) -> i32 = match self { A => 1, B => 2 } }\n",
    );
    let found = unused(&[
        main,
        one,
        (
            "shapes/two.som",
            "pub fn two(LIMIT: i32) -> i32 {\n\
                 let k: shapes::Kind = shapes::Kind::B\n\
                 shapes::helper() + shapes::LIMIT + LIMIT + k.n()\n\
             }\n",
        ),
    ]);
    // `shapes::Kind`, a type; `shapes::Kind::` before a variant goes whole. Not the functions and
    // constants, which are another file's.
    assert_eq!(kinds(&found, "NeedlessModule"), ["shapes::"]);
    assert_eq!(kinds(&found, "NeedlessQualifier"), ["shapes::Kind::", "shapes::Kind::"]);
}

#[test]
fn a_module_is_needless_before_a_type_and_not_before_a_function() {
    let found = unused(&[
        (
            "main.som",
            "use som::io\nuse som::c\nuse shapes\n\
             fn area() -> i32 = 2\n\
             fn main() -> i32 {\n\
                 let _f: io::File? = none\n\
                 io::println(\"{area()}\")\n\
                 som::mem::size_of<i32>() as i32 + shapes::area() + c::abs(-1) + shapes::Kind::A.n()\n\
             }\n",
        ),
        ("shapes/lib.som", "pub fn area() -> i32 = 1\npub enum Kind { A }\nimpl Kind { pub fn n(&self) -> i32 = 1 }\n"),
    ]);
    // Another module's functions are always written with it; its types needn't be.
    assert_eq!(kinds(&found, "NeedlessModule"), ["io::"]);
    assert_eq!(kinds(&found, "UnusedImport"), Vec::<String>::new());
}

#[test]
fn a_module_used_whole_is_needless_before_a_function() {
    let used = |main: &str| unused(&[("main.som", main)]);
    let found = used("use som::io::*\nfn main() { io::println(\"a\"); println(\"b\") }\n");
    assert_eq!(kinds(&found, "NeedlessModule"), ["io::"]);
    assert_eq!(kinds(&found, "UnusedImport"), Vec::<String>::new());
    let found = used("use som::io::*\nfn main() {}\n");
    assert_eq!(kinds(&found, "UnusedImport"), ["use som::io::*"]);
}

#[test]
fn code_after_a_jump_an_else_after_one_and_true_comparisons_are_needless() {
    let found = unused(&[(
        "main.som",
        "fn sign(n: i32, done: bool, maybe: bool?) -> i32 {\n\
             let mut t = n\n\
             if done == true { return 0 } else { t += 1 }\n\
             if maybe == true { return 2 }\n\
             if n < 0 {\n\
                 return -1\n\
             } else if n == 0 {\n\
                 return 0\n\
             }\n\
             return t\n\
             n + 1\n\
         }\n\
         fn main() -> i32 = sign(1, false, none)\n",
    )]);
    // Not `maybe == true`: of a `bool?`, it says it holds `true`.
    assert_eq!(kinds(&found, "NeedlessComparison"), [" == true"]);
    assert_eq!(kinds(&found, "NeedlessElse"), ["else {", "else"]);
    assert_eq!(kinds(&found, "Unreachable"), ["n + 1"]);
}

#[test]
fn an_else_in_a_chain_is_needed_unless_every_branch_before_it_leaves() {
    let found = unused(&[(
        "main.som",
        "fn kind(b: i32) -> i32 {\n\
             let mut n = 0\n\
             loop {\n\
                 if b == 1 {\n\
                     n += 1\n\
                 } else if b == 2 {\n\
                     break\n\
                 } else {\n\
                     return -1\n\
                 }\n\
                 if b == 3 {\n\
                     return 3\n\
                 } else if b == 4 {\n\
                     return 4\n\
                 } else {\n\
                     n += 2\n\
                 }\n\
             }\n\
             n\n\
         }\n\
         fn main() -> i32 = kind(2)\n",
    )]);
    // Not the first chain's: `return -1` after it would run after `n += 1` too.
    assert_eq!(kinds(&found, "NeedlessElse"), ["else", "else {"]);
}

#[test]
fn a_cast_that_chooses_among_overloads_is_needed() {
    let casts = needless_casts(
        "struct Sum { total: u64 }\n\
         impl Sum {\n\
             fn add(&mut self, byte: u8) { .total += byte as u64 }\n\
             fn add(&mut self, n: u64) { .total += n * 2 }\n\
         }\n\
         fn main() -> i32 {\n\
             let mut sum = Sum { total: 0 }\n\
             let n: u8 = 3\n\
             sum.add(n as u64)\n\
             sum.total as i32\n\
         }\n",
    );
    assert!(!casts.contains(&"9:n as u64".to_string()), "{casts:?}");
}

#[test]
fn an_enums_values_name_no_variant() {
    let qualifiers = needless_qualifiers(
        "enum Header: string {\n\
             Accept = \"accept\"\n\
             Host = \"host\"\n\
         }\n\
         fn main() -> i32 = (Header::Host as string).len as i32\n",
    );
    assert_eq!(qualifiers, ["Header::"]);
}

#[test]
fn outcomes_variants_keep_their_qualifier() {
    // Matching a `T!`, a bare `Ok(n)` would be matched against the `i32` it holds.
    let qualifiers = needless_qualifiers(
        "fn exit(outcome: Outcome<i32>) -> i32 = match outcome {\n\
             Outcome::Ok(n) => n,\n\
             Outcome::Failed(_) => 1,\n\
         }\n\
         fn main() -> i32 = exit(Outcome::Ok(3))\n",
    );
    assert!(qualifiers.is_empty(), "{qualifiers:?}");
}

#[test]
fn parentheses_kept_where_what_is_either_side_would_run_together() {
    let parens = needless_parens(
        "struct Row { len: i32 }\n\
         impl Row {\n\
             fn last(&self) -> i32 {\n\
                 let mut k = 0\n\
                 for i in 0..(.len - 1) { k = i }\n\
                 k\n\
             }\n\
         }\n\
         fn main() -> i32 = Row { len: 3 }.last()\n",
    );
    // `0...len - 1` would read as `...`.
    assert!(parens.is_empty(), "{parens:?}");
}

#[test]
fn an_else_that_decides_what_code_exists_is_needed() {
    let found = unused(&[(
        "main.som",
        "fn pick() -> i32 {\n\
             @if GPU {\n\
                 return 1\n\
             } else {\n\
                 return 2\n\
             }\n\
         }\n\
         fn main() -> i32 = pick() - 2\n",
    )]);
    assert_eq!(kinds(&found, "NeedlessElse"), Vec::<String>::new());
}

#[test]
fn the_name_an_at_for_gives_each_variant_is_not_unused() {
    let found = unused(&[(
        "main.som",
        "enum Kind { Red, Green }\n\
         fn named<T is enum>(k: T) -> usize = match k { @for v in T { v => @name(v).len, } }\n\
         fn main() -> i32 = named(Kind::Green) as i32 - 5\n",
    )]);
    assert_eq!(kinds(&found, "UnusedVariable"), Vec::<String>::new());
}

#[test]
fn a_comma_after_a_first_field_named_alone_is_needless() {
    let commas = needless_commas(
        "struct P { a: i32, b: i32 }\n\
         fn main() -> i32 {\n\
             let a = 1\n\
             let p = P {\n\
                 a,\n\
                 b: 2,\n\
             }\n\
             p.a + p.b - 3\n\
         }\n",
    );
    // `P {\n a\n b: 2 }` is a struct literal: the new line separates the fields.
    assert_eq!(commas, [5, 6]);
}

#[test]
fn a_cast_whose_value_has_no_type_yet_is_needed() {
    let casts = needless_casts(
        "fn main() -> i32 {\n\
             let made = [10, 20, 30]\n\
             let mut total = 0\n\
             for i in 0..3 {\n\
                 total += made[i as usize] + i\n\
             }\n\
             total - 63\n\
         }\n",
    );
    // Without it `i` would be a `usize`, and `+ i` an `i32` and a `usize`.
    assert_eq!(casts, Vec::<String>::new());
}

#[test]
fn a_parameter_named_by_a_contract_or_a_part_is_not_unused() {
    let found = unused(&[(
        "main.som",
        "@contract kernel(i) => i < count, \"one of the runs\"\n\
         fn each<F is fn(usize)>(count: usize, kernel: F) {}\n\
         fn open(path: string, scale: f32) -> usize = path.len\n\
         fn main() -> i32 {\n\
             each(3, (_i) => {})\n\
             let s: open::scale = 1.5\n\
             open(\"x\", s) as i32 - 1\n\
         }\n",
    )]);
    assert_eq!(kinds(&found, "UnusedVariable"), Vec::<String>::new());
}

#[test]
fn a_semicolon_that_throws_a_blocks_last_value_away_is_needed() {
    let semicolons = needless_semicolons(
        "fn twice(n: i32) -> i32 = n * 2\n\
         fn each(f: fn(i32)) { f(1) }\n\
         fn main() -> i32 {\n\
             each((i) => { twice(i); })\n\
             each((i) => { let mut m = i; m += 1; })\n\
             0\n\
         }\n",
    );
    // Not after `twice(i)`: the closure would give its `i32`.
    assert_eq!(semicolons, [5]);
}

#[test]
fn removing_unreachable_code_takes_its_semicolon_too() {
    let source = "fn pick(first: bool) -> i32 {\n\
                      if first {\n\
                          return 1\n\
                      } else {\n\
                          return 2\n\
                      }\n\
                      @impossible;\n\
                  }\n\
                  fn main() -> i32 = pick(false) - 2\n";
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(&file, source).unwrap();
    let analysis = analyze(&program_root(&file), &Options::default());
    let fix = (analysis.warnings.iter())
        .find(|w| w.kind() == "Unreachable")
        .and_then(|w| w.to_diagnostic().fixes.into_iter().next())
        .expect("a fix");
    let mut text = source.to_string();
    for (span, with) in fix.edits.into_iter().rev() {
        text.replace_range(span.start_offset..span.start_offset + span.length, &with);
    }
    assert!(!text.contains(';'), "{text}");
    std::fs::write(&file, &text).unwrap();
    let again = analyze(&program_root(&file), &Options::default());
    assert!(again.errors.is_empty(), "{text}\n{:?}", again.errors);
}

#[test]
fn a_use_that_alone_brings_a_module_in_is_not_unused() {
    // Nothing is named through `use checks`, but without it the module and its tests aren't
    // part of the program.
    let found = unused(&[
        (
            "main.som",
            "use som::io\nuse checks\nfn main() { io::println(\"{area()}\") }\n",
        ),
        (
            "parts.som",
            "use shapes\npub fn area() -> i32 = shapes::area()\n",
        ),
        (
            "checks/lib.som",
            "@test\nfn one_is_one() { assert(1 == 1, \"one\") }\n",
        ),
        ("shapes/lib.som", "pub fn area() -> i32 = 1\n"),
    ]);
    assert_eq!(kinds(&found, "UnusedImport"), Vec::<String>::new());
}

/// `source` with the fix of each condition that's always true applied.
fn without_redundant_conditions(source: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(&file, source).unwrap();
    let analysis = analyze(&program_root(&file), &Options::default());
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    let mut edits: Vec<(usize, usize, String)> = (analysis.warnings.iter())
        .filter_map(|w| match w {
            som_driver::Warning::SettledCondition(s) if s.truth => w.to_diagnostic().fixes.into_iter().next(),
            _ => None,
        })
        .flat_map(|fix| fix.edits)
        .map(|(span, text)| (span.start_offset, span.start_offset + span.length, text))
        .collect();
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut out = source.to_string();
    for (from, to, text) in edits {
        out.replace_range(from..to, &text);
    }
    out
}

#[test]
fn a_redundant_condition_is_removed_with_what_it_guards_kept() {
    let source = "\
fn unwrapped(n: i32) -> i32 {
    let mut t = n
    let b = 1
    if b != 0 {
        t += 1
        t *= 2
    }
    t
}

fn with_else(n: i32) -> i32 {
    let mut t = n
    let b = 1
    if b != 0 {
        t += 1
    } else {
        t -= 1
    }
    t
}

fn one_line(n: i32) -> i32 {
    let mut t = n
    let b = 1
    if b > 0 { t += 5 }
    t
}

fn declares(n: i32) -> i32 {
    let a = 0
    let b = 1 - a
    if b != 0 {
        let a = 1 / b
    }
    n + a
}

fn main() -> i32 = unwrapped(1) + with_else(2) + one_line(3) + declares(4)
";
    let expected = "\
fn unwrapped(n: i32) -> i32 {
    let mut t = n
    let b = 1
    t += 1
    t *= 2
    t
}

fn with_else(n: i32) -> i32 {
    let mut t = n
    let b = 1
    t += 1
    t
}

fn one_line(n: i32) -> i32 {
    let mut t = n
    let b = 1
    t += 5
    t
}

fn declares(n: i32) -> i32 {
    let a = 0
    let b = 1 - a
    {
        let a = 1 / b
    }
    n + a
}

fn main() -> i32 = unwrapped(1) + with_else(2) + one_line(3) + declares(4)
";
    assert_eq!(without_redundant_conditions(source), expected);
}

#[test]
fn a_value_stored_and_overwritten_before_it_is_read_is_dead() {
    let source = "\
fn plain(n: i32) -> i32 {
    let mut t = 0
    t = n + 1
    t = n * 2
    t
}

fn started(n: i32) -> i32 {
    let mut t = 0
    t = n * 2
    t
}

fn read_between(n: i32) -> i32 {
    let mut t = 0
    t = n
    let u = t + 1
    t = u
    t
}

fn leaves_between(n: i32) -> i32 {
    let mut t = 1
    for i in 0..n {
        t = i
        if i > 3 { break }
        t = 5
    }
    t
}

fn reads_itself(n: i32) -> i32 {
    let mut t = n
    t = t + 1
    t = 2
    t
}

fn noisy() -> i32 = 4

fn impure(n: i32) -> i32 {
    let mut t = n
    t = noisy()
    t = 3
    t
}

fn main() -> i32 = plain(1) + started(2) + read_between(3) + leaves_between(4) + reads_itself(5) + impure(6)
";
    let found = unused(&[("main.som", source)]);
    assert_eq!(
        kinds(&found, "DeadStore"),
        ["t = n + 1", "t = t + 1", "t = noisy()"]
    );
    assert_eq!(kinds(&found, "DeadStart"), ["0", "0", "0", "n"]);
}
