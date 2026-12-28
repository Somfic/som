//! Where a task given a reference is marked: at what's a reference, not at the whole call.

use som_driver::{Options, analyze, program_root};

/// The line and text each error in `source`, a program's `main.som`, is marked at.
fn marked(source: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(&file, source).unwrap();
    let analysis = analyze(&program_root(&file), &Options::default());
    (analysis.errors.iter())
        .flat_map(|error| error.to_diagnostic().labels)
        .map(|label| format!("{}: {}", label.span.start.line, label.span.get_text()))
        .collect()
}

#[test]
fn a_task_is_marked_at_each_reference_it_takes() {
    let source = "struct Ground { height: i32 }\n\
         impl Ground {\n\
         \x20   @task\n\
         \x20   fn alone(&self) {}\n\
         \x20   @task\n\
         \x20   fn at(&self, x: i32, by: &i32) -> i32 = .height + x + *by\n\
         }\n\
         fn sum(x: i32, all: &List<i32>) -> i32 = x + all.len as i32\n\
         fn main() {\n\
         \x20   let all: List<i32> = [1, 2]\n\
         \x20   let _job = @task sum(1, &all)\n\
         }\n";
    assert_eq!(marked(source), ["4: &self", "6: &self", "6: by", "11: &all"]);
}
