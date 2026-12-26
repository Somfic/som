//! What the prover finds besides what's wrong: an operation that always stops the program, a
//! shift that moves every bit out, a range that's always empty, a `@require` or `@contract`
//! that never holds or always does, an `else` that never runs, a `get` always inside.

use som_driver::{Analysis, Options, Warning, analyze, program_root};

fn analyzed(dir: &tempfile::TempDir, source: &str) -> Analysis {
    let file = dir.path().join("main.som");
    std::fs::write(&file, source).unwrap();
    analyze(&program_root(&file), &Options::default())
}

/// What's found, each as `warning|hint Kind line:text`, the text what it's said of.
fn found(source: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let analysis = analyzed(&dir, source);
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    (analysis.warnings.iter())
        .filter_map(|w| match w {
            Warning::Proven(f) => Some(format!(
                "{} {} {}:{}",
                match w.to_diagnostic().severity {
                    som_base::Severity::Warning => "warning",
                    _ => "hint",
                },
                w.kind(),
                f.span().start.line,
                f.span().get_text()
            )),
            _ => None,
        })
        .collect()
}

/// The source with each fix of what's found applied, which has to check with nothing more
/// found.
fn fixed(source: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let analysis = analyzed(&dir, source);
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    let mut edits: Vec<(std::ops::Range<usize>, String)> = (analysis.warnings.iter())
        .filter(|w| matches!(w, Warning::Proven(_)))
        .flat_map(|w| w.to_diagnostic().fixes.into_iter().take(1))
        .flat_map(|fix| fix.edits)
        .map(|(span, text)| (span.start_offset..span.start_offset + span.length, text))
        .collect();
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut text = source.to_string();
    for (range, replacement) in edits {
        text.replace_range(range, &replacement);
    }
    let again = analyzed(&dir, &text);
    assert!(
        again.errors.is_empty(),
        "the fixed program:\n{text}\n{:?}",
        again.errors
    );
    text
}

#[test]
fn arithmetic_that_always_goes_past_its_type_stops_the_program() {
    // Not where it fits some of the time, wraps, or can't run; nor `i * 50 + 100` gone round
    // three times, which only goes past the last time.
    let found = found(
        "fn twice(x: u8) -> u8 {\n\
             if x > 200 { return x * 2 }\n\
             if x == 0 { return x - 1 }\n\
             if x > 100 { return x * 2 }\n\
             if x == 255 { return x +% 1 }\n\
             if x > 250 {\n\
                 if x < 10 { return x * 100 }\n\
             }\n\
             let mut total: u8 = 0\n\
             for i in 0..3 { total = (i as u8) * 50 + 100 }\n\
             total + 1\n\
         }\n\
         fn less(a: u32, b: u32) -> u32 = if a < b { a - b } else { 0 }\n\
         fn main() -> i32 = twice(3) as i32 + less(1, 2) as i32\n",
    );
    assert_eq!(
        found,
        [
            "warning AlwaysStops 2:x * 2",
            "warning AlwaysStops 3:x - 1",
            "warning AlwaysStops 13:a - b"
        ]
    );
}

#[test]
fn a_shift_by_the_width_or_more_moves_every_bit_out() {
    let found = found(
        "fn out(x: u32, k: u32) -> u32 {\n\
             if k >= 32 { return x << k }\n\
             if k >= 31 { return x >> k }\n\
             x\n\
         }\n\
         fn main() -> i32 = out(1, 2) as i32\n",
    );
    assert_eq!(found, ["warning ShiftedOut 2:x << k"]);
}

#[test]
fn a_range_known_to_be_empty_never_runs_its_loop() {
    // Not `0..0`, written to be empty; nor `m..0` of an `m` that can be below 0; nor `a..=b`
    // of an `a` that's `b`; nor `0..n`.
    let found = found(
        "fn down(n: u32, m: i32, a: i32, b: i32) -> i32 {\n\
             let mut t = 0\n\
             for i in n..0 { t += i as i32 }\n\
             for i in 10..0 { t += i }\n\
             if a >= b {\n\
                 for i in a..b { t += i }\n\
             }\n\
             if a == b {\n\
                 for i in a..=b { t += i }\n\
             }\n\
             for i in 0..0 { t += i }\n\
             for i in 0..n { t += i as i32 }\n\
             for i in m..0 { t += i }\n\
             t\n\
         }\n\
         fn main() -> i32 = down(1, -2, 1, 2)\n",
    );
    assert_eq!(
        found,
        [
            "warning EmptyRange 3:n..0",
            "warning EmptyRange 4:10..0",
            "warning EmptyRange 6:a..b"
        ]
    );
}

