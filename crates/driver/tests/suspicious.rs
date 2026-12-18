//! Warnings about code that very likely doesn't do what it reads like: each where it fires,
//! with the near-misses where it mustn't beside it.

use som_driver::{Options, Warning, analyze, program_root};

/// The lines of `source`, a program's `main.som`, warned of as `kind`.
fn warned(source: &str, kind: &str) -> Vec<usize> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(&file, source).unwrap();
    let analysis = analyze(&program_root(&file), &Options::default());
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    (analysis.warnings.iter())
        .filter_map(|w| match w {
            Warning::Suspicious(s) if format!("{:?}", s.kind) == kind => Some(s.span.start.line),
            _ => None,
        })
        .collect()
}

#[test]
fn a_loop_that_always_leaves_on_its_first_pass() {
    let source = "fn first(xs: &[i32]) -> i32 {\n\
         \x20   for x in xs { return x }\n\
         \x20   let mut i = 0\n\
         \x20   while i < 3 { if i > 5 { return 1 } else { break } }\n\
         \x20   loop { i += 1; break }\n\
         \x20   for x in xs { if x > 1 { return x } }\n\
         \x20   for x in xs {\n\
         \x20       if x == 0 { continue }\n\
         \x20       return x\n\
         \x20   }\n\
         \x20   for x in xs {\n\
         \x20       for y in xs { if y == x { continue } }\n\
         \x20       break\n\
         \x20   }\n\
         \x20   loop { i += 1; if i > 3 { break } }\n\
         \x20   i\n\
         }\n\
         fn main() -> i32 = first(&[1, 2])\n";
    assert_eq!(warned(source, "LoopNeverRepeats"), [2, 4, 5]);
}

#[test]
fn an_integer_division_converted_to_a_float() {
    let source = "@require b != 0\n\
         fn ratio(a: i32, b: i32) -> f64 = (a / b) as f64\n\
         fn half(a: u32) -> f32 = (a / 2) as f32\n\
         fn exact(a: i32) -> f64 = a as f64 / 2.0\n\
         fn floats(a: f64) -> f32 = (a / 2.0) as f32\n\
         fn narrow(a: i64) -> i32 = (a / 2) as i32\n\
         @require w != 0\n\
         fn cell(k: u32, w: u32) -> f32 = (k % w) as f32 + (k / w) as f32\n\
         fn main() -> i32 = (ratio(1, 2) + half(3) as f64 + exact(1) + floats(1.0) as f64 + cell(1, 2) as f64) as i32 + narrow(4)\n";
    assert_eq!(warned(source, "IntegerDivisionConverted"), [2]);
}

#[test]
fn a_comparison_with_nan() {
    let source = "@const NAN: f64 = 0.0 / 0.0\n\
         @const ALSO = NAN\n\
         fn odd(x: f64) -> bool = x == NAN || x < ALSO || x >= 0.0 / 0.0\n\
         fn even(x: f64) -> bool = x != NAN\n\
         fn fine(x: f64, y: f64) -> bool = x == y || x != x || x == 0.0 || x < 1.0 / 2.0\n\
         fn main() -> i32 = if odd(1.0) || even(1.0) || fine(1.0, 2.0) { 1 } else { 0 }\n";
    let never = warned(source, "ComparedWithNan");
    let always = warned(source, "ComparedWithNanUnequal");
    assert_eq!((never, always), (vec![3, 3, 3], vec![4]));
}

#[test]
fn a_doc_comment_that_documents_nothing() {
    // A script: its first `///` says what it is.
    let source = "/// Says what the script is.\n\
         let p = Point { x: 1 }\n\
         /// On a statement.\n\
         let n = p.get()\n\
         // An ordinary comment.\n\
         //// Slashes.\n\
         assert(n == 1, \"one\")\n\
         /// Documents `Point`.\n\
         struct Point {\n\
         \x20   /// Documents `x`.\n\
         \x20   x: i32,\n\
         }\n\
         /// Documents an `impl`.\n\
         impl Point {\n\
         \x20   /// Documents `get`.\n\
         \x20   fn get(&self) -> i32 {\n\
         \x20       .x\n\
         \x20       /// At the end of a block.\n\
         \x20   }\n\
         }\n\
         /// At the end of the file.\n";
    assert_eq!(warned(source, "StrayDocComment"), [3, 18, 21]);
}

#[test]
fn arithmetic_whose_result_is_fixed() {
    let source = "@const STRIDE: i32 = 4\n\
         fn bits(x: u8, y: i32, z: u32, w: i32) -> i32 {\n\
         \x20   let a = x & 0\n\
         \x20   let b = 0 * y\n\
         \x20   let c = y % 1\n\
         \x20   let d = x | 255\n\
         \x20   let e = y ^ y\n\
         \x20   let f = y | -1\n\
         \x20   let g = z | ~0\n\
         \x20   let h = (x & 1) as i32 + y * 1 + y % 2 + (x | 127) as i32 + (y ^ w)\n\
         \x20   let i = 0 * STRIDE + 0 * 4 + (1.5 * 0.0) as i32\n\
         \x20   (a + d) as i32 + b + c + e + f + g as i32 + h + i\n\
         }\n\
         fn main() -> i32 = bits(1, 2, 0, 3)\n";
    assert_eq!(warned(source, "FixedResult"), [3, 4, 5, 6, 7, 8, 9]);
}
