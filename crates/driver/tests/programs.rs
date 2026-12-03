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
        format!("{}", analysis.errors[0].to_diagnostic()).contains("unknown built-in"),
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
