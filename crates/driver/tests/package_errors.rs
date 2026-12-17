//! What's wrong in a `@package.som` is an error where it's written, as the editor shows it: the
//! value that's wrong is underlined, for a repository that isn't there or a file that isn't.

use som_driver::{Options, analyze};
use std::path::PathBuf;

/// What analyzing the `@package.som` with `text` says: each error's kind, the text it underlines
/// and what it says of it.
fn problems(text: &str) -> Vec<(String, String, String)> {
    let dir = tempfile::tempdir().unwrap();
    let file: PathBuf = dir.path().join("@package.som");
    std::fs::write(&file, text).unwrap();
    // What it says it has, as it has it.
    std::fs::write(dir.path().join("glue.c"), "int x;\n").unwrap();
    let analysis = analyze(&file, &Options::default());
    let mut found = Vec::new();
    for error in &analysis.errors {
        let diagnostic = error.to_diagnostic();
        for label in &diagnostic.labels {
            found.push((
                error.kind(),
                label.span.get_text().to_string(),
                format!("{}: {}", diagnostic.message, label.message),
            ));
        }
        if diagnostic.labels.is_empty() {
            found.push((error.kind(), String::new(), diagnostic.message.to_string()));
        }
    }
    found
}

#[test]
fn a_manifest_that_is_right_has_no_errors() {
    assert_eq!(problems("Package { name: \"x\" }\n"), []);
}

#[test]
fn a_repository_said_without_its_owner_is_underlined_where_it_is_written() {
    let found = problems(
        "Package {\n    name: \"x\"\n    uses: [Dependency::Extern {\n        url: \"github.com/nothingsstb\"\n        at: \"v1\"\n    }]\n}\n",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    let (kind, underlined, message) = &found[0];
    assert_eq!(kind, "BadDependency");
    assert_eq!(underlined, "\"github.com/nothingsstb\"");
    assert!(
        message.starts_with("cannot find repository `github.com/nothingsstb`"),
        "{message}"
    );
    assert!(message.contains("host/owner/repo"), "{message}");
}

#[test]
fn a_package_s_git_dependency_is_checked_the_same_way() {
    let found =
        problems("Package {\n    name: \"x\"\n    uses: [git(\"github.com/justme\", \"v1\")]\n}\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].0.as_str(), found[0].1.as_str()),
        ("BadDependency", "\"github.com/justme\"")
    );
}

#[test]
fn nothing_said_of_which_tag_is_underlined_at_it() {
    let found =
        problems("Package {\n    name: \"x\"\n    uses: [git(\"github.com/me/libs\", \"\")]\n}\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "\"\"");
    assert!(found[0].2.contains("no tag, branch or commit"), "{found:?}");
}

#[test]
fn a_folder_that_isnt_there_is_underlined() {
    let found = problems("Package {\n    name: \"x\"\n    uses: [local(\"../nowhere\")]\n}\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].0.as_str(), found[0].1.as_str()),
        ("BadDependency", "\"../nowhere\"")
    );
}

#[test]
fn a_repository_that_cant_be_reached_and_a_file_that_isnt_there_are_each_underlined() {
    // `.invalid` is never a host, so this needs no network to say so.
    let found = problems(
        "Package {\n    name: \"x\"\n    uses: [Dependency::Extern {\n        url: \"example.invalid/me/libs\"\n        at: \"v1\"\n        glue: [\"glue.c\", \"missing.c\"]\n    }]\n}\n",
    );
    let at = |text: &str| found.iter().find(|(_, underlined, _)| underlined == text);
    let url = at("\"example.invalid/me/libs\"").unwrap_or_else(|| panic!("{found:?}"));
    assert!(
        url.2.starts_with("cannot reach `example.invalid/me/libs`"),
        "{found:?}"
    );
    let glue = at("\"missing.c\"").unwrap_or_else(|| panic!("{found:?}"));
    assert!(
        glue.2.starts_with("cannot find file `missing.c`"),
        "{found:?}"
    );
    // The one that's there isn't.
    assert!(at("\"glue.c\"").is_none(), "{found:?}");
}

/// Asks GitHub, so it's run on purpose: `cargo test -- --ignored`.
#[test]
#[ignore = "needs the network"]
fn a_tag_that_isnt_there_is_underlined_with_the_one_that_is_close() {
    let found = problems(
        "Package {\n    name: \"x\"\n    uses: [git(\"github.com/nothings/stb\", \"mastre\")]\n}\n",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "\"mastre\"");
    assert!(found[0].2.contains("did you mean `master`?"), "{found:?}");
}

#[test]
#[ignore = "needs the network"]
fn a_repository_that_isnt_there_is_underlined_at_its_url() {
    let found = problems(
        "Package {\n    name: \"x\"\n    uses: [git(\"github.com/nothings/stbxx\", \"master\")]\n}\n",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "\"github.com/nothings/stbxx\"");
    assert!(
        found[0]
            .2
            .starts_with("cannot find repository `github.com/nothings/stbxx`"),
        "{found:?}"
    );
}

/// The repository's own manifests say what's there: each one `packages/` and `example/` have.
#[test]
#[ignore = "needs the network"]
fn the_repositorys_own_manifests_have_no_errors() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut wrong = Vec::new();
    for folder in ["packages", "example"] {
        let Ok(entries) = std::fs::read_dir(root.join(folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            let file = entry.path().join("@package.som");
            if !file.is_file() {
                continue;
            }
            for error in analyze(&file, &Options::default()).errors {
                wrong.push(format!("{}: {}", file.display(), som_term_free(&error)));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// An error as one line, without the terminal's colours.
fn som_term_free(error: &som_driver::Error) -> String {
    let diagnostic = error.to_diagnostic();
    let labels: Vec<String> = diagnostic
        .labels
        .iter()
        .map(|l| format!("{} {}", l.span.get_text(), l.message))
        .collect();
    format!("{} {}", diagnostic.message, labels.join("; "))
}
