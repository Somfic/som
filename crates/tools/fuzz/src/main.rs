//! Writes random som programs and holds the prover to what it says.
//!
//! The prover accepts a program only if it showed that every index is inside, every `@require`
//! holds, every plain `+ - *` fits and no divisor is 0. So a program it accepts must never be
//! stopped by one of those. Each program is written, checked, and, if the prover accepted it,
//! run with `--check-proofs`, which stops where something the prover showed doesn't hold.
//! Whatever it says, or a crash, is a bug in the prover or in what it was told about the
//! language. Running the same program without the optimizer must give the same output too.
//!
//! ```sh
//! fuzz                      # 200 programs from seed 0
//! fuzz --count 5000 --jobs 8
//! fuzz --gen 17             # print the program of seed 17
//! ```

mod write;
mod rng;

use std::collections::BTreeMap;
use std::io::Read;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Options {
    som: PathBuf,
    out: PathBuf,
    start: u64,
    count: u64,
    jobs: usize,
    timeout: Duration,
}

fn main() {
    let mut options = Options {
        som: PathBuf::from("target/debug/som"),
        out: PathBuf::from("fuzz-out"),
        start: 0,
        count: 200,
        jobs: 2,
        timeout: Duration::from_secs(30),
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = |what: &str| args.next().unwrap_or_else(|| usage(what));
        match arg.as_str() {
            "--gen" => {
                let seed = value("--gen needs a seed").parse().unwrap_or_else(|_| usage("seed"));
                print!("{}", write::program(seed));
                return;
            }
            "--som" => options.som = PathBuf::from(value("--som needs a path")),
            "--out" => options.out = PathBuf::from(value("--out needs a folder")),
            "--start" => options.start = value("--start").parse().unwrap_or_else(|_| usage("number")),
            "--count" => options.count = value("--count").parse().unwrap_or_else(|_| usage("number")),
            "--jobs" => options.jobs = value("--jobs").parse().unwrap_or_else(|_| usage("number")),
            _ => usage(&format!("unknown option {arg}")),
        }
    }
    if !options.som.exists() {
        usage(&format!("{} isn't there: build the compiler, or say where it is with --som", options.som.display()));
    }
    options.som = options.som.canonicalize().expect("the compiler's path");
    std::fs::create_dir_all(options.out.join("work")).expect("making the output folder");
    run(options);
}

fn usage(why: &str) -> ! {
    eprintln!("fuzz: {why}");
    eprintln!("usage: fuzz [--start N] [--count N] [--jobs N] [--som PATH] [--out DIR] | --gen SEED");
    std::process::exit(2)
}

// ----- running a program -----

struct Exec {
    /// `None` if it was stopped for taking too long.
    code: Option<i32>,
    signal: Option<i32>,
    stdout: String,
    stderr: String,
}

