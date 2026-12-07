//! Which plain `+`, `-` and `*` are checked as the program runs: none the prover showed
//! never go past an end of their type, in the program or in the standard library.

/// The C function named `name` in `c`, from its signature to its closing brace.
fn function<'c>(c: &'c str, name: &str) -> &'c str {
    let start = (c.match_indices(&format!(" {name}("))).map(|(at, _)| at)
        .find(|&at| c[at..].lines().next().is_some_and(|line| line.ends_with('{')))
        .unwrap_or_else(|| panic!("no function `{name}` in\n{c}"));
    let end = c[start..].find("\n}").map_or(c.len(), |end| start + end);
    &c[start..end]
}

#[test]
fn only_what_may_go_past_an_end_is_checked() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.som");
    std::fs::write(
        &file,
        "fn count(xs: &[i32]) -> usize {
             let mut i: usize = 0;
             while i < xs.len { i += 1; }
             i
         }
         fn last(xs: &[u8]) -> u8 {
             if xs.len == 0 { return 0; }
             xs[xs.len - 1]
         }
         fn small(x: u8) -> u32 = x as u32 * 4 + 3;
         fn unknown(a: u32, b: u32) -> u32 = a + b;
         fn below(a: u32, b: u32) -> u32 = if a >= b { a - b } else { 0 };
         fn main() -> i32 {
             let mut xs: List<i32> = List::empty();
             xs.push(1);
             (count(&[1, 2]) + last(&[1]) as usize + small(2) as usize) as i32 + unknown(1, 2) as i32 + below(3, 1) as i32 + xs.len as i32
         }\n",
    )
    .unwrap();
    let checked = som_driver::check(&file, &Default::default()).expect("it compiles");
    let c = som_driver::emit_c(&checked).expect("it builds");
    for fits in ["count", "last", "small", "below", "som_data_List_push_i32"] {
        assert!(!function(&c, fits).contains("_overflows_"), "`{fits}` is checked:\n{}", function(&c, fits));
    }
    assert!(function(&c, "unknown").contains("som_add_overflows_u32"), "{c}");
}