#[test]
fn a_require_or_contract_that_never_holds_is_a_warning() {
    // Not `n < 10`, which the type leaves possible.
    let found = found(
        "@require n < 0, \"below zero\"\n\
         fn never(n: u32) -> u32 = n\n\
         @contract .count < 0\n\
         struct Nothing { count: u32 }\n\
         @require n < 10\n\
         fn fine(n: u32) -> u32 = n\n\
         fn main() -> i32 = fine(1) as i32\n",
    );
    assert_eq!(
        found,
        [
            "warning NeverHolds 1:n < 0",
            "warning NeverHolds 3:.count < 0"
        ]
    );
}

#[test]
fn a_require_or_contract_that_always_holds_is_removed() {
    let source = "@require n >= 0\n\
                  @require m > 3, \"more than three\"\n\
                  @require m > 2\n\
                  @contract result >= 0\n\
                  fn sum(n: u32, m: i32) -> usize = (n as i32 + m) as usize\n\
                  @contract .count >= 0\n\
                  @contract .count <= .limit\n\
                  struct Counter { count: u32, limit: u32 }\n\
                  fn main() -> i32 {\n\
                      let c = Counter { count: 0, limit: 1 }\n\
                      sum(1, 4) as i32 + c.count as i32\n\
                  }\n";
    // Not `m > 3`, nor `.count <= .limit`: their types say nothing of them. `m > 2` is said
    // by `m > 3` before it.
    assert_eq!(
        found(source),
        [
            "hint AlwaysHolds 1:n >= 0",
            "hint AlwaysHolds 3:m > 2",
            "hint AlwaysHolds 4:result >= 0",
            "hint AlwaysHolds 6:.count >= 0"
        ]
    );
    assert_eq!(
        fixed(source),
        "@require m > 3, \"more than three\"\n\
         fn sum(n: u32, m: i32) -> usize = (n as i32 + m) as usize\n\
         @contract .count <= .limit\n\
         struct Counter { count: u32, limit: u32 }\n\
         fn main() -> i32 {\n\
             let c = Counter { count: 0, limit: 1 }\n\
             sum(1, 4) as i32 + c.count as i32\n\
         }\n"
    );
}

#[test]
fn an_else_that_never_runs_is_removed() {
    // Not outside the `if`, nor once it's been made `none`; for a `T!`, not of one that can
    // fail, nor the standard library's, which may one day; and with no fix, as a `T!` without
    // its `else` is still one.
    let source = "fn find(n: i32) -> i32? = if n > 0 n else none\n\
                  fn plain(n: i32) -> i32! = n + 1\n\
                  fn checked(n: i32) -> i32! {\n\
                      if n < 0 { fail \"below zero\" }\n\
                      n\n\
                  }\n\
                  fn main() -> i32 {\n\
                      let mut x = find(3)\n\
                      let mut t = 0\n\
                      if x {\n\
                          t += x else 5\n\
                      }\n\
                      t += x else 6\n\
                      if x {\n\
                          x = none\n\
                          t += x else 7\n\
                      }\n\
                      t += plain(2) else 0\n\
                      t += checked(2) else 0\n\
                      t + (u32::parse(\"3\") else 0) as i32\n\
                  }\n";
    assert_eq!(
        found(source),
        ["hint NeedlessElse 11:else 5", "hint NeedlessElse 18:else 0"]
    );
    let fixed = fixed(source);
    assert!(fixed.contains("if x {\nt += x\n}"), "{fixed}");
    assert!(fixed.contains("t += x else 6\n"), "{fixed}");
    assert!(fixed.contains("t += plain(2) else 0\n"), "{fixed}");
}

