//! What a `@draft` leaves to be checked as the program runs, as an editor marks it.

use som_driver::{Options, Warning, analyze, program_root};

const SOURCE: &str = "@require n > 0
fn below(n: i32) -> i32 = n - 1

@draft
fn loose(xs: &List<i32>, row: [i32; 3], i: usize, j: usize, n: i32) -> i32 {
    let small: u8 = n
    if i < 3 { return row[i] }
    xs[i] + row[j] / n + below(n)
}

fn main() -> i32 = loose(&[1], [1, 2, 3], 0, 0, 1)
";

fn marked(source: &str, strict: bool) -> (Vec<String>, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(&file, source).unwrap();
    let options = Options { strict, ..Options::default() };
    let analysis = analyze(&program_root(&file), &options);
    let marks = (analysis.warnings.iter())
        .filter_map(|w| match w {
            Warning::Drafted(d) => {
                let hint = matches!(w.to_diagnostic().severity, som_base::Severity::Hint);
                assert!(hint, "{w:?}");
                Some(format!("{}:{}: {}", d.at.start.line, d.at.get_text(), d.why.plain()))
            }
            _ => None,
        })
        .collect();
    (marks, analysis.errors.iter().map(|e| e.to_diagnostic().message.plain()).collect())
}

#[test]
fn each_check_is_marked_where_it_is() {
    let source = SOURCE.replace("&[1]", "&list").replace("i32 = loose", "i32 { let list: List<i32> = [1]\n    loose");
    let source = source.trim_end().to_string() + "\n}\n";
    let (marks, errors) = marked(&source, false);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        marks,
        [
            "6:n: it isn't known to fit in `u8`",
            "8:i: it isn't known to be inside",
            "8:j: it isn't known to be inside",
            "8:n: it isn't known not to be 0",
            "8:below: it requires `n > 0`, which isn't known to hold",
        ]
    );
    // Proven instead, each is an error and none is marked.
    let (marks, errors) = marked(&source, true);
    assert_eq!((marks.len(), errors.len()), (0, 5));
}