fn exec(mut command: Command, limit: Duration) -> Exec {
    // Its own process group, so that what it started goes when it does.
    command.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null()).process_group(0);
    let mut child = command.spawn().expect("starting the compiler");
    let read = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        })
    };
    let out = read(Box::new(child.stdout.take().unwrap()));
    let err = read(Box::new(child.stderr.take().unwrap()));
    let started = Instant::now();
    let status = loop {
        match child.try_wait().expect("waiting for the compiler") {
            Some(status) => break Some(status),
            None if started.elapsed() > limit => {
                let _ = Command::new("kill").args(["-KILL", &format!("-{}", child.id())]).status();
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };
    Exec {
        code: status.and_then(|s| s.code()),
        signal: status.and_then(|s| s.signal()),
        stdout: out.join().unwrap_or_default(),
        stderr: err.join().unwrap_or_default(),
    }
}

fn som(options: &Options, args: &[&str], file: &Path, unoptimized: bool) -> Exec {
    // Capped, so that one program that runs away can't take the machine with it.
    let mut command = Command::new("sh");
    command
        .args(["-c", "ulimit -v 8000000; exec \"$@\"", "sh"])
        .arg(&options.som)
        .args(args)
        .arg(file);
    if unoptimized {
        command.env("SOM_NO_OPTIMIZE", "1");
    }
    exec(command, options.timeout)
}

// ----- what happened to a program -----

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
enum Verdict {
    /// The prover accepted it and nothing it showed was false.
    Held,
    /// The prover refused it, as it should for what's nearly right.
    Refused,
    /// A program that doesn't compile for another reason: the generator's fault.
    Invalid,
    /// The prover accepted it and something it showed doesn't hold, or it crashed.
    Unsound,
    /// The same program printed something else without the optimizer.
    Differs,
    /// Compiling or running it took too long.
    TooSlow,
}

struct Outcome {
    verdict: Verdict,
    /// What to tell of it: the first error, normalised so the same ones group.
    note: String,
    detail: String,
}

/// An error message with what it names taken out, so the same ones group together.
fn normalise(message: &str) -> String {
    let mut out = String::new();
    let mut quoted = false;
    for c in message.chars() {
        match c {
            '`' => {
                if quoted {
                    out.push('_');
                } else {
                    out.push('`');
                }
                quoted = !quoted;
                if !quoted {
                    out.push('`');
                }
            }
            c if quoted => {
                let _ = c;
            }
            c => out.push(c),
        }
    }
    out.trim().to_string()
}

fn first_error(stderr: &str) -> String {
    (stderr.lines())
        .find(|l| l.starts_with("error"))
        .map(normalise)
        .unwrap_or_else(|| stderr.lines().next().unwrap_or("").to_string())
}

/// The words of what the prover says when it can't show something.
const PROVER_SAYS: &[&str] = &[
    "out of bounds",
    "might be",
    "dividing by",
    "holds here",
    "is false here",
    "might be 0",
    "not known",
    "cannot be proven",
    "can't tell",
    "might not fit",
    "may not fit",
    "might go past",
    "could be 0",
    "divisor",
    "overflow",
    "unproven",
];

fn judge(options: &Options, file: &Path) -> Outcome {
    let check = som(options, &["check"], file, false);
    if check.code.is_none() {
        return Outcome {
            verdict: Verdict::TooSlow,
            note: "check timed out".into(),
            detail: String::new(),
        };
    }
    if check.code != Some(0) {
        let note = first_error(&check.stderr);
        let lower = note.to_lowercase();
        let refused = PROVER_SAYS.iter().any(|w| lower.contains(w));
        let verdict = if refused { Verdict::Refused } else { Verdict::Invalid };
        return Outcome {
            verdict,
            note,
            detail: check.stderr,
        };
    }

    let run = som(options, &["run", "--check-proofs"], file, false);
    let said = format!("{}{}", run.stdout, run.stderr);
    if run.code.is_none() {
        return Outcome {
            verdict: Verdict::TooSlow,
            note: "run timed out".into(),
            detail: said,
        };
    }
    if said.contains("--check-proofs") || run.signal.is_some() {
        let note = if let Some(s) = run.signal {
            format!("killed by signal {s}")
        } else {
            (said.lines())
                .find(|l| l.contains("--check-proofs"))
                .map(normalise)
                .unwrap_or_default()
        };
        return Outcome {
            verdict: Verdict::Unsound,
            note,
            detail: said,
        };
    }

    let plain = som(options, &["run"], file, true);
    if run.code == Some(0) && plain.code == Some(0) && run.stdout != plain.stdout {
        return Outcome {
            verdict: Verdict::Differs,
            note: "output differs without the optimizer".into(),
            detail: format!("with: {}\nwithout: {}", run.stdout, plain.stdout),
        };
    }
    Outcome {
        verdict: Verdict::Held,
        note: if run.code == Some(0) {
            "ran".into()
        } else {
            // A plain `+` or `-` that went too far where the prover never said it fits.
            format!(
                "stopped (exit {:?}): {}",
                run.code,
                normalise(said.lines().find(|l| l.starts_with("failed")).map(|l| l.split(": ").skip(1).collect::<Vec<_>>().join(": ")).as_deref().unwrap_or("?"))
            )
        },
        detail: String::new(),
    }
}

// ----- the loop -----

#[derive(Default)]
struct Stats {
    done: u64,
    by_verdict: BTreeMap<String, u64>,
    notes: BTreeMap<(String, String), u64>,
    findings: Vec<String>,
}

fn run(options: Options) {
    let options = Arc::new(options);
    let next = Arc::new(AtomicU64::new(options.start));
    let end = options.start + options.count;
    let stats = Arc::new(Mutex::new(Stats::default()));
    let started = Instant::now();
    let workers: Vec<_> = (0..options.jobs.max(1))
        .map(|_| {
            let (options, next, stats) = (options.clone(), next.clone(), stats.clone());
            std::thread::spawn(move || {
                loop {
                    let seed = next.fetch_add(1, Ordering::SeqCst);
                    if seed >= end {
                        return;
                    }
                    let file = options.out.join("work").join(format!("seed-{seed}.som"));
                    let program = write::program(seed);
                    std::fs::write(&file, &program).expect("writing the program");
                    let outcome = judge(&options, &file);
                    let kind = format!("{:?}", outcome.verdict);
                    let bad = matches!(outcome.verdict, Verdict::Unsound | Verdict::Differs);
                    let stopped = outcome.note.starts_with("stopped");
                    let mut stats = stats.lock().unwrap();
                    stats.done += 1;
                    *stats.by_verdict.entry(kind.clone()).or_default() += 1;
                    *stats.notes.entry((kind.clone(), outcome.note.clone())).or_default() += 1;
                    let sample = (outcome.verdict == Verdict::Invalid || stopped)
                        && stats.notes[&(kind.clone(), outcome.note.clone())] <= 2;
                    if bad || sample {
                        let name = format!("{}-{seed}.som", if bad { kind.to_lowercase() } else { format!("sample-{}", kind.to_lowercase()) });
                        let mut text = String::new();
                        text.push_str(&format!("// fuzz seed {seed}: {kind}: {}\n", outcome.note));
                        for line in outcome.detail.lines().take(12) {
                            text.push_str(&format!("//   {line}\n"));
                        }
                        text.push_str(&program);
                        std::fs::write(options.out.join(&name), text).expect("saving a finding");
                        if bad {
                            stats.findings.push(format!("{name}: {}", outcome.note));
                            eprintln!("FOUND {name}: {}", outcome.note);
                        }
                    }
                    let _ = std::fs::remove_file(&file);
                    if stats.done % 50 == 0 {
                        eprintln!("{} done in {:.0?}", stats.done, started.elapsed());
                    }
                }
            })
        })
        .collect();
    for w in workers {
        let _ = w.join();
    }
    let stats = stats.lock().unwrap();
    println!("\n{} programs in {:.0?}", stats.done, started.elapsed());
    for (verdict, n) in &stats.by_verdict {
        println!("  {verdict:<8} {n}");
    }
    println!("\nwhat was said:");
    let mut notes: Vec<_> = stats.notes.iter().collect();
    notes.sort_by(|a, b| b.1.cmp(a.1));
    for ((verdict, note), n) in notes.into_iter().take(40) {
        println!("  {n:>5}  {verdict:<8} {note}");
    }
    if stats.findings.is_empty() {
        println!("\nnothing found");
    } else {
        println!("\nfindings, in {}:", options.out.display());
        for f in &stats.findings {
            println!("  {f}");
        }
    }
}