#[test]
fn a_get_whose_index_is_always_inside_is_an_index() {
    // Not `i + 1`, which can be the length, nor `9`, which nothing says is inside.
    let source = "struct Bag { items: List<i32> }\n\
                  impl Bag {\n\
                      fn first(&self) -> i32 {\n\
                          if .items.len > 0 {\n\
                              return *(.items.get(0) else return 0)\n\
                          }\n\
                          0\n\
                      }\n\
                  }\n\
                  fn sum(xs: &[i32]) -> i32 {\n\
                      let mut t = 0\n\
                      for i in 0..xs.len {\n\
                          t += xs.get(i) else 0\n\
                          t += xs.get(i + 1) else 0\n\
                      }\n\
                      t + (xs.get(9) else 0)\n\
                  }\n\
                  fn listed(list: &List<i32>, i: usize) -> i32 {\n\
                      if i < list.len {\n\
                          let v = list.get(i) else return 0\n\
                          return *v\n\
                      }\n\
                      0\n\
                  }\n\
                  fn main() -> i32 {\n\
                      let mut list: List<i32> = List::empty()\n\
                      list.push(1)\n\
                      let bag = Bag { items: List::empty() }\n\
                      sum(&[1, 2]) + listed(&list, 0) + bag.first()\n\
                  }\n";
    assert_eq!(
        found(source),
        [
            "hint GetInRange 5:.items.get(0) else return 0",
            "hint GetInRange 13:xs.get(i) else 0",
            "hint GetInRange 20:list.get(i) else return 0"
        ]
    );
    // A copy as it is, a reference lent, and `*(…)` of one the element itself.
    let fixed = fixed(source);
    assert!(fixed.contains("return .items[0]\n"), "{fixed}");
    assert!(fixed.contains("t += xs[i]\n"), "{fixed}");
    assert!(fixed.contains("let v = &list[i]\n"), "{fixed}");
}

#[test]
fn a_get_of_a_type_parameter_is_not_an_index() {
    // `self[i]` of a `C is Index` isn't read through the bound: the `get` stays.
    let source = "trait Total {\n\
                      pub fn total(&self) -> i32\n\
                  }\n\
                  impl Total for C where C is Index<Item = i32> {\n\
                      fn total(&self) -> i32 {\n\
                          let mut t = 0\n\
                          for i in 0..self.len {\n\
                              let cell = .get(i) else return 0\n\
                              t += *cell\n\
                          }\n\
                          t\n\
                      }\n\
                  }\n\
                  fn main() -> i32 {\n\
                      let mut xs: List<i32> = List::empty()\n\
                      xs.push(2)\n\
                      xs.total()\n\
                  }\n";
    assert_eq!(found(source), Vec::<String>::new());
}

#[test]
fn an_else_of_a_bool_or_an_optional_optional_is_needed_even_with_a_value() {
    // `if flag` of a `bool?` isn't allowed, and `nested` alone would still be an `i32?`.
    let source = "fn main() -> i32 {\n\
                      let flag: bool? = false\n\
                      let inner: i32? = none\n\
                      let nested: i32?? = inner\n\
                      let mut r = 0\n\
                      if flag else true { r += 1 }\n\
                      r + ((nested else 5) else 1) - 1\n\
                  }\n";
    assert_eq!(found(source), Vec::<String>::new());
}

#[test]
fn a_max_min_or_clamp_that_changes_nothing_is_removed() {
    let source = "fn width(n: u32) -> u32 {\n\
                      if n < 1 return 1\n\
                      n.max(1)\n\
                  }\n\
                  fn small(n: u32) -> u32 {\n\
                      if n > 10 return 10\n\
                      n.min(10)\n\
                  }\n\
                  fn limited(n: i32) -> i32 {\n\
                      if n < 0 return 0\n\
                      if n > 9 return 9\n\
                      n.clamp(0, 9)\n\
                  }\n\
                  fn needed(n: u32) -> u32 = n.max(1)\n\
                  fn main() -> i32 {\n\
                      (width(3) + small(4) + needed(0)) as i32 + limited(5)\n\
                  }\n";
    assert_eq!(
        found(source),
        [
            "hint NeedlessBound 3:.max(1)",
            "hint NeedlessBound 7:.min(10)",
            "hint NeedlessBound 12:.clamp(0, 9)"
        ]
    );
    let fixed = fixed(source);
    assert!(fixed.contains("n\n}\nfn small"), "{fixed}");
    assert!(fixed.contains("n.max(1)\n") && !fixed.contains("n.clamp"), "{fixed}");
}

