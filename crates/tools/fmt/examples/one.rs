//! Prints one file laid out: `cargo run -p som_fmt --example one -- path.som`. With `--way
//! lines` or `--way layout`, that way's text, and why it wasn't kept; with `--diff`, how its
//! syntax tree differs from the file's.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.iter().find(|a| a.ends_with(".som")).expect("a file");
    let source = std::fs::read_to_string(path).expect("readable");
    let options = som_fmt::Options::default();
    let way = args.iter().position(|a| a == "--way").map(|i| args[i + 1].clone());
    let Some(way) = way else {
        match som_fmt::format_report(&source, &options) {
            Ok(f) => {
                print!("{}", f.text);
                if let Some(why) = f.lines_kept {
                    eprintln!("(lines kept: {why})");
                }
            }
            Err(e) => eprintln!("{e}"),
        }
        return;
    };
    for (name, text, why) in som_fmt::attempts(&source, &options) {
        if name != way {
            continue;
        }
        let Some(text) = text else {
            eprintln!("{name}: can't be laid out");
            continue;
        };
        if args.iter().any(|a| a == "--diff") {
            let (before, after) = (som_fmt::dump(&source), som_fmt::dump(&text));
            let dir = std::env::temp_dir();
            std::fs::write(dir.join("som_fmt_before.txt"), before).unwrap();
            std::fs::write(dir.join("som_fmt_after.txt"), after).unwrap();
            let _ = std::process::Command::new("diff")
                .args([dir.join("som_fmt_before.txt"), dir.join("som_fmt_after.txt")])
                .status();
        } else {
            print!("{text}");
        }
        eprintln!("{name}: {}", why.unwrap_or_else(|| "kept".into()));
    }
}
