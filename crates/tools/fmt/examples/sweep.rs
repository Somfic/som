//! Lays out every `.som` under the given folders without writing anything: how many were
//! laid out, how many kept their lines and why, and which couldn't be.
//! `cargo run -p som_fmt --example sweep -- std libs example tests`

fn main() {
    let options = som_fmt::Options::default();
    let (mut laid, mut kept, mut failed, mut unparsed, mut changed) = (0, 0, 0, 0, 0);
    let mut files = Vec::new();
    for root in std::env::args().skip(1) {
        walk(std::path::Path::new(&root), &mut files);
    }
    for path in files {
        let Ok(source) = std::fs::read_to_string(&path) else { continue };
        match som_fmt::format_report(&source, &options) {
            Ok(f) => {
                changed += usize::from(f.text != source);
                match f.lines_kept {
                    Some(why) => {
                        kept += 1;
                        println!("kept   {}: {why}", path.display());
                    }
                    None => laid += 1,
                }
            }
            Err(som_fmt::Error::Parse { .. }) => unparsed += 1,
            Err(e) => {
                failed += 1;
                println!("FAILED {}: {e}", path.display());
            }
        }
    }
    println!("{laid} laid out, {kept} kept their lines, {failed} failed, {unparsed} don't parse; {changed} would change");
}

fn walk(path: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
    if path.is_dir() {
        let Ok(entries) = std::fs::read_dir(path) else { return };
        let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for entry in entries {
            if entry.file_name().is_some_and(|n| n == ".build" || n == "target") {
                continue;
            }
            walk(&entry, files);
        }
    } else if path.extension().is_some_and(|e| e == "som") {
        files.push(path.to_path_buf());
    }
}