#[test]
fn a_clamped_index_that_is_always_inside_is_a_get() {
    let source = "struct Rows { len: usize }\n\
                  impl Rows {\n\
                      @require i < .len, \"a position in it\"\n\
                      fn get(&self, i: usize) -> i32 = 1\n\
                      fn clamped(&self, i: usize) -> i32 = 2\n\
                  }\n\
                  fn inside(rows: &Rows, i: usize) -> i32 {\n\
                      if i < rows.len return rows.clamped(i)\n\
                      0\n\
                  }\n\
                  fn outside(rows: &Rows, i: usize) -> i32 = rows.clamped(i)\n\
                  fn main() -> i32 {\n\
                      let rows = Rows { len: 3 }\n\
                      inside(&rows, 1) + outside(&rows, 7)\n\
                  }\n";
    assert_eq!(found(source), ["hint NeedlessClamp 8:clamped"]);
    let fixed = fixed(source);
    assert!(fixed.contains("return rows.get(i)\n"), "{fixed}");
    assert!(fixed.contains("= rows.clamped(i)\n"), "{fixed}");
}

#[test]
fn a_remainder_mask_or_abs_that_gives_its_left_side_is_removed() {
    let source = "fn wrap(x: u32, n: u32) -> u32 {\n\
                      if x < n return x % n\n\
                      0\n\
                  }\n\
                  fn sum(a: u32, b: u32, n: u32) -> u32 {\n\
                      if a + b < n return (a + b) % n\n\
                      0\n\
                  }\n\
                  fn rem(x: u32) -> u32 = x % 7\n\
                  fn low(x: u8) -> u8 = x & 255\n\
                  fn mask(x: u32) -> u32 {\n\
                      if x < 16 return x & 15\n\
                      x & 15\n\
                  }\n\
                  fn size(n: i32) -> i32 {\n\
                      if n < 0 return 0\n\
                      n.abs()\n\
                  }\n\
                  fn signed(n: i32) -> i32 = n.abs()\n\
                  fn main() -> i32 {\n\
                      (wrap(3, 5) + sum(1, 2, 9) + rem(9) + low(3) as u32 + mask(7)) as i32\n\
                          + size(4) + signed(-2)\n\
                  }\n";
    assert_eq!(
        found(source),
        [
            "hint NeedlessBound 2: % n",
            "hint NeedlessBound 6: % n",
            "hint NeedlessBound 10: & 255",
            "hint NeedlessBound 12: & 15",
            "hint NeedlessBound 17:.abs()"
        ]
    );
    let fixed = fixed(source);
    assert!(fixed.contains("return x\n"), "{fixed}");
    assert!(fixed.contains("return (a + b)\n"), "{fixed}");
    assert!(fixed.contains("= x % 7\n") && fixed.contains("= n.abs()\n"), "{fixed}");
}

#[test]
fn a_match_arm_the_known_value_rules_out_is_removed() {
    let source = "fn small(x: u32) -> i32 {\n\
                      if x < 4 {\n\
                          return match x {\n\
                              9 => 1\n\
                              2 => 3\n\
                              _ => 2\n\
                          }\n\
                      }\n\
                      0\n\
                  }\n\
                  fn flag(on: bool) -> i32 {\n\
                      if on {\n\
                          return match on {\n\
                              false => 1\n\
                              true => 2\n\
                          }\n\
                      }\n\
                      0\n\
                  }\n\
                  fn main() -> i32 = small(1) + flag(true)\n";
    assert_eq!(
        found(source),
        ["hint NeverTaken 4:9", "hint NeverTaken 14:false"]
    );
    let fixed = fixed(source);
    assert!(!fixed.contains("9 => 1") && fixed.contains("2 => 3\n"), "{fixed}");
    assert!(fixed.contains("false => 1"), "{fixed}");
}

#[test]
fn a_loop_nothing_in_leaves_or_changes_never_ends() {
    let source = "fn spin(n: i32) -> i32 {\n\
                      let mut i = 0\n\
                      let mut total = 0\n\
                      while i < 10 {\n\
                          total += n\n\
                      }\n\
                      total\n\
                  }\n\
                  fn forever(n: i32) -> i32 {\n\
                      let mut total = 0\n\
                      loop {\n\
                          total += n\n\
                      }\n\
                  }\n\
                  fn counted(n: i32) -> i32 {\n\
                      let mut i = 0\n\
                      let mut total = 0\n\
                      while i < 10 {\n\
                          total += n\n\
                          i += 1\n\
                      }\n\
                      total\n\
                  }\n\
                  fn left(n: i32) -> i32 {\n\
                      let mut total = 0\n\
                      loop {\n\
                          total += n\n\
                          if total > 100 {\n\
                              break\n\
                          }\n\
                      }\n\
                      total\n\
                  }\n\
                  fn served(n: i32) -> i32 {\n\
                      let mut total = 0\n\
                      loop {\n\
                          total = poll(total)\n\
                      }\n\
                  }\n\
                  fn poll(n: i32) -> i32 = n + 1\n\
                  fn maybe(n: i32) -> i32 {\n\
                      let mut total = 0\n\
                      while n < 10 {\n\
                          total += 1\n\
                      }\n\
                      total\n\
                  }\n\
                  fn main() -> i32 = counted(1) + left(1)\n";
    assert_eq!(
        found(source),
        ["warning NeverEnds 4:while i < 10", "warning NeverEnds 11:loop"]
    );
}

#[test]
fn a_wrapping_or_saturating_operator_that_never_goes_past_an_end_is_plain() {
    let source = "fn next(i: u8) -> u8 {\n\
                      if i < 200 return i +% 1\n\
                      0\n\
                  }\n\
                  fn less(i: u8) -> u8 {\n\
                      if i > 0 return i -| 1\n\
                      0\n\
                  }\n\
                  fn grow(n: u8) -> u8 {\n\
                      let mut x = n\n\
                      if x < 100 {\n\
                          x +%= 1\n\
                      }\n\
                      x\n\
                  }\n\
                  fn hash(h: u32, c: u32) -> u32 = h *% 31 +% c\n\
                  fn count(i: u8) -> u8 = i +| 1\n\
                  fn main() -> i32 = (next(1) + less(2) + grow(3) + hash(1, 2) as u8 + count(4)) as i32\n";
    assert_eq!(
        found(source),
        [
            "hint NeedlessWrap 2:+%",
            "hint NeedlessWrap 6:-|",
            "hint NeedlessWrap 12:+%"
        ]
    );
    let fixed = fixed(source);
    assert!(fixed.contains("return i + 1\n"), "{fixed}");
    assert!(fixed.contains("return i - 1\n"), "{fixed}");
    assert!(fixed.contains("x += 1\n"), "{fixed}");
    assert!(fixed.contains("h *% 31 +% c") && fixed.contains("i +| 1"), "{fixed}");
}

#[test]
fn a_question_mark_of_a_function_that_never_fails_has_nothing_to_pass_on() {
    // Not of one that can fail; and with no fix, as removing it
    // leaves a `T!`.
    let source = "fn plain(n: i32) -> i32! = n + 1\n\
                  fn checked(n: i32) -> i32! {\n\
                      if n < 0 { fail \"below zero\" }\n\
                      n\n\
                  }\n\
                  fn both(n: i32) -> i32! {\n\
                      let a = plain(n)?\n\
                      let b = checked(n)?\n\
                      a + b\n\
                  }\n\
                  fn main() -> i32 = both(1) else 0\n";
    assert_eq!(found(source), ["hint NeedlessTry 7:?"]);
}

#[test]
fn a_cast_of_something_always_too_big_loses_its_high_bits() {
    // Not `x as u8` of an `x` that can be small, nor a negative into an unsigned type
    // (`-1 as u32` is all ones), nor a number written out.
    let found = found(
        "fn narrow(x: u32, y: i32, z: u32) -> i32 {\n\
             let mut t = 0\n\
             if x >= 300 { t += (x as u8) as i32 }\n\
             if y < 0 { t += y as u32 as i32 }\n\
             if y < -200 { t += (y as i8) as i32 }\n\
             if z >= 100 { t += (z as u8) as i32 }\n\
             t\n\
         }\n\
         fn main() -> i32 = narrow(1, 2, 3)\n",
    );
    assert_eq!(
        found,
        ["warning LossyCast 3:x as u8", "warning LossyCast 5:y as i8"]
    );
}
