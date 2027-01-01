# TODO

Found by writing programs blind (only `som --help` and compiler output), 2026-11-17.

## Compile-time evaluation

- [x] **A default method of a generic trait calling another method of the trait panicked lowering.** `trait Named<F> { pub fn name(&self) -> string; pub fn id(&self) -> string = self.name() }` with `impl Named<i32> for A`: "no implementation of trait method `name` for <A, {unknown}>" at `6-lower/src/instances.rs`, whether the value was an `any Named<i32>` or a `T is Named<i32>`. A trait without parameters was fine. Inside a trait's methods `Self` has the trait as a bound (`bodies.rs`) but nothing said with what arguments, so `settle_trait_args` left the call's `F` undecided; `lower_bound_args` now records `Self: Named<F>` with the method's own copies of the trait's parameters. Test: `any_traits/default_method_of_a_generic_trait_calls_the_trait` (2026-12-07).
- [ ] Loading a model while compiling, `@obj::Model::read("sponza.obj")` (2026-12-04, from
  `example/sponza`): today it can't be. A result can't hold a `List` (`ConstHoldsMemory`): bake
  lists into the program as static arrays. The interpreter would take minutes over a 30 MB file
  (the step limit is 10 million, a few seconds' worth), and the editor runs constants on every
  check: cache a constant's result by the files it read. And `File::embed` of a big file writes
  a C array literal: embed the bytes as they are (`.incbin`, or a linked object) instead.

### Bugs

- [x] **The could-be-const hint can crash the compiler on ordinary code (no `@`).** No memory limit while evaluating; an allocation failure aborts the compiler process.
  ```som
  fn cap() -> usize { let l: List<i64> = List::with_capacity(1000000000000); l.len }
  fn main() { println("{cap()}"); }
  ```
  → `memory allocation of 128000000000000 bytes failed` + Rust backtrace note. Same with `@cap()`.
  Fix: memory budget next to the step budget; allocation failure becomes a normal diagnostic.
  Fixed (2026-12-06): a memory budget beside the step budget (`MEMORY_LIMIT`, 64 MB; the hint's 1 MB), `ConstTooMuchMemory`.

- [x] **The hint makes `som check` slow and memory-hungry on ordinary code.** Few steps, lots of memory, so the step budget never fires. 3-line file: 22 s, 4.3 GB peak (~64× overhead for a 64 MB string). 2^28 reached 6.3 GB before being killed. Would also hit the LSP.
  ```som
  fn bomb() -> usize { let mut s = "x"; let mut i = 0; while i < 26 { s = s + s; i += 1; } s.len }
  fn main() { println("{bomb()}"); }
  ```
  Fix: the hint gets a much smaller budget (steps + memory + time) than `@`, and gives up silently. Also look at why a string costs ~64× its size.
  Fixed (2026-12-06): the hint gives up quietly past 1 MB; the 3-line file checks in 0.14 s. (The 64× is the interpreter's `Byte`, 16 bytes each, and copies.)

- [x] **`@` on an impure function silently drops its side effects.** The print happens while compiling; the program no longer prints. Under `som run` the compiler's buffered output shows up after the program's output.
  ```som
  fn a() -> i64 { println("A"); 1 }
  fn main() { println("start"); let x = @a(); println("end {x}"); }
  ```
  The hint already knows `a` is impure (it doesn't fire for it). Make `@` on an impure call an error, or at least a warning.
  Fixed (2026-12-06): calling C's `printf`, `puts`, `exit`, `setenv` … while compiling is `ConstHasEffect`, naming the function.

- [x] **Recursion-depth limit is reported as the step limit.** `down(10001)` fails, `down(9000)` works, yet the message says "it ran 10000000 steps without finishing: it may never end".
  ```som
  fn down(n: i64) -> i64 { if n == 0 { 0 } else { 1 + down(n - 1) } }
  fn main() { println("{@down(10001)}"); }
  ```
  Give the depth limit its own message. The same error also repeats the "`down(…)` is called here" label on the same span.
  Fixed (2026-12-06): `ConstTooDeep`, "calls went 10000 deep"; the trace leaves out the span already labelled.

- [x] **An unused `@const` is never worked out.** Neither `som check` nor `som build` runs it, so its errors only show once something uses it. `Mir::checks` says every `@const` initializer runs whether used or not.
  ```som
  fn f() -> i32 { panic("worked out"); }
  @const X: i32 = f();
  fn main() {}
  ```
  → compiles cleanly. Same for `@const AT = c::strstr("abc", "b");`, which only fails ("can't be put in the program") once `main` uses `AT`.
  Fixed (2026-12-06): every top-level `@const` of the program's own is worked out (`Lowerer::run`), not ones written out as numbers.

- [x] **`i64::MIN / -1` gives `1` at run time.** Compile time correctly rejects it ("divides the smallest number by -1"), but the prover lets the run-time version through, and the result is neither a wrap nor a trap.
  ```som
  fn mindiv(a: i64, b: i64) -> i64 { if b != 0 { a / b } else { 0 } }
  // run-time call with a = MIN, b = -1 prints 1
  ```
  Fixed (2026-12-06): it was C's undefined behaviour (a hang at `-O 0`); a signed `/` or `%` whose divisor may be -1 goes through `som_div_*`/`som_rem_*`, wrapping as `-x` does.
  Since 2026-12-08 it fails the program instead, as compile time does (and so does `-x` of the smallest).

### Rough edges

- [ ] Internal names leak into messages: "constant `@const` is made of itself", "needs `@const` to work out `@const`", "`@const.mem.ptr` / `@const.items.mem.ptr` is a reference to memory that only exists while compiling". Name the call (`@outer()`) and the type (`List`) instead.
- [ ] Big constants are baked in silently: a 32 MB string from `@text()` gives a 33.8 MB binary, even when only `.len` is used. Warn above some size.
- [ ] `inf`/NaN can't be a compile-time constant, but are fine at run time. Defensible, but the message should say why.

### Held up (keep these working)

Infinite loops (10M-step budget, points at the running line), constant cycles (`A = B + 1; B = A + 1`), cycles through `@` in functions, run-time values passed to `@`, divide by zero (rejected by the prover), generics + traits at compile time. Run-time and compile-time results agree for `1 << 64`, `300 as u8`, `-1 as usize`, `-MIN`, i32 overflow, `-7 % 2`, i64 wrap, usize underflow.

## Language / diagnostics (newcomer friction)

### Bugs

- [x] **Indexing a string literal contradicts indexing a string variable.** `s[1]` works on `let s = "abc"`, but `" "[0]` says "cannot index a string with `[]` … doesn't implement `Index`".
  Fixed (2026-12-06): text in quotes is indexed as a `string`; `let s = "abc"` gives `s.len == 3` to the prover. (`" "[0]` itself still needs `get`: its length isn't a fact the prover can hold.)
- [x] **A `}` inside interpolation ends it.** `"{@total(Sq { s: 4 })}"` fails, and the suggested fix (`{ s: 4} }`) is wrong.
  Fixed (2026-12-06): `text_parts` counts the braces nested in a value.
- [x] **The suggested fix for a match guard is invalid.** `x if x == PLUS => …` suggests `x => if x == PLUS => …`, and causes 3 follow-on errors.
  Fixed (2026-12-06): "a `match` arm can't have a guard", once, with how to write it; the rest of the `match` is read.
- [x] **A bound a type doesn't meet crashes lowering.** `fn square<T is Multiply>(x: T) -> T = x * x;` called with `square("hello")` passes the checker, then panics in `6-lower/src/instances.rs:142`: "no implementation of trait method `multiply` for <string, string, string>". It should be an error at the call (2026-11-29).
  Fixed (2026-12-06): a bound written without arguments takes the trait's defaults, `T is Multiply` is `Multiply<T, T>`, so `string`'s `Multiply<usize>` isn't one.
- [x] **A list literal can't make a `List<any Trait>` of different types.** `let names: List<any MyName> = [3, Bob { x: 1 }];` checks the elements as integers ("expected an integer, found `Bob`"); pushing them one by one works (2026-11-29). Fixed (2026-12-06): a collection literal's elements are what's expected of them when that's an `any`, through `&[…]` too (`any_traits/list_literal_of_different_types`).
- [x] **A reference to a temporary doesn't live long enough for a lookup.** `ages.get(&"Ada")` on a `Map<string, i32>` is an error: the text has to be put in a variable first (2026-11-29). Works now (2026-12-06): a temporary's loans end when it won't be read again (`borrow_check/lookup_by_a_reference_to_a_temporary`).
- [x] **The prover misses two things a reader sees.** An index `i + k` in a `@for k in 0..8` inside `while i + 8 <= from.len` isn't proven below `from.len`; and `@contract result < 10000` of `foo * 10` with `@require foo < 1000` isn't proven, though `+` is (2026-11-29). Both proven now (2026-12-08).
- [x] **The prover asks for `b >= 0` of a `usize`.** In `for k in 1..BINS { let b = BINS - k; … sizes[b] }`, with `sizes: [Bounds; BINS]`, it says "`b` is only known to be at most `11`, and `sizes.len` is 12", then wants `b >= 0 && b < sizes.len`: an unsigned number is never below 0, and at most 11 is below 12. `std/gpu/ray/ray.som`'s `best_split` reads the bins with `get` because of it (2026-12-04). Fixed (2026-12-08): `let b = BINS - k` isn't a difference, so what it's at most and least is learned instead; `cheapest` indexes.
- [x] **The borrow checker counts a value's own borrow as outliving it when an argument leaves early.** `middles = middles.grow(*(centres.get(item) else return))` is "reference to `middles` outlives it … `middles` stops existing here", pointing at the `return`; so are `x = x.join(list.get(b) else continue)` and `items.push(*(list.get(i) else return none))`. The borrow of the receiver for the call shouldn't be live while its arguments are worked out, and nothing it gives back holds a reference (`Bounds` is plain numbers). Putting the argument in a `let` first works, as `std/gpu/ray/ray.som` does. Also reported only by the corpus' `the_standard_library_checks`: `som run` of a program using that std code compiled and ran without a word (2026-12-04).
  Fixed (2026-12-06): a temporary that won't be read again lets its loans go (`7-borrowcheck/src/liveness.rs`). `ray.som`'s binning joins `sizes.get(b) else continue` in place.
- [x] **A `&mut` taken out of an optional field stays borrowed by a call whose result holds no reference.** In `It::next` below, `c.find()` gives a `usize?`, yet `c.last(slot)` is "cannot borrow `**c` as mutable because it is also borrowed as immutable". The same two calls on a `&mut C` parameter (`plain`) are fine. It's what a query iterator holding `&mut Column<T>?` does: find the next slot, then give its value to change (`packages/ecs/query.som`, `QueryMutWith::next`); a `loop` that skips slots and `return`s from inside fails the same way (2026-12-11).
  ```som
  struct C { xs: List<i32> }

  impl C {
      fn find(&self) -> usize? = if self.xs.len > 0 { 0 } else { none };
      fn last(&mut self, i: usize) -> &mut i32? = self.xs.get_mut(i);
  }

  struct It { c: &mut C? }

  impl It {
      fn next(&mut self) -> &mut i32? {
          let c = &mut .c else return none
          let slot = c.find() else return none
          c.last(slot)                 // error: `**c` is still borrowed by `find`
      }
  }

  fn plain(c: &mut C) -> &mut i32? {
      let slot = c.find() else return none
      c.last(slot)                     // fine
  }

  fn main() -> i32 {
      let mut c = C { xs: List::empty() }
      c.xs.push(4)
      let mut it = It { c: &mut c }
      let r = it.next() else return 1
      *r
  }
  ```
  Fixed (2026-12-11): a call given a `&C` was taken to maybe store something through it, because `c` holds the `&mut` of a reference it was reborrowed from, so the shared loan went to `.c` and lived as long as `c`. Only an argument with a `&mut` in it can be written through (`has_mut_ref`, `7-borrowcheck/src/lib.rs`). Test: `borrow_check/shared_reborrow_given_to_a_call_ends_with_it`.

### Missing "som does it like this" hints

Rust users hit these first; give them the same treatment as `const` → `@const`, `Vec` → `List`, `or` → `||`:
- [x] `out` (and other reserved words) as a name: "expected identifier, found `out`" should say it's a keyword. It made me think `let mut` didn't exist.
  Done (2026-12-07): `out` is a name wherever it can be one; a keyword where a name goes says "`match` is a keyword, so it can't be a name".
- [ ] Tuples (`(i64, i64)`, `let (a, b) = …`): plain parse errors. Suggest a struct.
- [ ] `Result` / `Ok` / `Err` / `?`: "cannot find type" or parse errors. Say what to use instead.
- [ ] Char/byte literals (`' '`, `b' '`): "expected an expression". Say how to write a byte.
- [x] Match guards (`pat if cond`): no explanation that they don't exist.
  Fixed (2026-12-06).
- [ ] `Vec::new` doesn't get the `List` hint that `Vec<T>` gets.

### Faded hints

- [ ] The needless-cast hint is wrong in `example/life` (`main.som:66`): removing the faded ` as u32`
      leaves `Random::new` with no overload that fits. A cast that picks an overload is needed.
- [ ] Unused variants count being matched as used; Rust counts only being made. A variant only
      matched is dead too, unless made by `as` from a number or by reflection.

### Diagnostic wording

- [x] Bounds proof: "`t.len - 1` is only known to be at most `t.len - 1`" is a tautology. The suggested guard `if t.len - 1 < t.len` makes sense only to the prover; suggest `if t.len >= 2`.
  Fixed (2026-12-08): "`t.len - 1` goes below 0 unless `t.len >= 1`", check `if t.len >= 1`; `t[t.len]` says where the last
  element is, with no check or `get` offered; a `@require` false of what's given, `2 + 3 <= 4`, says so, with an array
  written out's `.len` as its number.
- [ ] A `PLUS =>` pattern when `@const PLUS` is in scope: the unreachable-arm error is right, but should say that `PLUS` binds a new name and doesn't compare against the constant.
- [ ] Integer widths: `usize < i64` says "no such operation"; suggest `as`.
- [ ] Root cause last: "cannot infer the type of `Map::empty()`" was printed after the 8 errors it caused.
- [ ] Identical errors aren't collapsed (7× `const` → `@const`).
- [ ] The "expected a type" list says `str`; the type is `string` everywhere else.
- [x] Bounds proof can't see that a string literal's length is known (`let s = "abc"; s[1]`).
  Fixed (2026-12-06).
- [x] No `|=`, `&=`, `^=`, `<<=`, `>>=`: `trail |= bit` is "expected an expression" at the `=`. Add them, or at least say `trail = trail | bit`. Done (2026-12-07): `|=`, `&=`, `^=`, `<<=` and `>>=` are two tokens side by side, as `<<` is (`bitwise_assignment`). Test: `bitwise/assign_in_place`.
- [x] Prover: `1 << k` isn't known to be at least 1 (for `k` below the width), so dividing by it asks for an `if … != 0` guard. Shifts of a nonzero constant should carry their range. Fixed (2026-12-08): a shift carries a range.
- [x] Explicit generic arguments must all be given: `size<16>(x, f)` for `fn size<N: usize, T, F>` fails with "`16` is a value, not a type" before "takes 3 type arguments, but 1 was given". Allow giving the leading ones and inferring the rest, or at least say that first.
  Done (2026-12-11): fewer may be written, placed as a type's are: a variant to its enum's parameter, a value to the next value parameter, a type to the next type parameter; the rest are worked out. Test: `generic_functions/leading_type_args_rest_inferred`.
- [ ] `first += mesh.triangles` (a `u32` plus a `usize`) suggests `(first += mesh.triangles) as u32`, a cast of the assignment: it should suggest `first += mesh.triangles as u32`.

### Ergonomics

- [ ] `Map.get` returns `&V?`, so a word count needs `*(counts.get(&w) else &0)`.
- [ ] `print` has no newline (fine, `println` exists); ignoring a `bool` result (`acct.withdraw(30);`) gives no warning.

## Parallelism (deferred, 2026-11-20)

Multicore CPU loops: a scoped fork-join `som::parallel` library on closures, made safe by the
borrow checker. Skipped for now in favour of GPU kernels; the pieces marked (shared) are
needed by the `@gpu` work too.

- [x] Counting owners: `retain`/`release`/`owners` of a `*usize`, atomic only in a program with threads (`Mir::threaded`, which nothing sets yet), as `string` counts its copies.
- [ ] More atomics (`load`/`store`/`fetch_add`/`compare_exchange`), once something in som needs them: the pool is C and has its own.
- [ ] `std/thread`: spawn/join on pthreads, `CreateThread` under `@if WINDOWS`; core count via `sysconf`/`GetSystemInfo`.
- [ ] Pool + `parallel::for_each(items: &mut [T], f)` / `parallel::range`: chunks taken from one atomic counter, caller thread joins in, waits on a join counter. Scoped: returns only after every task ends, so lexical loans need nothing new.
- [ ] Each instance becomes a C `void chunk(void *env, size_t start, size_t end)` with the closure inlined, so clang can vectorize it.
- [ ] `panic` on a worker: record the first, stop handing out chunks, raise it again on the caller after the join.
- [ ] Safety: a `Parallel` auto-trait (all fields `Parallel`; not `Rc`, whose count isn't atomic and is copied by `Share`; not `*T` unless opted in). One trait, not `Send`/`Sync`, while all work is scoped.
- [ ] Safety: a closure that must be `Parallel` may not write what it captures; suggest `parallel::sum` or writing into the element it's given.
- [ ] Safety (shared): functions unsafe on a worker (non-reentrant libc, future `static mut`) inferred over the call graph, reported with the chain, like `driver/src/targets.rs`.
- [ ] Reductions `parallel::sum`/`map_reduce` with fixed-size chunks combined in a fixed tree order, so results are bit-identical on any core count (replays, lockstep netcode).
- [ ] Port `example/raytracer` to render rows in parallel; later an n-body/particles example.
- [ ] **A closure that owns what it captures**, for `task::run(() => build_tile(id, ground))` beside `task::run(Tile { id, ground }, build_tile)`, which needs a struct
      for each kind of task. A closure lends what it captures, so it can't outlive the function that made it. No keyword such as Rust's `move`: the parameter would say it takes
      an owning closure, and what's captured moves in, so using `ground` afterwards is the usual "used after it was consumed". Useful for callbacks and stored closures too.
      `@task build_tile(id, ground)` needs no struct, so what's left is a task of a few statements, and stored closures.
- [ ] **`items[index] = item * 2` in a `@parallel for item, index in items`**: safe, as no two values share the place `index`, so that one place could be allowed, read as `*item`. Any
      other place of `items`, `items[index + 1]`, stays refused, to read too: another core may be changing it.
- [ ] **`--profile` says which loops could run on every core**: a `for` that took long, and whose items don't need each other, with the `@parallel` or
      `parallel::map` it would be as a fix. An item may only change its own place (`heights[i] = …`) or be pushed in order (`list.push(make(i))`); not add up floats,
      read another item, leave the loop early, print, or call C, in the functions it calls too. Needs what each function changes to be known.
- [ ] **Run such loops on every core without being asked**, behind a switch, once those suggestions are always right: measured on tria, before it's a default. A
      short loop pays for finding out it's short, every program counts owners as one with threads, and one `println` more makes a loop slow without a word.

## Shaders (2026-11-20, see docs/shaders.md)

`@fragment` and `@compute` → WGSL via `gpu::shader(f)`/`gpu::kernel(f)`, running through the `wgpu` library (`packages/wgpu`). GLSL and the raylib adapter were dropped 2026-11-23.

- [x] `@if GPU`: GPU as a system, `som::gl` built-ins, availability over the call graph, GPU copies in lowering (2026-11-20).
- [ ] A generic function without a written return type whose body ends in a per-instance `@for f in T` can't be called as a statement ("cannot infer the type"); write the return type.
- [x] `@if` as a value (`@if GPU { gl::sin(x) } else { c::sinf(x) }` as a function's tail); std now writes `return` in both branches.
  Fixed (2026-12-06) for a function's tail: see the CUI item.
- [ ] `@if GPU || WINDOWS`: mixing the GPU and OSes in one condition isn't understood (it's treated as an ordinary `@if`).
- [x] Shader-friendly std (2026-11-21): `Vec2`–`Vec4`, `vec2`/`vec3`/`vec4` (also `vec4(rgb, a)`), `.r .g .b .a .rgb`, `dot`/`length`/`normalized`/`mix`/`clamp`/`abs`/`min`/`max` on `f32` vectors, trig as `f32` methods; all GLSL's own in shaders.
- [x] `0.5 * v`: a built-in type can implement an operator when the other side isn't built in (2026-11-21).
- [x] `-x` through a `Negate` trait; `Vector<N, f32>` has it (2026-11-21).
- [ ] Scalar `f32` methods in shaders (`x.clamp(…)`, `x.sin()`) are still calls to translated std functions, not WGSL's directly.
- [x] **`[0 as u32; DEPTH]` in a shader is "the GPU has no `i128`".** The literal before `as` is taken as an `i128` instead of the type it's converted to; on the CPU it's fine. `std/gpu/ray/ray.som`'s walk writes `let mut stack: [u32; DEPTH] = [0; DEPTH]` instead (2026-12-04).
  Fixed (2026-12-06): a literal that fits the type it's converted to is of that type.
- [ ] **A closure in a shader can't capture a buffer.** One capturing a `&gpu::Buffer`, or a struct holding one, is "the GPU has no a `&Buffer<Instance>` inside a struct" (the wording's off too: "no a"). A closure's captures are a struct, and a reference to a buffer can't be in one, though a function taking it as a `&` parameter is bound. `std/gpu/ray/ray.som` passes the scene to its closures as a parameter instead, `(scene, item, far) => …` (2026-12-04).
  Partly fixed (2026-12-19): a shader or kernel that captures a closure and calls it, `light(x)`, as a kernel given `L is fn(Vec2i) -> Vec4` does in `post::Exposure`, with the closure capturing `&gpu::Image`s. It was "the host can't give the GPU `light`": `uniform_leaves` (`6-lower/src/uniforms.rs`) went into a closure only at the top, and dereferenced lent captures only there; and the shader's `own_struct` left a closure out, so its handles weren't bound by their path. Now a closure is gone into at any depth, as a struct is, and its lent captures are what they refer to. Corpus: `shaders/a_shader_closure_calls_a_closure_it_captures`; `post/tests.som` runs one on a GPU. The case above, a closure capturing a struct that holds buffers, is not looked at again.
- [ ] **A kernel can't capture a `&` to a struct of buffers.** In `fn check(traced: &ray::Traced) { gpu.fill(&mut seen, (p) => traced.trace(…)) }`, it's "`Traced::trace(…)` is given a buffer that isn't one captured"; capturing the struct itself, where it's owned, works. `example/raytrace` fills its picture in `main` because of it (2026-12-04).
- [ ] `@vertex` shaders, and drawing a vertex+fragment pair (meshes).
- [x] Textures: `gpu::Texture` uniforms → `sampler2D`, `t.sample(uv)`, raylib adapter binds them (2026-11-21).
- [ ] Sampling on the CPU (a `Texture` holding pixels), so shaders using textures can be tested there.
- [ ] Building a `Texture` inside a shader reports "kept in a variable" rather than something more specific.
- [x] Structured control flow (`structure.rs`): `if`/`for (;;)`/`break`/`continue`; `switch` loop only as a fallback (2026-11-21).
- [ ] Breaking out of two loops at once still falls back to the `switch` loop: use a flag variable instead.
- [x] `gpu::Shader<U>` (GLSL + uniform names + allocation-free `each`), `@name(f)`, `glsl(f)` at run time, raylib adapter in `example/shader/raylib_shader.som` (2026-11-21).
- [ ] Uniform structs need `pub` fields, since `Shader::each` reads them from std. Decide whether `@for f in T` copies may read private fields (reflection privilege).
- [ ] **An enum can't be a uniform.** A shader closure capturing a `Copy` enum with numbered variants (`post::Tonemap`) is "a uniform can't be a `Tonemap`", and an `impl From<&Tonemap> for gpu::Uniform` doesn't help, since the list of what a uniform may be is fixed. Such an enum could go as its `u32` and be matched on the GPU. `packages/rndr` captures `tonemap as u32` and makes it again in the shader with `Tonemap::numbered` (2026-12-10). Again for `scene::Clouds::technique` (2026-12-19): held as the `CloudTechnique`'s `i32`, with `technique()` and `with_technique` giving the enum, as `Sky::kind` holds a `SkyKind`'s. Writing the `impl From` makes it "the host can't give the GPU" go away and the error turn into "a uniform can't be a `Sky`", on the struct holding it, which is worse.
- [x] `u32` uniforms (2026-11-23).
- [ ] A shader without uniforms can't use `Shader::fragment` (its signature bound takes `&U`): add a form for `fn(Fragment) -> Vector<4, f32>`.
- [x] Native vectors: `[T; 2..4]` and `Vector` are `vecN`; std's vector ops are GLSL operators (2026-11-21).
- [x] Every shader is checked (and `--emit glsl` writes it) whether or not `@glsl` asks for it.
- [ ] A local named `shader` hides `gpu::shader` for `@shader(f)`; write `gpu::shader(f)`.
- [ ] Generated names are long (`som_data_Vector_4_f32`); shorten where unambiguous.
- [x] WGSL emitter (`gpu::wgsl`, `--emit wgsl`, checked by naga) and a wgpu-native + SDL3 host in `example/wgpu` (2026-11-22).
- [x] Compute kernels (`gpu::kernel`, `@compute`, `gpu::Buffer<T>` read with `get`, `mem::size_of<T>()`), and a `Kernel` in `example/wgpu` running the Game of Life (2026-11-22).
- [ ] Pass a `gpu::Buffer` to a function on the GPU: specialise the function per buffer, until naga takes `unrestricted_pointer_parameters`.
- [ ] Kernels writing more than their own item (scatter, atomics), or more than one buffer; 2D dispatch for images.
- [ ] A `gpu::Buffer` on the CPU (holding its items), so kernels using `get` can be tested there.
- [x] The wgpu host as a library, `packages/wgpu`, found by `use wgpu;` through library roots (`$SOM_PATH`, then `libs/` beside std), with input, frame time, alpha blending and a `Painter` (rects, circles, a 5x7 font of its own) (2026-11-23).
- [x] The shooter, `example/wgpu` and `example/life` on `wgpu` (2026-11-23).
- [ ] The shooter runs at ~30 fps on a high density screen (4x raylib's pixels): draw the halls at a lower resolution, or in one pass with the HUD.
- [ ] Each `Shader::draw` is its own render pass and submit: batch a frame's draws.
- [ ] The `wgpu` library's window is macOS's (a Metal layer); Windows and Linux surfaces.
- [ ] The font's `g`, `p`, `q`, `y` have no room below the line.
- [ ] Libraries: no versions or dependencies yet, just folders found by name.
- [x] `Matrix<C, R>` with the sizes in the type (`Matrix<K, R> * Matrix<C, K>`), `Mat4` transforms, matrices as uniforms (2026-11-23).
- [ ] Matrices on the GPU are std's loops, not WGSL's `matCxR` and its `*`: once `@wgsl("…")` says how a std function is written in WGSL, use the native ones.
- [x] `@vertex` with a struct of the program's own passed to the fragment shader (`gpu::Vertex<S>`), `wgpu::Mesh`/`Material` with a depth buffer, `example/spheres` lit by Cook-Torrance (2026-11-23).
- [ ] Vertex shaders written as closures (lowering marks a shader closure's stage `Fragment` unless it's a kernel).
- [ ] Instancing, more than one vertex buffer, `u16` indices, back-face culling, MSAA.
- [x] Early `return`s (in an `if`, in a loop) and `for` with `break` are laid out as `if`s and loops, not the jump table; `tests/wgsl.rs` fails on any corpus shader that falls back. The shooter went from ~30 to ~56 fps (2026-11-23).
- [ ] Shaders are translated from MIR before the optimizer runs: copies (`t20 = t19; ret = t20;`), constants left unfolded (`5u + 1u`, `1.0 / 3.1415927`), a wrapper per std math method (`f_som_f32_max` around `max`). The GPU's compiler cleans these up, but the WGSL is 2-3x longer than it needs to be.
- [x] Uniforms are read where they are (`som_u.glyphs[i].x`, a matrix column `som_u.model[i]`): the shader's `&U` isn't passed, and a function given a `&` into the uniforms gets a copy of its own reading them in place (`f_halls_u`). Only copying a whole struct of them into a variable still makes it (2026-11-23).
- [ ] The uniforms both stages of a `Material` take are all declared in each, used or not.
- [ ] `front_facing` for a fragment shader taking what's passed on (`@builtin(position)` is `gpu::pixel()`, 2026-12-18).
- [ ] Imported C enums whose variants start with a digit keep their whole name (`WGPUTextureDimension::WGPUTextureDimension2D`).
- [ ] `static const` flags in headers (`WGPUBufferUsage_Uniform`) aren't imported; the wgpu host writes them out.
- [ ] Closures can't change what they capture, so the wgpu host packs uniforms through a raw pointer.

From writing `example/shooter` (a raycasting shooter, 2026-11-21), what made shaders harder than they should be:

- [x] A texture uniform before other uniforms shifted the later fields' indexes (translator panic); `Vec4` lost `.r` to a doc comment in std.
- [x] One level for both sides: `gpu::Grid` (CPU cells, loaded as a texture), `gpu::Cells` for `Grid` and `Texture`, so one generic `raycast` serves the game and the shader (2026-11-21).
- [x] Uniform arrays of `f32` vectors (`[Vec4; 8]`, `Uniform::Vectors`): the shooter draws every monster in its one pass (2026-11-21).
- [x] raylib adapter: `shader.fullscreen(&u)`, `shader.draw(rect, &u)`, `load_grid`/`unload_grid` (2026-11-21).
- [x] Uniforms nest the program's own structs (`camera: Camera`), set field by field through `@for f in @leaves(U)` (2026-11-21).
- [x] Uniform arrays of numbers (`[f32; 16]`, `[i32; 16]`) and `i32` vectors, `Uniform::Numbers`; `From<&[f32; N]>` picks with `@if N >= 2 && N <= 4` (2026-11-21).
- [x] A texture in a nested uniform struct: declared as `<Struct>_uniform` with its sampler, made without it, read as `material.image` (2026-11-21).
- [x] Shaders as closures: captures are the uniforms (`gpu::Shader::closure`, `RaylibShader::empty()` + `fullscreen(closure)`); `gpu::each_uniform`'s body is written by lowering for each struct or closure, names and all (2026-11-21).
- [ ] Arrays of structs as uniforms; a texture in a struct the uniforms hold twice.
- [x] A shader closure's parameter type is inferred, `(frag) =>`: `RaylibShader::empty()` is in an impl bounded by `U is fn(Fragment) -> Vector<4, f32>`, which gives `U`'s variable that signature (2026-11-22).
- [ ] Calling `each` with the old two-parameter callback says "can't match an unknown type" about the `match` inside, not that the callback takes three.
- [x] Capturing `g` (which doesn't copy) in a shader closure: the error names the parts it reads that copy, `let camera = g.camera;` (2026-11-22).
- [x] Disjoint captures, for every closure: one reading `g.camera` of a `g` that doesn't copy captures `g.camera` (the shortest part read that copies, else what's read, lent), so `g` can change while the closure lives. typeck works out the parts (`ClosureSig::captures`, `uses`); lowering reads each from its place (2026-11-22).
- [ ] `@leaves` decides "the program's own struct" by name while parsing; two structs with one name in different modules (neither the field's) aren't gone into.
- [ ] `Grid` cells are 0 to 255 (a pixel's red); wider values would need a float or integer texture.
- [x] Printing a `Vector` (`"{v}"`) panics in lowering ("no implementation of trait method `display_len`") rather than saying it can't be shown.
  Now "can't be written into text" (2026-12-06).
- [ ] Captured variables as uniforms (`gpu::fragment((frag) => … g.pos …)`) would remove the uniforms structs altogether.
- [ ] `i32` has no `min`/`max`/`clamp`.

### Found making tria's tavern example (2026-12-23)

- [ ] **The fix for `-> void!` doesn't compile.** `fn room(kit: &mut Kit) -> void!{` says to remove `-> void`, which leaves `fn room(kit: &mut Kit) !{`, and that is "missing `{`: expected an opening brace for the block". A function that gives nothing and can fail is `-> !{`: the fix should remove only `void`, and the second error (`missing {`, at the `!`) shouldn't be there with the first.

### Found making `@draft` (2026-12-23)

- [ ] Dropping a long chain of `Rc`s, each holding the next, overflows the stack: 100,000 nodes are fine on the main
  thread, 300,000 crash. Expected: dropped in a loop. `Rc::drop` (and `Arc`'s) could count how deep it is, per thread, and past
  some 1,000 put the box and the function that drops it in a queue the outermost one empties. That's a thread-local in the C
  runtime, the same in `8-comptime`, and a few instructions more each time a last `Rc` goes.

### Found making the docs site (2026-11-29)

- [ ] **Web shaders may be invalid after `append to a string in place`.** Built with that change (then uncommitted), every web build's shader failed in Chrome: "Invalid ShaderModule", with an empty log, `example/life` too; built without it, the same programs ran. Check that WGSL text made by appending is whole.
- [ ] `Gpu` draws a closure over the whole window, `gpu.fullscreen(closure)`, with nothing to keep; over part of it, or a `@fragment` function with a struct of uniforms, still needs a `Shader` and `shader.draw(&mut gpu, …)`. A `gpu.draw(x, y, width, height, closure)` would make those as simple.

### Sending only what changed (2026-12-04)

- [ ] `gpu.write_at(buffer, offset, items)`: copy `items` into a buffer from item `offset`, not
  only from its start. Then any program can keep data that doesn't change at fixed places and
  re-send only the part that does, as `ray::Traced` does: a scene's own tree goes in room kept
  ahead of the meshes, and `gpu.write(&mut traced, &scene)` re-sends only that each frame
  (384 kB down to 0.9 kB).
- [ ] Have a data structure do it on its own: `gpu::Synced` sends the whole array whenever its
  `version` changed. Have it, or a growable `gpu::Mirrored<T>` like a `List`, note which items
  changed since the last send (a range, or a few) and send only those through `write_at`.
  A `ray::Scene` could then keep its meshes' part as it is and send only the top.

- [ ] **wgpu: subgroups** (2026-12-28): the threads the GPU runs in step (often 32 on NVIDIA) adding up or comparing values without going through memory. Nothing uses them. wgpu-native
  has them on Vulkan and Metal (`WGPUNativeFeature_Subgroup`, `_SubgroupBarrier`), browsers as their own `subgroups` feature.
  - som: `gpu::subgroup_add`, `subgroup_min`, `subgroup_max`, `subgroup_any` and the like, written as WGSL's, and allowed where naga checks a shader (`crates/compiler/shader/src/validate.rs`).
  - `wgpu`: ask for the feature in `open_device`, and say whether the GPU has it, as `gpu.chooses_draws` does. Its size differs between GPUs, so a kernel has to be right at any.
  - For: lists built through an atomic counter (particles alive, clusters in view), sums and extremes over many pixels, steps skipped where no thread needs them. Measure one of those first.

## Errors (2026-11-24, see docs/errors.md)

- [ ] What closures fail with: "anything" for now. Track a closure's set like a function's,
      and a generic function's over what its function parameters fail with.
- [ ] `fail Wrapper<i32> { .. }`: a `fail` arm for a generic error type. The `any` it's
      held in can tell them apart now; the checker's sets key kinds by struct only.
- [ ] Taking the value out of a failure in a `fail` arm; it's lent now.
- [x] `e.is<T>()` on `Error`: method calls with type arguments don't parse.
  Fixed (2026-12-06): they parse now (`Ast::method_type_args`).
- [ ] `Display` for an error type takes `display_len` and `display`: a shorthand for "shown as
      this string" would make error types one line.
- [ ] Missing `fail` arms for an enum nothing matches list every variant; a long enum makes
      a long message.

## Files (2026-11-25, see docs/errors.md "Files")

- [ ] `eprint`/`eprintln`, and stdin/stdout/stderr as `File`s.
- [ ] `remove`, `rename`, `list_dir`, `make_dir`.
- [ ] `lines()` stops at a read error as if the file ended; give `string!` items, or check
      `ferror` after.
- [ ] Closing in `Drop` ignores `fclose`'s result; `write` flushes, so only a failure at
      close itself is lost.
- [ ] Paths are bytes as given: on Windows `fopen` reads them in the ANSI code page, not
      UTF-8 (`_wfopen` needs a UTF-16 conversion).
- [ ] `read_all` copies byte by byte through a `List<u8>`: read straight into the string's
      memory.

## any (2026-11-24, see docs/any.md)

- [ ] `Rc::new(Five {})` where a `Rc<any Size>` is expected: the expected type doesn't reach a
      generic call's arguments, so `T` is `Five`. Written in two steps for now.
- [ ] `value as any Trait`, to make one where nothing expects it.
- [ ] Traits building on others with methods (`trait IndexMut: Index`), and with associated
      types (`dyn Iterator<Item = i32>`): not allowed yet.
- [ ] Methods taking `self` by value: could take the value off the heap; not allowed yet.
- [ ] Asking which type an `any` holds (`d.is<T>()`, a `match` on it): only `fail T` arms do.
- [ ] Calling straight to the method where only one type ever reaches an `any`.
- [ ] A `T` where an `any Trait?` is expected isn't made one.

Found along the way, not from this work:
- [ ] The whole corpus run (2026-11-29, with colour spaces): one case failed, not yet looked at; and a first run had a burst of failures in `codegen` and `conditions` that passed when run again, so something is flaky under a full parallel run.
- [ ] `som-cli` tests are stale: builds go to `.build/`, and clap words a bad `--emit` value
      itself (3 failures).
- [ ] `som_optimize` `functions_used_as_values_stay` and the LSP's
      `a_library_used_from_two_files_lists_its_functions_once` fail.

## Distinct types and aliases (2026-11-29, from colour spaces as a typestate)

Found making `Color`'s typestates, alpha and colour space; each worked around in
`std/data/color.som`. (A `LinearColor` alias it needed then went once type arguments could be
matched to parameters by their enum: `Color<Linear>`.)
- [ ] `impl` on a type alias: `type Light = Color<Linear>; impl Light { … }` says "cannot
      find struct `Light`"; the block has to name what it aliases.
      The same for a trait: `type Transmittance = gpu::Texture<Vec4, gpu::Half>; impl Air for Transmittance`
      (2026-12-19, `packages/rndr/scene/sky.som`, which names the texture type instead).
      A trait's impl too: `impl Code for Vec3` says "`Vector` takes 2 type arguments, but 0
      were given"; written `impl Code for Vector<3, f32>` (2026-12-18, corpus
      `distinct_types/impl_per_instance.som`).
- [ ] Defaults for a plain alias's parameters: `type Light<A: Alpha = Opaque> = Color<A, …>`
      still wants its argument ("takes 1 type argument, but 0 were given"), as a distinct
      type's don't.
- [ ] Associated constants for one instance: `BLACK` in both `impl Color` and
      `impl Color<Linear>` is "defined more than once", constants being kept per type rather
      than per instance. Lighting writes `linear(0.0, 0.0, 0.0)` for now.
- [ ] Two of a distinct type with different arguments in an operator (`light + colour`) say
      "to give it `+`, implement `Add` for the type"; say that the arguments differ, and how to
      convert (`to_linear`, `to_screen`).
- [ ] An operand that failed is then reported again where it's used: "cannot convert
      `{unknown}` to `Vector<3, f32>`" after the `+` above. Errors shouldn't cascade.
- [ ] A name two `use`s bring in is picked silently: with `use som::gpu;` and `use wgpu;`,
      `Shader::empty()` went to `som::gpu`'s (then named `Shader`, now `Compiled`) and said
      "cannot find function `Shader::empty`". Say it's ambiguous, and where each comes from.

## Calls in types (2026-11-29, see docs/compile-time-code.md §4.4b)

`Vector<@channels(A), f32>`, `[T; @f(N)]`: done, and `Color<Translucent>` is built on it.
- [ ] The prover doesn't know what a call in a type gives: in generic code, `cells[0]` of an
      `[i32; @double(N)]` is unproven ("the array's length, `@double(N)`, isn't known here"),
      though `@double(N) >= 1` always. Use the function's `@contract result >= …`, or what it gives
      for each variant of an enum argument. `Color` works around it by writing each channel in
      a per-instance region.
- [ ] A condition with a call isn't settled where a member is used: a member under
      `@if i < channels(A)` is "can't tell `rgb` is there" even for a known `A`. Only
      comparisons settle now; `Color` writes `(i < 3) || A == Alpha::Translucent`.
- [ ] A constant in a generic impl block, `@const N = channels(A);`, isn't allowed ("one value
      for every `A`"); one worked out per instance would read better than repeating the call.
- [ ] Calls can't be given type arguments (`@f<T>(…)`), and a generic function can't be called
      in a type.
- [ ] An error while a call in a type runs uses a constant's wording ("this constant …"), with
      the call only in the trace.
- [ ] The editor knows nothing of them: no completion or hover on `@f(…)` in a type.
- [ ] MIR's display has `Ty::Call` as unreachable, and lowering takes one as not concrete: fine
      while every call is worked out before lowering, but an unexplained panic if one isn't.

## Arrays by enum (2026-12-26)

From tria's `packages/ecology`, where an animal's 32 genes are a `[f32; 32]` that loops go over and code reads by name.

- [ ] **An array with a place for each variant, `[f32; Gene]`:** a map whose keys are all known while compiling. `genes[Gene::Size]`
      needs no check, as every variant has its place; `for x, gene in &genes` gives the variant; its length is how many variants
      there are, and one added makes every literal of it incomplete. Today `Index` only takes a `usize`, so it's
      `.genes.get(gene as usize) else 0.0` behind an `of(gene)`.
- [ ] **What an enum's number can be isn't known where an index is proven.** With `enum Gene: usize { Size = 0, Hue = 31 }` and a
      `[f32; 32]`, `genes[gene as usize]` is "possibly out of bounds", and even `genes[Gene::Hue as usize]`, a constant, is. The
      lowest and highest variant's values bound any `gene as usize`, and a named variant's is its value.

## Tuples and enums shown by name (2026-12-01)

- [ ] A tuple has no `Display`: `"{pair}"` is "can't be written into text". It would show as
      `(1, true)`; needs an impl per arity, as `Copy` has in `std/tuple.som`.
- [x] `for (i, v) in …` doesn't take a tuple apart: only `let (a, b) = …` does.
  Done (2026-12-11): positional, nested, by name (`for (key: k, value: v) in &map`) and before an `if` guard; `let (a, b) = &pair` (and so a loop over `&list`) reads the values through the reference. `zip` gives a `Paired`, not a tuple, so it takes `(first: a, second: b)`. Tests: `for_loops/takes_tuples_apart`, `tuples/let_takes_apart_a_reference`.
- [ ] Tuples go up to 8 values (`Tuple2` to `Tuple8`, written out by hand). An `@for N in 2..9`
      around items that can write a struct's generics and fields N times, or variadic generics,
      would end both the limit and the copies.
- [ ] A struct given where `T is enum` is needed says "`Point` doesn't implement `Enum`"; it
      would read better as "`Point` isn't an enum".

## Facts above variants (2026-12-01)

- [ ] `@contract` above a variant of a generic enum is a parse error: its function would take
      the fields' types, which name the enum's parameters, not the `impl`'s.
- [ ] A fact above a variant is known in a `match` arm, not in `if let`-style tests or
      `let` destructuring of a variant, if those come.
- [ ] An unqualified pattern `Set(register: r, value: v)` resolves to std's `Set` struct,
      not the matched enum's `Set` variant ("`Set { … }` can't match `Op`"); positional
      `Set(r, v)` and `Op::Set(register: r, …)` work. The scrutinee's enum should win.

## Layout optimizations (2026-12-01)

- [ ] Struct layout: fields kept in the order written, so `{ a: u8, b: u64, c: u8 }` is 24
      bytes where `{ b, a, c }` would be 16. Reorder by alignment where C never sees the
      struct (not `extern`, not `@c_type`), keeping written order for what's printed.
- [ ] Spare bits as a niche: `u31` fits in 4 bytes with a bit to spare, so `u31?` could be 4
      bytes, the spare bit saying "none", where `u32?` needs 8. The same for an enum's tag
      in a field's spare bits, and `bool?`, `char?` (above 0x10FFFF).
- [ ] Packing: `u4`s side by side, `{ hi: u4, lo: u4 }` in one byte, as a bit-field, where
      nothing takes a field's address.

## Integers of any width (2026-12-01)

- [ ] `impl u8 { … }`'s methods, `min`, `max`, `pow`, `gcd`, `abs`, are written per width
      (`@for T in [u8, …]`): a `u4` has none. An `impl T where T is Integer { … }` would give
      every width them, if inherent blanket impls existed.
- [ ] `u4::parse` and the like: `parse.som` has `i32`, `u8` and `usize` only.
- [ ] A `u4` is shown through `i128`: dividing by 10 at 128 bits, slower than it needs.
- [ ] `T is Integer` lets generic code convert with `as`; not yet arithmetic on `T` itself,
      `a + b` of two `T`s, without `T is Add`.
- [ ] A user type named `u4` can't be named: the width wins.
- [ ] `@const SIZE = (width: 64, height: 32)` fixes its numbers as `i32` where it's defined:
      `byte % SIZE.width` is "can't apply `%` to `u8` and `i32`", where `@const W = 64`
      takes the type it's used as. A tuple of untyped numbers could too: a fresh number per
      value at each use, the value made again there, as a plain constant is.
- [x] `1.0.mix(dot, t)` of `f32`s: the literal is decided `f64` from its own method before
      its arguments are seen ("expected `f64`, found `f32`"), and `(1.0 as f32)` is still an
      `f64` literal converted, which a shader can't have. A method on a literal could take
      its type from the arguments, as `1.0 + x` does.
- [x] A constant worked out while compiling wraps without a word: `@const PIXELS =
      SIZE.width * SIZE.height` of two `u8`s is 0, where `[0; SIZE.width * SIZE.height]`
      counts 2048. Arithmetic on constants that wraps could be an error, with the fix
      converting first, as a shift past the width is.
      Fixed (2026-12-08): a plain `+`, `-` or `*` going past is `ConstOverflowed`, with fixes
      to `+%` (wraps) and `+|` (stays at the end).

## Semicolons optional (2026-12-03)

- [x] A new line inside `( … )` or `[ … ]` still ends an expression: `(a⏎ - b)` reads `- b` as
      a statement of its own and the `)` is missing. Line breaks should count only outside
      brackets (a `Context` flag cleared in `nested` for parentheses and brackets, not blocks).
- [ ] A closure with a block body still takes its return type from its last line, as functions
      no longer do: `(x) => { f(x) }` gives what `f` gives, `(x) => { f(x); }` gives `()`, so
      dropping a `;` can change its type. Decide whether it gives `()` too, without a written
      return type.
- [ ] The repo's own `.som` (std, libs, tests, example) still ends its lines with `;`, which the
      editor now shows faded everywhere. Strip them, keeping the ones between two statements on
      a line.
- [x] The docs (`docs/tour.md` and the rest) still write `;` and say a block body decides a
      function's return type; now only `= value` does, and a script gives nothing (`io::exit`).
- [ ] `Ast::unterminated` is only written now (the `UnitTail` check that read it is gone):
      remove it, or `keep_unterminated`'s use of it.

## Benchmarking (2026-12-04)

- [ ] `som bench`: run a program a set number of frames (or a `@bench` function a set number of
  times), report mean, spread and change since the last run, and keep the history per target.
  For now `example/raytrace/PERF.md` is kept by hand.

## Found writing the G-buffer libraries (2026-12-05)

What `packages/rndr/gbuffer`, `libs/picture`, `packages/rndr/post` and the render targets in `packages/wgpu` ran into,
and what they do instead. Where a fix wasn't tried, it says so.

- [ ] **Overload resolution doesn't make `&[T; N]` a `&[T]`, or guess a closure's parameter
  types.** `gpu.write(&mut buffer, &[1.0 as f32])` is "no `Gpu::write` fits this call", called
  with `&[f32; 1]`, because `write` has three overloads, though `gpu.mesh(&[…], &[0, 1, 2])`,
  one function, takes the same arrays. `gpu.texture(1, 1, &[colour])` picked the closure
  overload ("can't be called as `fn(i32, i32) -> …`"), and `gpu.texture(1, 1, (x, y) => c)` is
  "ambiguous call … cannot determine which overload". `packages/rndr/post` fills its one-item buffer with a
  kernel instead of writing it; `packages/rndr/gbuffer` writes `(x: i32, y: i32)`.
  Half done (2026-12-11): `&[1.0, 2.0]` written out, not yet an array, fits a `&[T]` overload of what it holds (`List::from(&[…])`, `Hasher::write(&[1, 2])`). Test: `overloading/borrowed_array_written_out_picks_the_slice`. The closure half is still open.
- [ ] **The prover doesn't know the length something was made with.** `Atomic::add(1, …)` is
  "can't tell `1 < sums.len` holds here" for `sums` made by `gpu.atomics(2)` and kept in a
  struct. `packages/rndr/post` guards with `if 1 < sums.len { … }` and reads its one-item buffer with
  `clamped(0)`. A fact on the call that made it (`.len == len`) might carry it; not tried.
- [x] **A count that's an invariant of a struct isn't known to the prover.** In `Rendered`,
  `views: [V; MOST_TARGETS]` with `count <= MOST_TARGETS`, `views[i]` for `i in 0..count` is
  "possibly out of bounds"; `packages/wgpu` loops `for i in 0..MOST_TARGETS if i < count`. The same
  for an index a function returns into a list it searched (`rendered.as_slice()[at]`):
  `rendered_for` returns the item itself. A struct `@contract` (`count <= N`) or a result that
  says "below `list.len`" may be what to use here; not tried.
  Works (2026-12-08) where the struct says it: `@contract .count <= MOST_TARGETS` (`invariants/count_below_an_array_length`);
  `packages/wgpu` doesn't say it yet.
- [x] **No assignment through a list or slice index.** `list.as_slice_mut()[i] = x` and
  `…[i].field = x` are "cannot assign to this expression: expected a variable, field or
  dereference" (an array's `self.buffers[at] = b` is fine). `packages/wgpu` loops `for r in
  list.as_slice_mut() if r.image == id { r.drawn = v }`, which scans for what it could index.
  `IndexMut` for `List` and slices?
  Fixed (2026-12-06) in the checker: `list.as_slice_mut()[i] = x` is a place now; the prover still wants the index known below the slice's length.
- [x] **`Array<T, N>` isn't `Copy` when `T` is**, so a struct holding one can't be (`impl Copy
  for Rendered {}`: "`textures` is a `Array<WGPUTextureImpl, 8>`, which is moved, not copied"),
  and a list of them can't be searched by value. `Rendered` keeps `[T; 8]` and a count instead.
  No longer happens (checked 2026-12-11): a `Copy` struct holding `[H; 4]` of a `Copy` struct, or of an `extern struct` handle, is accepted.
- [ ] **`get` on a list or slice of things that don't copy gives two errors for one mistake.**
  `let name = glass.get(i) else continue` with `string`s is "cannot copy `string` out of the
  array", and `*name` after it "cannot dereference `string`"; its hint, `get_ref`, fixes both.
- [ ] **A conditional import with an empty first branch fails to parse.** At the top of a file,
  `@if WEB { // only a comment } else { use extern "SDL3" from "SDL3/SDL.h"; }` is "expected
  identifier, found `extern`", pointing at the `use extern` of the `else`: misleading.
  `@if !WEB { use extern … }` works (`libs/picture`), and so does `packages/wgpu`'s, whose first
  branch isn't empty. Not narrowed further.
- [ ] **A closure ending in a call that gives a value fails with no hint about `;`.** `gpu.each`
  wants `()`, and `sums.add(1, n)` as its last line (it gives the old value) is "expected `()`,
  found `u32`". `sums.add(1, n);` is fine, which the message could say. This is the "block body
  takes its return type from its last line" item under "Semicolons optional" again.
- [ ] **Matching an optional.** `match hit { some(h) => …, none => … }` is "`some(h)` can't match
  `Hit`" (the value is a `Hit?`): it names `Hit`, not `Hit?`. `let h = hit else …` and `if hit {
  hit.t }` work, and it's not written anywhere which is meant. Say how to match one, and what
  the error should say.
- [ ] **Methods can't be added to a `std` type from a library.** `impl<T> gpu::Image<T> { pub fn
  save_png … }` in `packages/wgpu` is "cannot add methods to `gpu::Image`" (the message is good: "a
  trait of your own can still be implemented for it"). The trait works, `wgpu::SavePng`, but
  its method has to be `pub fn` in the trait to be called as `image.save_png(…)`, or it's "only
  called through `SavePng`". Is an extension form wanted, a method from a library on a type from
  `std`, seen wherever that library is used?
- [ ] **`--profile` instruments every call, C math included.** `example/sponza` makes 2.1 billion
  calls (the BVH build's `fmaxf`/`fminf` and vector helpers), 7 s of work and about 1 min 50 s of
  timing them: a window takes two minutes to appear. Skip leaf C functions and what the C
  compiler would inline, or sample, or start timing at a marked point. I time startup phases
  with `c::clock()` instead.
- [x] **A default method that an impl overrides is ignored when called through an `any`.** With
  `trait Pass { pub fn name(&self) -> string; pub fn wanted(&self) -> bool = true }` and
  `impl Pass for Never { …; fn wanted(&self) -> bool = false }`, `never.wanted()` is `false`, and
  `wanted()` on the same value held as an `any Pass` is `true`: the trait's body runs, not the
  impl's. `docs/any.md` says an `any` holds each method the implementations write. Found making
  `packages/rndr/pipeline`'s `Pass`, whose `runs` and `gpu_ms` are now required methods (every pass
  writes `= true` / `= 0.0`) as the way round it. Those two traits and a `main` that calls
  `wanted()` directly and through a `List<any Pass>` of one `Always` and one `Never` reproduce it.
  Fixed (2026-12-06): an `any` holds a default method too when an implementation could write it (`Typed::held_by_any`). `packages/rndr/pipeline`'s `runs` and `gpu_ms` have their defaults back, and the passes that wrote `= true` / `= 0.0` don't.
- [ ] **A shader closure can't read a buffer through a reference to a struct that holds it, or
  through a variable a call or a `&` gave.** With `let exposure = &frame.exposure`, `exposure.get()`
  (`fn get(&self) -> f32 = .value.clamped(0)`) is "`Exposure::get(…)` is given a buffer that isn't
  one captured", and so is `post::finish(light, exposure_buffer)` for `let exposure_buffer =
  &frame.exposure.value` (or one `frame.exposure.buffer()` gave); an owned local `Exposure`
  captured and `.get()` worked, and so does writing the argument in the closure as a path,
  `post::finish(light, &exposed.value)` with `let exposed = &frame.exposure`, as `&on.traced`
  does. The hint, "give it the buffer the kernel or shader captures, `&cells`", is the rule; a
  buffer should be followed through a plain variable too. `packages/rndr/post`'s `finish` takes
  `&gpu::Buffer<f32>` and `Exposure::value` is `pub` for it.
- [x] **The prover doesn't know `x.max(1)` isn't 0.** `let width = (image.width as usize).max(1)`
  then `i % width` is "dividing by `width`, which might be 0", though `max(1)` is at least 1; only
  an `if width != 0 { … }` around it (or around the whole loop) satisfies it. A `max`/`clamp` with a
  constant lower bound should give the proof of `>= bound`, as a comparison does. Found writing a
  scan of the G-buffer for NaN normals (a degenerate triangle's `flat` was NaN: one pixel on it for a
  frame turned a denoiser's weights NaN across a 125-pixel square; fixed in `packages/rndr/gbuffer`).
  Done (2026-12-07): std's integer `max` and `min` say what they give, `@contract result >= self && result >= other`, which a `let` of one learns. Test: `conditions/divisor_of_max_one`.

## Found porting CUI (2026-12-05)

Running a C UI library (`packages/cui`, `example/cui`) through `use extern "cui" from "cui/cui.h"` and
drawing it with `packages/wgpu`. Each item below was reproduced on its own with a few lines, in a scratch
folder, against `target/debug/som` built from the working tree that day.

### Language

- [x] **`@if` as the last thing in a function isn't its value.**
  ```som
  fn f() -> bool {
      @if WEB { true } else { false }
  }
  ```
  → "this value is unused" on `false`, then "not every path returns `bool`". Both messages
  blame the branches; neither says `@if` isn't an expression there. `@if` should give its
  branch's value as `if` does, or the error should say to assign in each branch. Worked round with
  `let mut on = …; @if !WEB { on = …; } on` (`Gpu::text_input_on`).
  Fixed (2026-12-06): a function with a written return type ending in `@if … else …`, each branch ending in a value, returns it (`settled_tail_returns`). Anywhere else an `@if` is still a statement. `text_input_on` is one `@if` now.
- [x] **A method call can't take type arguments.** `s.make<i32>()` (with `fn make<T>(&self)`) is
  "expected a value, found type `i32`": the `<` is read as less-than. `size_of<T>()` as a free
  function is fine. Found calling `gpu.mesh_raw<Corner>(…)`; with a different name in scope it
  came out as "cannot find variable `Corner`, did you mean `corner`?", which is worse. Worked
  round by typing the binding: `let mesh: wgpu::Mesh<Corner> = gpu.mesh_raw(…)`.
  Fixed (2026-12-06): `s.make<i32>()`, when `(` follows the `>`. `packages/cui` writes `gpu.mesh_raw<Corner>(…)`.
- [x] **Can't assign through a call that gives a `&mut`.**
  ```som
  fn get(s: &mut S) -> &mut S = s;
  get(&mut s).n = 2        // cannot assign to this expression
  ```
  "expected a variable, field or dereference". Hit twice in `packages/cui`: `shared_of(user).cursor =
  …` (`shared_of` turns a C callback's `userdata` into a `&mut`, so this is the usual shape) and
  `slots.as_slice_mut().at_mut(i).live = false`. Both need `let r = …; r.field = …`.
  Fixed (2026-12-06): a field or element reached through a reference is a place, whatever gave it.
  `packages/cui`'s `set_cursor` and `set_text_input_rect` write `shared_of(user).… = …`.
- [ ] **An `extern struct` handle can't be cast or compared.** With `extern struct Handle;` (what
  SDL's `SDLCursor`, CUI's `CuiCtx`, wgpu's `…Impl` come out as): `h as *` is "cannot convert
  `Handle` to `*`", `h == h` is "cannot apply `==`", and `h != null()` the same. The hint offers
  to `implement Eq for Handle`, which has nothing to compare. Needed to tell which cursor SDL
  was showing; worked round with `(&h as *usize).take(0)`. A handle is a pointer: let it `==`,
  and `as usize`.
- [ ] **A raw `*` can't become a `&T`, and the hint doesn't say how.** `let r = raw as &P` is
  "numbers convert with `as`, and so do types with a `Cast` or a `From`". The way is
  `(raw as *P).at(0)`, which `packages/wgpu` uses; the error should suggest it. It matters for C:
  everything a C function returns by pointer is a `*` (see the importer items below).
- [x] **A library and an `extern` of the same name shadow each other, and the error blames the
  wrong thing.** Fixed: an `extern` library's module is `extern::tiny` inside the program (`som_lang::EXTERN_MODULE_PREFIX`), so
  it can't be the name of a library or a module; `tiny::init` still names it where nothing else is
  `tiny`. Tests: `crates/driver/tests/libraries.rs`. What it was:
  ```som
  use tiny from "tiny"                  // tiny/tiny.som: pub fn hello() -> i32
  use extern "tiny" from "tiny.h"       // libtiny.a
  fn main() { io::println("{tiny::hello()}") }   // cannot find function `tiny::hello`
  ```
  `example/cui` hit it as `use cui from "../../libs/cui"` + `use extern "cui"`: "cannot find
  function `cui::Ui::new`, not found in this scope". Report the clash where the second
  `use` is, or keep them apart. (Worked round by naming the library `host`; the demo and sponza
  say `use cui from` again.)
- [x] **A continuation line that starts with a binary operator is a new statement.**
  ```som
  let b = a.min(1.0)
      * 3.0              // cannot dereference a float
  ```
  This is what breaks `example/nbody` (main.som:434 and 671: `let bend = (…).min(…)` then a line
  starting `* (1.0 - …)`). Likely since c432e944 "remove semicolons from examples", which took away
  what ended the first line. The item under "Semicolons optional" fixed it inside `( … )` and
  `[ … ]`; outside them a line starting with `*`, `-` or `&` is still read as a prefix operator.
  Either let a line that can't end there (it starts with an infix-only operator, `*` `/` `%`
  `&&` `||` …, or follows `=`) go on, or make the error say "this line starts a new statement;
  put the operator at the end of the line before".
  Fixed (2026-12-06): a line starting with an operator and a space, `* 3.0`, goes on with the one before; `*p`, `-x`, `&x` written tight start statements (`Parser::line_continues`).
- [x] **A line that starts with `(` is a call on the line before, and the error says nothing about it.**
  The other way round from the item above: a line is *not* a new statement when it starts with `(`.
  ```som
  let colour = lamp.color
  (colour.r * 0.2126 + colour.g * 0.7152) * lamp.intensity   // cannot find variable `colour`
  ```
  is read as `let colour = lamp.color(colour.r * … )`, so `colour` isn't in scope in its own
  initialiser, and the three errors point at `colour` on the second line, not at the `(` that
  made it a call. Found writing `lamp_weight` in `packages/rndr/reallife` (2026-12-05); worked round by
  naming the sum (`let brightness = …`) and ending the expression on a line of its own. Same
  family as the one above (what ends a line, now that semicolons are optional): a line starting
  `(` or `[` after an expression could be a new statement when the line before is a complete
  `let`, or the error could say "this `(` continues `lamp.color` as a call; start the line with
  a `let`, or put the expression in a function".
  Done (2026-12-11): `lamp.color` then `(…)` on the next line ends at the field (see "Found writing the cloth").
- [x] **Proving `0 < capacity` is needed again after every `with_capacity(1)`.** A `mem::Alloc<T>`
  made with `with_capacity(1)` and kept in a struct field needs `if self.shared.capacity == 0 {
  return }` before each `self.shared.at_mut(0)`: the compiler can't carry the capacity through
  the field. Slices and `Alloc` also have different methods for the same thing (`Alloc::at_mut`,
  `put_at`; slices `get_mut`, `set`), so code that moves between them rewrites its accessors.
  Works (2026-12-08) with `@contract .shared.capacity >= 1` on the struct: `S { shared }` keeps what's known of `shared`
  (`invariants/capacity_kept_in_a_field`). The accessors' names are still apart.
- [ ] **Fieldless enums need `@Eq` to use `==`.** The error is clear and offers the fix, so this is
  a question, not a bug: should `enum Cursor { Arrow, Hand }` compare without a mark, as the
  `distinct i32` enums the header importer makes do?

### Standard library

- [ ] **`std/io/env.som` has two `get_env`s that differ only by return type** (`-> string?` at
  line 3, `-> bool` at line 13, which reads `true`/`1`/`yes`). It works by inference, so
  `if io::get_env("X") { … }` is the flag and `let v: string? = io::get_env("X")` the value, but
  it's easy to land on by accident and a call with no expected type is ambiguous. The second
  probably wants its own name (`env_flag`).
- [ ] **The compiler doesn't notice it's older than `std`.** `std` is read from the checkout, so
  a stale `target/release/som` (30 Nov) reported parse errors inside the library:
  `std/builtins.som:23:111` "an `if` that gives a value needs an `else`" and `std/error.som:18`
  `any Display` "missing `,`". Nothing says the binary is out of date. A stamp of the compiler
  that wrote or last checked `std` would turn that into one line.

### Header importer (`use extern "x" from "x.h"`)

- [ ] **Pointers a C function returns are untyped `*`; the ones it takes are typed.**
  `cui_get_draw_data -> *` and `cui_theme_get -> *` (`const struct X *`), while a parameter of the same
  type is `&CuiCtxDesc`. Inside a function-pointer field `get_clipboard: fn(*) -> *` a `const
  char *` is `*` where `cui_get_clipboard_text -> cstr` for the function. Returns of
  `const struct X *` / `struct X *` could be `&X` / `&mut X`, or at least a `*X`, so the caller
  doesn't cast (`(p as *CuiDrawData).at(0)`).
- [ ] **`struct cui_theme` isn't in the bindings at all.** It's reached only through a pointer and
  has fixed arrays as fields (`cui_color colors[CUI_TOKEN_COUNT]`, `cui_shadow shadow_resting[2]`);
  `grep 'struct CuiTheme'` on `.build/imports/cui.som` finds nothing, though `CuiDrawData`, behind
  the same kind of pointer, is there. Didn't find which of the two it is. Colours are set by
  offset instead: `(cui_theme_get(ui) as *u32).put(token, rgba)`.
- [ ] **A struct's field docs can end up on the wrong field.** `float width, height; /* default: fit
  content */` documents `width` as "height; /* default: fit content", and `CuiDrawData.width_px` as
  "/// height_px;   /* framebuffer size"; a section banner above the first struct of a group is
  copied onto it twice (`CuiCheckOpts`). Cosmetic, but it shows up in hover text.
- [ ] **Function-like macros are skipped silently.** CUI's API is mostly named-argument macros
  (`cui_row(ui, .pad = 8) { … }`, `cui_button(ui, "x", .variant = …)`), none of which is
  imported, so only the `_begin`/`_end`/`_ex` functions are there. Probably nothing to do but say
  so: a header where most of the API is `#define`s could get a note that they were left out.

### Examples and libraries that don't check (not from the CUI work)

(The `repo::` tests that checked every folder of `packages` and `example` are gone: the examples are moving out.)

Both fail on a pristine copy of HEAD's examples too (checked in a throwaway worktree), but the
binary was built from a tree with an uncommitted change in `crates/compiler/shader/src/body.rs`, so
they may come from that.

- [x] `example/shooter`: "`W as i32` might not fit in a `u32`" at main.som:278, in
  `wgpu::Gpu::open("…", W as i32, H as i32)` (`open` takes `u32`). Now `sdl::Window::open("…", W as u32, H as u32)`.
- [x] `example/nbody`: "cannot dereference `f32`" at main.som:434 and 671; see the line-leading
  operator item above (2026-12-06). Then `gpu::Buffer::get`'s `@require` in 11 places: `clamped`
  for a body's index, a check for a cell's (2026-12-22).
- [x] `example/calculator` (`extern "raylib"` + `use raylib`, now `use extern "raylib"`) and
  `example/cc` (`.share()`, which std's `Share` doesn't make `pub`: copies happen without it),
  found by `repo::examples` (2026-12-06).
- [x] **A library that only a module of another uses was loaded twice** (2026-12-07). With `packages/rndr`'s parts
  using `wgpu` and its root not, sponza failed with "expected `&mut Gpu`, found `&mut Gpu`" at cui's
  `ui.end_over(&mut window, &mut gpu)`. Finding what a library uses (`library_uses`), its own modules
  (`use rndr::realtime`, in `rndr`) were taken for a library and not followed, so what they used wasn't
  among its uses: `rndr` was checked with no `wgpu` before it, and had one of its own, which the program
  then saw rather than cui's. They're followed now; `a_library_only_a_module_of_another_uses_is_one_library`
  in `crates/tools/cli/tests/cli.rs`.
- [x] **`packages/wgpu` didn't check as the root** (`som check packages/wgpu`): every
  `WGPUBufferDescriptor::INIT` and the like not found, the constants made of `webgpu.h`'s
  `WGPU_*_INIT` macros. The file clang works them out from is in the temporary directory, and
  included the header by the relative path it was found at. It's included by its absolute path
  (2026-12-22); `a_macro_making_a_struct_is_its_constant_from_a_relative_path` in
  `crates/driver/tests/headers.rs`.
- [ ] **A header's constants clang couldn't work out are left out silently.** `clang::probe` gives
  nothing if its run fails altogether, so the import is cached without them and each use is
  "cannot find variable". Expected: a run that can't read the header is an error, as it is for
  `syntax_tree`.

### Found putting CUI on the web and chasing a crash (2026-12-05)

- [ ] **No way to build with debug information, and a crash says nothing.** A program that
  segfaults under `som run` ends with "exit 1" and no message (the shell would say 139); its
  buffered output is lost, so nothing it printed before shows either. `som build` has `-O` but no
  `-g`. What worked: `SOM_CC=<script that runs cc -g "$@">`, `som build -O 0 --emit c=out.c`, and
  gdb on `.build/<name>` (`nix shell nixpkgs#gdb`), which gives `file.c:line` in the *generated* C
  (a temp file; `--emit c=` writes the same text to read). That found the sponza crash below in a
  few minutes. Wanted: `--debug` (adds `-g`, and `#line` back to the .som), and `som run` reporting
  "crashed with SIGSEGV" instead of exit 1, and flushing stdout.
- [x] **Assigning to an element of a `zeroed()` array of `string`s drops the zero.**
  ```som
  let mut keys: [string; 6] = zeroed()
  keys[0] = "{a}  {b}"        // drop_som_data_string(&keys.items[0]) on a null string: SIGSEGV
  ```
  This is `example/sponza` `panel` (main.som:695–697; the loop that fills `keys`), and it's why
  `cargo som run` there exits at once: the first frame crashes. An assignment drops what was there,
  and a zeroed `string` has no block to drop. `zeroed()` of anything with a destructor should be
  refused (or give a value whose drop is a no-op), or an assignment into a `zeroed()` place should
  not drop. Until then `[string::from(""); 6]` or a `List<string>` pushed in turn avoids it.
  Fixed: `string`'s `drop` does nothing for a zeroed one.
- [x] **A function that returns `()` can't be given to C as a `void` callback on WebAssembly.**
  Every `()` function is C's `som_unit` (a byte). Called through a `void (*)(…)` pointer that works
  on x86 and arm, and WebAssembly traps in `call_indirect` ("function signature mismatch")
  because it checks the whole signature. Native C callers (CUI's `texture_update`, `set_cursor`,
  …) hid it. Worked round in `packages/cui/libs/cui/host`: C trampolines call som functions that return
  `i32`. The fix is for a function whose address is taken, or any function pointer type returning
  `()`, to be `void` in C, at the call through a `fn(…)` too (a thunk only where the address is
  taken would break som's own indirect calls the other way). The trampolines can go then.
  Fixed (2026-12-06): every function returning `()` is `void` in C, and so is a call through a
  `fn(…)` returning `()` (`function_values/nothing_returned_through_a_pointer`). The CUI trampolines
  are still there: not yet taken out and tried in a browser.
- [ ] **A WebAssembly library's symbols aren't read.** The driver's `object` has no `wasm`
  feature (it needs `wasmparser`), so every member of a `.a` built for wasm32 failed to parse, the
  error was swallowed, and an empty symbol set made the importer drop *every* function of the header:
  `cannot find function cui_column_begin` with the symbols plainly in the archive. I made
  `libraries::read_symbols` say so (`WASM_LIBRARY`) and `check` skip the symbol check for it, which
  lets a header's declarations through and leaves the linker to report a missing one; a C name
  that som snake_cases (`init_window` for `InitWindow`) isn't linked by its som name then. Better:
  enable the feature and read them.
- [ ] **A header import is cached by header and library only.** After the fix above, the web
  build still saw no functions until `.build/wasm32-wasi/imports` was deleted: the cached bindings
  were from the compiler that dropped them. Stamp the cache with the compiler's version.
- [ ] **Importing enum constants works only for the header you name.** `use extern "x" from
  "all.h"` where `all.h` just `#include`s `x.h` gives the functions and structs, and none of `x.h`'s
  enum constants (`CuiThemeMode::Dark` is "not found"). Needed an `#include` appended to the
  vendored `cui.h` instead of an umbrella header.
- [ ] **A second `use extern "x" from "other.h"` for the same library is silently ignored.** Two
  headers of one library can't both be imported; the first wins and the second's items are "not
  found". (An app and a library importing the same library name share one import too, so the
  app's header choice decides what the library sees.) Still so after the namespace change, which
  only stopped it clashing with libraries: it needs the headers' declarations merged, without
  the ones one includes of the other twice, or an error saying so. `packages/cui` still has its
  `#include "cui_host.h"` appended to the vendored `cui.h` because of this and the one above.
- [x] **A bare `as *` at the end of a line takes the next line's first word as its type.**
  ```som
  speed.spark = &frame.times[0] as *
  speed.spark_count = 90        // cannot find type `speed`
  ```
  Found in `example/sponza`'s panel. `as *f32` is "expected `*`, found `*f32`" for a field that
  is the untyped `*`, so the only way is `(&x as *)`. The untyped `*` could end a type only where
  nothing that can start one follows on the same line, or a `*` with no type could be refused.
  Fixed (2026-12-06): a pointer's type has to start on its line. The panel writes `&controls.times[0] as *`.
- [x] **A library whose `extern` block has the name the program gives the library: "module `image`
  uses itself".** Fixed with the one above: the extern's lookup by name found the library's own
  module, and `loaded` (which seeded the headers already imported) held library names too, so an
  extern named like a loaded library never had its header read. `packages/image` had `use extern "image" from "stb_image.h"`; a program writing
  `use image from "../../libs/image"` got "this completes a cycle" pointing at the extern line. The
  same clash as the one above (a program importing a library and an extern of one name), now with
  the program naming only the library. Worked round by naming the C library `stb_image`
  (`libstb_image.a`). A library's imports shouldn't be in the program's names at all.

### Found writing packages/json (2026-12-05, by a subagent)

- [x] **A function whose tail `if`/`else` branches each end in `List::push` fails the contract prover.**
  ```som
  fn a(out: &mut List<u8>, code: u32) {
      if code < 0x80 { out.push(1) } else { out.push(1) }
  }   // `.len <= .mem.capacity` isn't known to hold where this ends
  ```
  A lone `if`, or an `if`/`else` followed by a bare `return`, passes. Worked round with an early
  `return` after each branch (`push_utf8`).
  Fixed (2026-12-06): an `if` expression joins what its branches know, as the statement does, and a block keeps what it learned of variables from before it. `push_utf8` is an `if`/`else` chain again.
- [ ] **A function taking an owned `key: string` and forwarding `&key` to one that returns a reference
  is rejected:** `pub fn get(&self, key: string) -> &Value? = self.get(&key)` is "reference to
  `key` outlives it": the borrow checker assumes the result may borrow from `key`, though only
  `self` is in its signature's output. Worked round with a private function giving an index.
- [ ] **A reference to a temporary can't be returned, so there's no empty `&[T]`:** `_ => &[]` is
  "temporary value dropped while still borrowed", and so is `&CONST` of an empty `@const` array.
  `items()` and `members()` give `&[T]?` instead.
- [ ] **A string literal isn't accepted where `&string` is,** so callers write `parse(&"[1]")`; the hint
  says to add the `&`. A literal could borrow, as `"…"` is a constant.
- [ ] **Methods can't be chained on an optional:** `m.get("a").get("b")` and `x.at(0).as_f64()` are
  "might be `none`", which is why `packages/json` has `get_f64`, `get_usize` … beside `get`. An
  `?.`-like chain, or `else` in the middle of one, would do.
- [x] **`assert` proves nothing to the prover:** after `assert(v.len == 4)`, `v[3]` is still "possibly out
  of bounds". `assert(v.len == 4 && v[3] == x)` works by short circuit. An `assert` of a condition
  could be a fact afterwards, as the `if … { return }` it stands for is.
  Fixed (2026-12-08): after `assert(c)`, `c` holds.
- [ ] **A `_ =>` arm before the `fail …` arms in a `match` makes them "never reached",** since `_`
  also matches failures; `_` has to be last.
- [ ] **Every `{` and `}` in a string literal has to be doubled,** which JSON text is full of; the
  tests write `'` for `"` and convert. A raw string literal form would help (a multi-line one
  works, and so does `\u{e9}`).
- [ ] **The `@quoted(…)` suggestion on every pure call with constant arguments** makes `som test`'s
  output very noisy; it can't be taken for a call with an interpolated `{i}`, which is an error
  ("a constant's value has to be known while compiling").
- [x] **`string::from(*s)` where `s: &string` picks `from(cstr)`** and says "C can't take a `string`".
  `Share::share(s)` is how a borrowed string is copied, which isn't written anywhere near.
  Done (2026-12-11): it says the value is a `string` already, and that `Share::share(&…)` copies it.

### Found writing packages/model/gltf (2026-12-05, by a subagent)

- [x] **Compiler panic: an array literal passed as a slice inside an expression-bodied function.**
  `crates/compiler/6-lower/src/stmt.rs:232`, "declared inside a scope". `som check` doesn't see it;
  `som run` and `som test` panic while lowering, even if nothing calls it. A block body works.
  ```som
  fn len_of(bytes: &[u8]) -> usize = bytes.len
  fn three() -> usize = len_of([1, 2, 3])
  fn main() { println("{three()}") }
  ```
  No longer happens (2026-12-06).
- [x] **The borrow checker rejects `?` inside the argument of a `&mut` method call.**
  ```som
  struct S { items: List<i32> }
  fn make(i: i32) -> i32! { if i < 0 { fail "negative" } i }
  fn build() -> S! {
      let mut s = S { items: List::empty() }
      s.items.push(make(1)?)   // reference to `s.items` outlives it
      s
  }
  ```
  Bind the argument first.
  Fixed (2026-12-06), with the early-leaving argument above.
- [x] **`&string?` is `(&string)?`, not a reference to an optional,** so a `string?` field can't be
  passed as `&string?`; the parameter has to be written `&(string?)`, and the error, "expected
  `&string?`, found `&(string?)`", doesn't help.
  Done (2026-12-11): kept as it is (`get` gives `&V?`, an optional reference, everywhere); the error says which is which and fixes the declaration to `&(string?)`. Test: `optionals/reference_to_an_optional_is_written_apart`.
- [ ] **`for x in &list` gives copies for `@Copy` elements and references for the rest:**
  `for p in &mesh.primitives` is a `Primitive` (call with `&p`), `for m in &materials` a `&Material`.
  Not in the docs; easy to trip on.
- [ ] **`get` on a `List<T>` gives `&T?`, on a slice `&[u8]` it gives `u8?`:** `list.get(i) else &0`,
  `bytes.get(i) else 0`. `List`'s `get` and `get_mut` aren't in the "it has methods" hint, and it has
  no `put`.
- [ ] **Items are file-private, so `tests.som` in a library folder can't see its library's private
  functions** (`mod fn` shares them). Probably meant; easy to miss.
- [ ] **`std/io/file.som` has no bytes API:** `File::read` gives a string, used as bytes through
  `.bytes`; `File::write` of one built with `from_bytes` writes binary data. There's no mkdir or
  temp file either, so tests write flat files named with the pid into `$TMPDIR`.

### Found putting glTF in the renderer (2026-12-05)

- [ ] **`Color<Linear>` stops resolving once a library with an enum that has a `Linear` variant is
  imported** (`gltf::Filter::Linear`): "cannot find type `Linear`", at every use in the file, though
  `Linear` is a `ColorSpace` variant the prelude knows. Probably the variant names of imported
  enums are looked up unqualified and two of them make the name ambiguous, which is then reported as
  not found. Written `Color<ColorSpace::Linear>` in `packages/rndr/gbuffer` for now.
- [x] **The prover doesn't see that `3 * t + 2 < len` follows from `t < len / 3`:** indexing a list
  in a `for t in 0..order.len / 3` loop needs `get(..) else break` for each index.
  Fixed (2026-12-08): `n / 3` is a place of its own, and `3 * t` is at most `n + 3 * d` where `t <= n / 3 + d`.

### Found adding PBR to the renderer (2026-12-05)

- [ ] **`example/sponza` segfaults on exit after the big scenes** (sponza, sibenik, the glTF
  Sponza), not the small ones: `SOM_SCENE=0 SOM_SHOT=x.png .build/sponza` saves the picture, then
  `exit 139`. Probably the teardown of many textures or images (something dropped after the
  device); no debugger on the machine yet, so not traced. Whether closing the window by hand
  does it too isn't checked.

### Found writing packages/dessert (2026-12-05, by a subagent)

- [x] **`fail Error { message, .. }` panics when `Error` holds a `List<X>` for a user `X` or `u8`**
  (`mir/lib.rs:135`, "no copy of struct … for type arguments"); `List<string>` is fine.
  No longer happens (2026-12-06).
- [ ] **Two traits with a method of the same name and signature on one type:** "`unit` is already
  defined with the same signature". A format that reads and writes needs two types.
- [ ] **Reflection helpers can't see private fields:** `fn f<T>(v: &T) { @for f in T { v.f } }`
  outside an attribute impl gets "`name` is private to `Named`".
- [ ] **`@name(v)` and `v(b)` inside `@for f in v { … }` aren't expanded;** `b.f` in a variant arm is
  only rewritten after an earlier `v(b)` in the same body; `let mut b.f = none` inside the loop
  declares a local named after the field (`b__0`).
- [x] **`@if T is Enum { … } else { … }` in an attribute loop panics the parser** ("the parser is
  stuck"); `@if` alone works. `@for (i, T) in [u8, u16] { … }` at item level is rejected; `@Dessert`
  can't be written qualified (`@dessert::Dessert`: "missing `(`").
  Fixed (2026-12-06) as far as the panic: an `else` there is an error saying it can't be said yet.
- [ ] **A generic helper returning an uninitialised value traps silently:** `fn blank<X>() -> X { fresh(out x); x }`
  with a struct holding a `string` exits 1 with no output; so does `mem::zeroed::<string>()`.
- [ ] **`&mut F?` parses as `(&mut F)?`;** after `let x: u8? = 3`, `x` is a `u8`, so `let y: u8?? = x`
  fails; an unannotated tuple literal doesn't satisfy a `Deserialize` bound; `Pair<Pair<i32>>` has
  no `@Eq` ("cannot apply `==`"), which also breaks the derives.
- [ ] **Method names can't be type keywords** (`fn u64`, `fn bool` don't parse).
- [ ] **A pure helper called with constant text triggers the "could be computed during compilation"
  hint,** even where the call is the point of the test.

### Found adding scatter to the renderer (2026-12-05)

- [ ] **A draw now binds 17 textures,** over WebGPU's default of 16 per stage. The native build asks the
  adapter for its own limit (`wgpu.som`, `@if !WEB`); the web build doesn't, so the sponza example
  can't run in a browser until the G-buffer's pictures are merged (several are one channel).

- [ ] **Shadows and bounces see a cut-out part by its coverage, not texel by texel:** the ray library
  (`std/gpu/ray`) has no alpha test, and with ray queries a hit can only be confirmed or skipped from
  inside the traversal, which needs the shader backend to emit the candidate loop with a callback
  (and the part's picture and uvs in the scene). The sponza example makes a ray go on through a part
  at random as often as its mask leaves it out (`gbuffer::Material::coverage`), which is right on
  average (a plant lets as much light through) but has no leaf-shaped shadows.

- [ ] **Vertex colours multiply only the base colour's red, green and blue on the surface the camera
  sees:** their alpha isn't used for a mask or blend, and a ray that finds the part further on sees
  the picture's average without them (`gbuffer::Material`).

### Found making the path tracer fast again (2026-12-05)

- [x] **A `continue` nested in an `if` inside a loop makes the shader fall back to a jump table**
  (`switch (bb)`), which cost the sponza path tracer 4× (1.2 ms to 4.9 ms). A plain `if … { continue }`,
  and one next to a `break`, are structured; this isn't:
  ```som
  while n < 8 {
      n += 1
      if x > 5.0 {
          if x > 9.0 { x += 1.0; continue }
          x += 0.5
      }
      x += 2.0
  }
  ```
  `structure()` computes the inner branch's merge as the loop's start (its sides meet only where a pass
  ends), carries on from there, re-enters the loop, and emits `x += 2.0`'s block a second time: "each
  block once", so `None`. In a `for`, the `continue` goes to the increment block, and the same happens
  one block further on. Making a branch whose sides meet past the enclosing sequence's stop merge at
  the stop fixes the `while` case, but broke `loops_left_by_breaks_and_continues`, so it's not in. The
  tracer sets a flag and wraps the rest of the body in an `else` instead.
  Fixed (2026-12-06): a merge at the loop's start is no merge (the sides each go round on their own);
  and where a `for`'s step is what the sides meet at, the layout is tried again with the step as the
  WGSL loop's `continuing` (`shaders/continue_in_an_if_inside_an_if`). The tracer's flag can go.
  The tracer's `goes_on` flag is gone: its step loop `continue`s, and is laid out as a loop.
- [x] **`reallife::reprojected` falls back to a jump table** (`closure_521` in `example/sponza`, both
  copies; `SOM_WGSL_EXTRA=$PWD/example/sponza/main.som cargo test -p som_corpus --test wgsl`). It has
  no loop `continue`: an `if`/`else if`/`else` whose middle branch can `return` early and whose last
  holds a `for` of nested `if`s, then more early `return`s. Already so before 2026-12-06.
  Fixed (2026-12-06): it was the end, `if !(weight > 0.001) { return … }` then the last `return`:
  both sides of that branch were dead ends, so the block before them led nowhere when working out
  where branches meet, and the `if` before it had no merge. Outside a loop, the other side of such a
  branch is the way on (`shaders/returns_on_both_sides_after_an_if`). Every GPU example that compiles
  is laid out without one now.
- [ ] **A `--profile` build of the sponza example segfaults when it exits,** so the report never prints
  (scene 0 and 2; the small scenes print it). It's heap corruption: valgrind showed one cause, a texture
  released twice (fixed: layers of a texture shared its handle), and nothing else in the program's own C;
  an AddressSanitizer build is clean, so the rest is probably in the native library's teardown.
  Whether closing the window by hand does it is still not checked.
- [ ] **The software ray walk (a GPU without ray queries, or `SOM_RAY_QUERIES=0`) is 20 to 40 times slower
  than ray queries:** about 42 ms for the trace in the sponza scenes on an RTX 5070 Ti, and a lot more on
  hardware that's slower at it. Traversal in `std/gpu/ray` is the place to look.

### Found writing the real-time renderer (2026-12-05)

- **A shader that captures a struct holding a generic handle nothing else has used panics the
  compiler** (`no copy of struct … for type arguments [u32]`, from `uniform_leaves`): `Exposure` holds an
  `Atomic<u32>`, and `packages/rndr/realtime`'s `show` captures it before any code that makes one has been
  lowered, where the path tracer's happens to come after. `uniform_leaves` now treats a struct with no
  copy yet as a leaf. No corpus case reproduces it (it depends on the order things are lowered in), so
  `som check packages/rndr` is what covers it.
- [x] A `Buffer` doesn't copy, so a struct of a draw's uniforms can't hold one the renderer keeps: `packages/rndr/realtime`
  makes a second `gpu::Buffer { id, len }` of it each draw. `Buffer`, `Image` and `Atomic` copy now (2026-12-18).
- A target can't be resized: a new window size makes a new `Target`, which takes another of the 1024 texture
  slots and doesn't give the old one back.
- The real-time renderer's shadow of a cutout (a leaf, a fence) is its whole quad: `Material::depth` has no fragment
  shader, so no mask is read. Alpha blending (Sibenik's coloured glass) isn't there either: it's drawn opaque.
- **Making a struct an `any` laid it out without making the copies of the generic structs in its fields**
  (`no copy of struct … for type arguments [Array …]`): the second pass holding a `wgpu::Material` put in a
  `pipeline::Pipeline` panicked, the first not, as nothing had asked for the copy yet. `any_inline` now makes the
  copies through every field (`make_structs_through`). No corpus case: it needs two instances of a struct that
  holds a struct that holds a generic one, which only `packages/wgpu` has; `som check packages/rndr` covers it.
- A struct that holds a `&T` and is made by a function that takes `&mut Gpu` as well keeps the `Gpu`
  borrowed for as long as it lives (the result seems to borrow from every reference argument): `realtime::Frame`
  holds its model as a `*Model` instead, set by `set_model`.
- `string` and `List<T>` have no `clone`; `"{s}"` copies a string and a loop a list.

### Textures that can't be drawn to and read in one draw (2026-12-05)

A texture drawn to (a `Target`, a layer or face, a `DepthMap`) and bound by the same draw's uniforms is a wgpu
validation error ("conflicting usages ... COLOR_TARGET"), reported at the next `send()`, often far from the draw
(`realtime`'s sky maker did it through a `gpu::Cube` field in the uniforms of the draw to that cube). It is an
aliasing mistake, not an ordering one, so typestate wouldn't catch it. It's caught at run time, as a kernel reading
the buffer it fills is: `Buffer`, `Image` and `Atomic` are copying handles too (2026-12-18), as the borrow checker's
guard was gone round by a second handle at about 150 places, the uniforms and captures being structs that hold them by value.

- **Done (the check):** each draw kind (`draw_to_face`, `draw_target`, `draw_depth`, `draw_to_layer`, `draw_to`) already packs its
  uniforms, so it can fail at the call, naming the uniform: "a cube can't be drawn to and read in the same draw:
  `source` is the cube being drawn to". (`not_read_while_drawn_to`, which names the kind of texture, not the uniform:
  a uniform's name isn't kept with its id once packed.)
- **Decided against (2026-12-18):** the textures stay copying handles, and the buffers became ones too. This was the plan: `Texture`, `TextureArray`, `Cube`, `DepthMap` and `Target` stop being `Copy` ids. Drawing takes
  `&mut`, reading in a uniform takes `&`, and a draw that does both doesn't compile. The cost is that uniform structs
  hold textures by value (`gbuffer::Draw`, `scene::Sky`), and `uniform_leaves` follows a reference only at the top level
  of a capture: it has to follow references held in a struct's fields too (a view type that holds `&Cube`, which the
  checker already treats as borrowing it for as long as it lives). Then a texture bound by a uniform is borrowed
  shared while the uniform lives, and drawing to it, which needs it `&mut`, is an error.
- Not typestate with enum parameters (`contracts.md`): the aliasing goes through copies of the id, which a state in
  the type doesn't see.
- The ray traced occlusion uploads the model's triangles to the GPU itself (`gpu.upload(&model.scene)`, again when the
  model's fingerprint changes), so a scene shown by the path tracer too is on the GPU twice. `Model` could hold its one
  `ray::Traced` and the path tracer and this pass borrow it.
- Ray traced occlusion is noisy with few rays and is only blurred (16 rays, 9 by 9): it has no history, so it shimmers a
  little when the camera moves. Temporal accumulation (as the path tracer's) would let it use fewer rays.
- `let mut x = 0.0` is an `f64` unless something makes it an `f32`; in a shader that is "the GPU has no `f64`", which
  names the variable. Fine, but a literal that is only ever added to an `f32` could simply be one.
- A line that starts with `(` continues the line before it, as a call: `let colour = light.color` then `(colour.r * 0.2 + …)` on the
  next line is `light.color(colour.r * 0.2 + …)`, and the error is "cannot find variable `colour`", at the first use, not at the
  line that did it. It has caught two of us in one day. A `let` for the sum, or the brackets at the end of the line before, avoids
  it; the compiler could say so when the thing before is a field or a variable that isn't a function.

### Lamp shadows in real time (2026-12-05)

Point and spot lights have shadow maps now (`packages/rndr/realtime/local.som`): 24 layers of 1024 by 1024 shared, a spot taking one, a
point light six; the brightest lamps at the camera get them, and they're drawn again only when which they are, where, or
the model changes. What's left:

- (Done: a model has one mesh of positions alone, `Model::depth`, so a layer is one draw. What is left of this is culling by range, which the draw no longer needs for its call count.) Each layer drew every mesh of the model, though a lamp reaches a few: with a model of many meshes (the Bistro) a point
  light's six faces are thousands of draws. A mesh's bounds, kept with it (`Model` has the whole model's only), would let a
  layer skip what's out of the lamp's range or cone.
- Only the 24 layers' worth of lamps have a shadow (four point lights, or 24 spots, or between): a fifth point light shines
  through walls. A scene with many lamps wants them on a grid by what they reach, or fewer faces for the far ones.
- The first sun is the only directional light with a shadow.
- A shadow is one compare, hard-edged and as sharp as 1024 pixels over the lamp's view: no filtering, and the bias is a
  slope bias and a normal offset tuned on Sponza (`LOCAL_NORMAL_OFFSET`, `bias(2, 2.0)`).
- Lamps are ranked by their light at the camera, so two of nearly the same rank can swap as the camera moves, and the shadows
  are drawn again each time.

### Temporal antialiasing in real time (2026-12-05)

`packages/rndr/realtime/antialias.som`: the picture is blended with the frame before's (`post::antialiased`), and, while the camera is
still, the frame looks through a different place in each pixel (16 Halton points, `Random::halton`), so a still picture's edges
come to be smooth, as the path tracer's sums do. What's left:

- Jittered always (2026-12-07): the history is looked up with the frame's jitter taken in (`Reprojection::of_shifted`), so a moving camera
  is supersampled too, at a blend of 0.15. The occlusion, screen probe and bounce accumulators still look their histories up without it
  (an error of up to half a pixel in what they blur anyway).
- The history is clamped to the 3 by 3 round the pixel in this frame's picture, so something thin that falls between pixels
  one frame can flicker; no motion vectors, so what moves on its own (nothing does, yet) would ghost.
- The blend is a fixed 0.1 still and 0.15 moving; a surface that changes brightness (the time of day) takes about ten frames to
  settle.

### Cutting the GPU's memory (2026-12-06)

The Bistro went from 6.2 GB to about 3.8 GB (process) by sharing the ray tracing upload, unloading the scene that isn't shown,
compressing textures (`packages/image/blocks.som`) and slimming the vertices (`scene::Corner`, shared corners). The VRAM tab of the
dev UI (`Gpu::memory`, with an owner for each scene and pass) says where the rest is. What's left, biggest first:

- Ray tracing, 634 MB for the Bistro: on a GPU with ray queries the shaders trace the hardware's structures, so the software
  tree (`nodes`, `order`, `leaves`) and the triangles after the BLAS is built from them (`build_meshes` reads `traced.triangles`)
  needn't stay on the GPU: about half of it. Check that the ray query shader copy reads none of them (`Hit`'s normal and weights
  may come from `triangles`).
- The hardware structures aren't counted (wgpu doesn't say how big a BLAS is, about 1.3 GB of the process is untracked). `build_meshes`
  builds a BLAS for each mesh and one of all of them merged: a static scene probably pays for its geometry twice.
- Frame images are 16 bytes a pixel (`Vec4` of `f32`) for light: half precision for most, or `Resolution` below 100%. Draw
  targets and depth maps are the rest of a window's worth.
- Given back, but only the buffers, scenes and textures of an owner (`release_owner`): the places among the 1024 textures and
  buffers (`MAX_LOADED`) stay used, so a long session of changing scenes could run out ("too many textures"); a window
  resize leaves the old forward and glass targets' textures (a `Target`'s are never freed), and `ready_to_trace` uploads a
  scene again, without freeing the old, when the model's fingerprint changes.
- Textures: BC1/BC5 from a simple encoder. BC7 (a better one for colours, 8 bits a pixel) would want an encoder; GPU encoding
  (a kernel) would make the first load fast.
- `Surface::triangle` (and so the debug triangles view and the startup check's "same triangle" count) is exact only for
  pieces whose corners aren't shared.

## Renderer optimizations (2026-12-07)

- [ ] **Overdraw, and less of it.** The dev UI shows it now: "real time: overdraw" (fragments that pass the depth test,
  in the order the meshes are drawn) and "real time: triangles over each pixel" (no depth test: as many as could be
  shaded). `packages/rndr/realtime/overdraw.som`, drawn additively (`wgpu::Material::adding`). Today nothing keeps it down
  beyond the depth test (`Less`, written): no depth prepass, no front-to-back order (a mesh a material, merged across the
  scene, drawn in material order), no backface culling (`TRIANGLES` is `CullMode::None`), and no frustum or occlusion
  culling (one mesh a material can't be culled by object). The G-buffer's fragment shader samples every texture before the
  mask's `discard`, and that `discard` is in the one shader every mesh shares, which costs early depth on desktop GPUs and
  hidden surface removal on Apple's for the opaque meshes too. Forward direct lighting draws the whole model again, with
  the lights' shader, at 4 samples, with the same overdraw. Ways down, cheapest first:
  - Backface culling for meshes that aren't double-sided (glTF's `doubleSided`; OBJ has none, so off for it).
  - Opaque and masked meshes apart: a pipeline without `discard` for the opaque ones, drawn first; the mask sampled
    first and the rest after the `discard`.
  - Forward direct drawn with the depth test `Equal` against the G-buffer's depth (or a depth prepass), so each pixel is
    lit once.
  - Meshes split into pieces with bounds (meshlets, or by glTF node), frustum culled and sorted nearest first; then
    occlusion culling against last frame's depth (a hierarchical depth pyramid, two passes).
  - A number for it, beside the view: the average and the worst fragments a pixel, read back, in the profiler.
  - The glass (`transmission.som`) isn't counted yet.
  - Source: https://www.youtube.com/watch?v=SnNm7rSSvlg
- [ ] **No clear for what's overwritten anyway.** A texture whose every pixel the pass writes doesn't need clearing first:
  skip the clear and save the bandwidth, which counts most on tiled GPUs like the M1. WebGPU has no "don't care" load:
  a draw target's first pass is Clear or Load, and Clear is the cheap one there, so what to look for is clearing done
  as work of its own (`clear_buffer`, a clearing pass, a kernel writing zeros) before something that writes it all, and
  targets kept (Store) that nothing reads after. Candidates to check: buffers `gpu.clear`ed before a kernel that writes
  all of them; the depth of a `Target` stored though only its colour is read; the G-buffer's colour targets, if the sky's
  pixels could be told by the depth alone (still 1) instead of `part == 0`, so they needn't be zeroed. A clear stays where
  something reads pixels nothing drew (the sky, a count like the overdraw view's).

## Prover stress test (2026-12-07, by a subagent)

77 programs in the scratchpad's `prover/` (not kept in the repo): 61 as expected.

Unsound (accepted, but not safe):
- [x] **`i + 1 < a.len` is taken to mean `i < a.len`, though `i + 1` can wrap.** `if i + 1 < a.len { return a[i] }` with `i ==
  usize::MAX` reads before the slice; so does `if start + 4 <= a.len { a[start + 3] }`. Sound only where `i <= len` is known (as
  in `while i + 4 <= len` from 0): otherwise the sum needs a no-wrap fact.
  Fixed (2026-12-08): a plain `+`, `-` or `*` that goes past an end of its type fails the program, so `i + 1` never wraps;
  `+%` wraps and `+|` saturates where that's meant. The check is left out where the prover shows it can't go past (by
  the ranges of both sides, `a >= b` for an unsigned `a - b`, or `i + 1 <= n` of a place `n` its type holds). On the GPU,
  which can't stop, a plain one still wraps. `-x` of the smallest signed number and `MIN / -1` (and `% -1`) fail too.
- [ ] The prover could take the no-wrap fact after a plain `+` or `-` rather than needing it (`xs.len - 1` needs
  `xs.len >= 1` now): sound on the CPU, which stops, but not on the GPU, where a plain one wraps and an index isn't checked.
- [ ] Checks the prover can't drop yet: a reference count's `+ 1` and `- 1` in `string`'s `share` and `drop`, and
  `IndexIter::next`'s `.index + 1`, which runs past the end too.
- [x] **A `&mut` call on the right of `&&` doesn't forget what's known.** `if i < a.len && bump(&mut i) { return a[i] }` is
  accepted; nested as two `if`s it's rejected.
- [x] **A field written from outside its impl isn't checked against the struct's `@contract`.** `c.at = 9` in `main`, with
  `@contract .at < 4`, then `c.get()` reads `[1,2,3,4][.at]` out of bounds. `fn set(c: &mut C) { c.at = 9 }` is caught.

False errors (safe, but rejected):
- [x] `a[q % a.len]` after `if a.len == 0 { return }`: proven through a `let`, not written inline; nor `(q + 1) % a.len`.
- [x] `a[i - j]` under `i < a.len && j <= i`: `i - j <= i` isn't known.
- [x] `a[hi / 2]` under `0 < hi <= a.len`, and `(lo + hi) / 2`, `lo + (hi - lo) / 2` under `lo < hi <= a.len`; and `hi <= a.len`
  is lost through a loop doing `hi = mid`.
  Fixed (2026-12-08, with the three above): what an index worked out of others is at most and least (`bounds.rs`), for an
  index, an argument and a `let`; `hi = mid` keeps what `mid` was known to be below; and after two branches, what either
  wrote out that the other knows too is kept.
- [x] `t[h >> 28]` of a `u32` `h` into `[i32; 16]`: a right shift carries no range (`h & 15` does). Fixed (2026-12-08).
- [x] `push` a constant number of times in a `for i in 0..2` doesn't give a known length. Fixed (2026-12-08): a loop of
  up to 8 times round with an `@effect` call in it is gone round once for each, for what's known after.
- [x] A `match` whose arms are each a constant below 3 doesn't prove `@contract result < 3` (as an `if` it does). Fixed (2026-12-08).
- [x] `(h % size as u64) as usize < size`: a widening cast of the divisor, then the result cast back, loses the bound.
  Fixed (2026-12-08): a narrowing cast of what's at most a place of the narrower type keeps it; and `a.len` of a slice
  is read as the `usize` it is (typed as any integer, `i32` where nothing says, `a.len as u64` didn't widen).
- [x] `@require a + b <= 10`, a sum of two parameters, "can't be checked"; it blocks `@require start + count <= a.len`.
  Fixed (2026-12-08): a sum of two places is a place of its own; and `&[1, 2, 3]` given for a slice has its length known.
- [x] A local list's known length is lost when it's moved into a struct literal: `C { items, at: 0 }` doesn't prove
  `@contract .at < .items.len`; `C { items: [1], at: 0 }` does. Fixed (2026-12-08), and `let c = make()` has what's
  always so of a `C`.
(Already listed above: `1 << k` as a divisor, `i + k` in a `@for` copy, `2 * i + 1 < len` from `i < len / 2`.)

## Found adding the soft cascaded sun shadows (2026-12-07)

- [ ] **A call's result is taken to hold every argument's loans.** `fn pick(a: &i32, b: &mut List<i32>) -> &i32 { a }` then
  `let r = pick(&x, &mut v); v.push(2); *r` is "cannot borrow `v` as mutable", where rustc knows from the lifetimes that `r` is only
  `a`. som has no lifetimes to write: work out from a function's body which parameters what it gives back can come from, and
  which `&mut` parameters it can store others in (`written_through` assumes all). Test: `borrow_check/rust_result_from_shared_arg_only` (ignored).
  Partly fixed (2026-12-19): what a call gives back only holds the loans of what its type can refer to (`can_store`, as for the `&mut` arguments): a `Step` of a `&mut History` made by `gpu.step(&mut history)` no longer keeps the `Gpu` lent. Still open where the result's type could refer to what the argument lends (`pick` above: an `i32` is in a `List<i32>`). Test: `borrow_check/a_call_result_only_keeps_lent_what_its_type_refers_to`, and `error_a_call_result_keeps_lent_what_its_type_refers_to` for the case that does.
- [ ] **A borrow returned on one path only stays lent on the others** (NLL's problem case #3): `let r = first(v); if r { return r }
  v.push(1)`. rustc's NLL rejects it too; only Polonius accepts it. Test: `borrow_check/rust_early_return_then_mutate_pc3` (ignored).
- [x] **`&&i32` doesn't parse as a type**: it's "expected one of `i32`, … found `&&`", the `&&` token. Split it in a type, as `<<` is
  two `<`. `& &i32` works.
  Done (2026-12-07): a type starting with `&&` is a reference to a reference. Test: `parse/reference_to_a_reference_type`.
- [x] **A `&&[T]` isn't indexed through both references** (`s[0]` is "cannot index `&&[i32]`"; `(*s)[0]` works), and the bounds
  error then names `*s.len` and suggests `*s.get(0)`, both missing the brackets: `(*s).len`, `(*s).get(0)`.
  Done (2026-12-07): indexing reads through references to references, as fields do; what's put before a `.` in a message or fix is in brackets unless it's read from as it is (`Ast::receiver_text`). Test: `indexing/through_two_references`.

- [x] **A reference a closure captured stays lent to the end of its scope.** `let raw = &frame.shadows.sun_raw` then `self.across.fill(gpu, &mut frame.shadows.sun_blurred, (p) => … raw …)`,
  then `self.down.fill(gpu, &mut frame.shadows.sun_raw, …)` is an error ("cannot borrow `frame.shadows.sun_raw` as mutable because it is also borrowed as immutable … this
  closure captures it, lent while the closure is held"), though `fill` takes the closure by value and doesn't keep it. The way out is a `{ }` block round each `let` and call
  (as `indirect/occlusion.som` has them). The borrow should end at the last use of `raw`, or when the call that was given the closure returns; or the error should say "put the
  `let` and the call in a block".
  Done (2026-12-07): any local's loans end after its last read, not only a temporary's (`release_dead`); `&r` hands on `r`'s
  loans, and the label of a `let` a closure captures no longer says the closure made the borrow. Tests: `borrow_check/lent_*`.
- [x] **A write through a `&mut` of a reference doesn't reach what it points at.** `let mut r = &a; { let p = &mut r; *p = &y }
  y.push(1); r.len` compiles: the loan of `y` goes to `p`, which ends with its block, not to `r`. It did before last-use loans too.
  A write through `*p` should add its loans to what `p` borrows (`r`).
  Done (2026-12-07): a write through `*p`, or a call given `&mut r`, adds what it's given to `r`'s loans (`written_through`).
- [x] **A conflict doesn't point at the later use that keeps the loan going.** "immutable borrow here" is the `let r = &x`; Rust also
  says "borrow later used here" at the `g()` or `r.len` that made it conflict, which is the part that's surprising now.
  Done (2026-12-07): "… later used here" at the next read of what holds it, or "used here, the next time round the loop" (`later_use`).
- [x] **The prover doesn't carry what an `if` gives.** `let fewer = if i >= 2 { 2 } else { 1 }` then `cascades.taps / fewer` is "not known not to be 0" (so is `1 + i / 2`), where
  a literal divisor is fine; the way round is to divide by the literal in each branch. A value that is one of two nonzero constants is nonzero. (Like `.max(1)`, below.)
  Done (2026-12-07): `range_of` an `if … else` is from the least either branch can be to the most, each from what's known where it runs. `1 + i / 2` of a `u32` already proves. Test: `conditions/divisor_one_of_two_constants`.
- [ ] **"a shader can't capture `held`, a `SoftHeld`, which doesn't copy" when it does.** `SoftHeld` had `impl Copy`; what `held` was, was `&self.held`, a reference, and the error
  was the same for `&*held`. It should say the captured thing is a reference and suggest `let held = self.held` (a copy of a `Copy` struct, captured by value, passed as `&held`).
- [x] **A text's value can't hold a text or braces, and says so in seven errors.** `println("{a}: {if x { string::from("cached") } else { "{y} ms" }}")` gives "a `{` in text starts
  a value, and needs a `}`", "missing `,`", "expected `)`, found `{`" and four more, all at the same place. One error would do: "a value in a text can't have a text or `{ }` in it: put it in
  a `let` first".
  Done (2026-12-11): a `"` inside a value starts text of its own, when the value ends on the line it starts on (otherwise the text ends at the next `"`, as before, so a lone `{` doesn't take in the file). Test: `interpolation/text_in_a_value`.
- [x] **A function can't be called `none`, and the error doesn't say why.** `pub fn none() -> SunCascades` is "expected identifier, found `none`", and the five errors after it are about
  what the failed parse left (a `SunCascades::none()` "expected an identifier or constructor name"). `none` is a keyword; say so, and stop after the first error.
  Done (2026-12-07): it says `none` is a keyword, and where a name would be followed by what follows it (`(`, `:`, `=`, `,` …) reads it as the name, so nothing more is reported of it (`keyword_as_name`). Test: `parse/keyword_as_a_name`.

## Found writing the cloth (2026-12-10, `packages/cloth`, `packages/tria/clothing.som`)

### Language

- [x] **A line that starts with `(` carries on the expression above it, as a call.** `let hessian = (a + b) * area` and on the next line `(gradient, hessian)` is
  read as `… * area(gradient, hessian)`, and the error is "cannot find variable `hessian`", which says nothing of why. The way round is `return (gradient, hessian)`. With
  semicolons optional, a newline before `(` should end the expression (as JavaScript's rule bites, Go and Swift end it), or the error should say the line was read as a call.
  Done (2026-12-11): only after a field: `x.name` took a `(` on the next line as a method call's, where any other expression ends at the new line. Test: `parse/line_starting_with_a_paren_after_a_field`.
- [ ] **A value that went through `else break` in a call's arguments is "outlived".** `let m = skin_matrix(&palette, *(joints.get(v) else break), *(weights.get(v) else break), dual)` then
  `p = m * a` and `n = m * b` is "reference to `m` outlives it", twice; `m` is a `Mat4`, a copy. The same with each argument in a `let` of its own compiles.
  Doesn't reproduce (2026-12-11) with `Mat4`, `[u32; 4]` and `Vec4` lists, `p` and `n` as `let`s or assigned outside the loop; the failing code wasn't kept.
- [x] **A `for` over a `&mut List` uses the reference up.** `let near = neighbours.get_mut(v) else continue` then `for n in near { … }` and `near.push(w)` after it is "`near` is used after
  it was consumed"; the fix is `for n in &*near`. A loop over a `&mut` should borrow it again, as one over a `&` does.
  Done (2026-12-11): what an iterator loop starts from is lent again, `&mut *near`, as a call's argument is. Tests: `borrow_check/loop_over_a_mut_reference_*`.
- [x] **`get_mut` then `insert` in the other branch is two mutable borrows.** `let s = sums.get_mut(&k); if s { *s = *s + n } else { sums.insert(k, n) }` is "cannot borrow `sums` as mutable
  because it is also borrowed as mutable"; in the `else` there is no borrow (`s` is none). The way round is a `get`, a sum, and an `insert` either way.
  Done (2026-12-11): a block lets go of the loans of what it won't read as it starts, not only after its first statement. Tests: `borrow_check/lent_only_on_the_branch_that_reads_it`, `borrow_check/error_lent_on_the_branch_that_reads_it`.
- [x] **A number with a type after it isn't read.** `[0usize; 3]` is "missing `,`" and "expected a value, found type `usize`". Read `0usize` (and `1.0f32`), or say "write `let a: [usize; 3] = [0; 3]`".
  Done (2026-12-11): `0usize`, `1.5f32`, `-128i8` are the number of that type, so `300u8` doesn't fit (where `300 as u8` wraps); `1.5u8` is an error. Tests: `conversions/typed_numbers`, `conversions/typed_number_must_fit`, `parse/float_with_an_integer_type`.
- [x] **A closure in an ordinary function ran while compiling, and failed there.** In `fn smoothed(…)`, `let key = (p: Vec3) => ((p.x * 100000.0).round() as i64 as u64) * 73856093 ^ …` made
  `som run` fail with "failed at main.som:10:136 in @const: `*` went past what a `u64` holds", though nothing was `@`. What runs while compiling unasked shouldn't stop the program, and a hash
  wants multiplication that wraps (`wrapping_mul`, or a `u64` operator that does).
  Done (2026-12-11): it didn't run while compiling: it failed when run, the hash truly going past a `u64` (`*%` wraps), and a closure's failure was said to be in `@const`. It's "in a closure in smoothed" now (`cli` test `a_failure_in_a_closure_names_the_function_its_written_in`).
- [ ] **No way to make a struct a field at a time.** `@for f in T` writes a statement for each field, but not a field of a struct literal (`T { @for f in T { f: Share::share(&self.f), } }`), so
  there's no `@Share` (or clone) to derive: `Joints::copy` and `Garment::copy` are written out field by field. Dessert's `Deserialize` gets round it with an uninitialised value and `Fill`.
- [x] **"C can't take a `string`" for an ordinary call.** In a program with `use tria from "…/libs/tria"`, `shirt_of(string::from(path), &joints)` (`path` a text in quotes, `shirt_of` a som
  function taking a `string`) was "C can't take a `string`", twice. `Share::share(&path)` compiled. Nothing in the call is C's.
  Done (2026-12-11): `string::from` takes only a `cstr`, and `path` was a `string` already. Outside a call to an `extern`, it's "expected `cstr`, found `string`: this is a `string` already", with `Share::share(&path)` for a copy. Test: `strings/string_from_a_string`.
- [x] (Seen again, above:) a text's value can't hold a text: `"{if dual { "dual" } else { "linear" }}"` gave three errors.

- [ ] **A buffer item can't hold a `usize`.** It is 8 bytes on the CPU and the GPU has no 8-byte integers, and buffers are copied byte for byte,
  so the cloth's `Triangle`, `Bend`, `Tether` and adjacency hold `u32` indices. `upload`, `write` and `read` could repack a type holding `usize`s
  as `u32`s (failing on one that doesn't fit), so the same struct serves both sides; per-frame buffers of `f32`s wouldn't pay for it.
- [ ] **A kernel can't capture a struct of buffers that also holds a number.** A struct all of buffers is bound as buffers (`is_handle`); one with a
  `u32` beside them is captured by reference and refused (`a shader can't capture sheet, a Sheets, which doesn't copy`). It could bind its
  buffers and send its numbers as uniforms. `packages/cloth/gpu.som` keeps its collider count in a one-item buffer.
- [ ] **A kernel binds every buffer of a struct it captures, read or not.** Capturing a cloth's `Sheets` to fill one of its own buffers binds that
  buffer read-only as well as the one written, and wgpu refuses the dispatch (`conflicting usages`). Binding only the fields the kernel reads
  would let it; meanwhile `packages/cloth/gpu.som` captures single buffers there. The borrow checker can't see it either: the aliases a kernel
  needs (`gpu::Buffer { id, len }` of another) hide it from it.
- [ ] **An array has `slice(len)`, a list `as_slice()`**: `[n].as_slice()` doesn't exist, and what `slice` on an array takes isn't obvious. One name for
  the whole of it, on both.
- [ ] **An optional can't be a uniform.** A kernel that captures an `f32?` (a worn cloth's backstop) is "the host can't give the GPU `backstop`, a `f32?`", though a
  buffer's items can be optionals. `packages/cloth/worn_gpu.som` passes it as a flag and a number. A `From<&T?> for gpu::Uniform` for each `T` that has one
  would let it.
- [ ] **`gpu::Buffer { id, len }` can't tell its item type from how it is used after.** An alias of another buffer needs `let b: gpu::Buffer<u32> = gpu::Buffer { … }`.

### Standard library

- [x] **`f32::signum`** is missing.
  Done (2026-12-11): `f32` and `f64` have `signum` beside WGSL's `sign`. Test: `std_lib/list_copied_and_float_signum`.
- [x] **A list has no `remove`, `swap_remove` or `retain`.** Taking an item out of the middle of a `List` meant a `swap` and a `pop`, and keeping some a new list and a loop that moves the
  old one out (which can't be done through `&mut self`). Done (2026-12-10): all three. Test: `std_lib/list_remove_and_retain`.
- [x] **A list can't be copied.** Each copy of a `List<u32>`, `List<Vec3>` or `List<Mat4>` was a loop (`indices_of`, `Garment::copy`, the tests' `pulled_to`). A `copied()` for a list of
  `Copy` items, or `Share` for a list of `Share` ones.
  Done (2026-12-11): `list.copied()` for `Copy` items (`List::from(list.as_slice())` already did it, unnamed). The prover doesn't know the copy's length yet.

### Tools

- [ ] **A C import isn't made again when a header it includes changes.** `packages/jolt` imports `jolt/jolt.h`, which includes `jolt_ext.h`; after `jolt_ext.h` got two functions, every program
  said "cannot find function `jolt_ext_body_contacts`" until its `.build/imports` was deleted, and each program has a copy of its own (`packages/jolt/.build`, `packages/tria/.build`,
  `example/level/.build`). The import should be keyed by every header it read, as a C compiler's dependency files are. (It also needed `make -C packages/jolt/libs/jolt` before it found them,
  which may be the same staleness.)

### Libraries

- [x] **`ecs`: `removed<T>(since)`, `take<T>(e)`/`put`, `added<T>(since)`, `with2<A, B>()`.** Only `changed` exists. Without `removed` the wardrobe never hears a garment was deleted
  (its cloth and its mesh stay); without `take` it can't be a component (it writes the wearers' `Actor`s while it reads the garments, and a world lends one component at a time).
  Done (2026-12-10): `added`, `removed` (by `remove` and `despawn`, a log in each column), `take`/`put` (lent out: neither removed nor added, but written when put back), `with_both`. The
  wardrobe undresses what is taken off and is a component of its own entity, lent out to update the world. Tests: `ecs` `a_component_is_added_once…` and four more.
- [ ] **Gizmos can't draw a mesh's edges.** 2048 shapes, and each pixel of the pass goes through all of them: a coarse body's 6000 edges don't fit, and raising it slows every pixel. A pass that
  draws lines as lines would.
- [ ] **`cloth`: Offset Geometric Contact with self contact (`docs/cloth.md`, 4).** Offset faces, vertex-facet and edge-edge contact sets, the two-stage energy,
  lagged friction, and the bound per vertex with contacts found again at 1%, on the CPU and the GPU, where its guarantee holds (the cloth moved only
  by its sweeps). Tried against the body first (3e) and dropped: the guarantee doesn't hold for a body driven by animation, and finding contacts
  again mid step made the solve hypersensitive (a millionth apart grew to 10 cm in a step); check that with a nudged run when it comes back.
- [ ] **A mesh moved on the CPU each frame has no motion of its own.** A garment's cloth is drawn as a mesh of the character held all by the root, its corners written each frame
  (`Character::rewear`): what the temporal passes are told it moved by is the root's, not the cloth's, so cloth that flaps smears. A mesh given last frame's corners too would carry it.

## Game engine (tria) and the third person shooter (2026-12-12)

- [ ] **The camera is a physical drone that follows the player.** Now the player's `late_update` puts the camera exactly where the mouse says (a ray from the pivot shortens the arm if something is in the way: `example/tps/player.som`).
  Instead the camera is an entity with a body in the physics world (a `Drone` component and behaviour, the engine's: a game gives it what to follow and how it flies) that is pulled towards a point behind and above what it
  follows, by a spring and a damper with a top speed and acceleration, so it lags, swings out round a corner and settles; it collides with the level and doesn't clip in or through (this replaces the spring arm), keeps its
  line of sight to what it follows (when something comes between, it goes to a spot from which it can see: up, or round), and turns to look at it, eased. The mouse then moves what it tries to be at (the offset around the
  target) and not the camera itself. Open: a `CharacterVirtual` (kinematic: slides, can't be pushed) or a dynamic body pulled by a force (it can be hit, and wobbles); stepped with the physics at 60 Hz and drawn
  interpolated, so it doesn't stutter; the demo's trauma shake (`camera_noise_shake_effect.gd`) and the aim zoom (a shoulder offset) as things the drone is given; what the F1 screen's Properties show of it.

## Subsurface scattering (2026-12-12, see docs/graphics-settings.md section 9)

- [ ] **Future extension: skin as a component on the figure.** Now `tria::give_skin` stamps `model::Skin::human()` onto the meshes it names (Dante's head and bare upper body) before the model becomes a `Character`, so
  the values (which are estimates, not tuned against a reference) can't be changed in the F1 inspector and every figure has the same skin. A `Skin` component next to `Actor` would hold the scatter colour (the profile's
  albedo) and the distance of each colour, the strength, the tail and the thickness of the thin parts, and a skin tone (a tint on the base colour, for variation between figures without new pictures), and which meshes are
  skin (a checkbox for each, as `Actor` has for being drawn). `ecs::Visitor` has `color`, `vec3`, `float` and `boolean` for it. It writes into `Character::materials`, which is public. Needs: `Frame::update_materials` writes
  the combined buffer only when the characters or their material counts change, so an edit wouldn't show: `Character` needs a version that the key includes. `recast` (a figure made another model) has to put the
  component's values on the new model, where it calls `give_skin` itself now.

### Found writing the particle system (2026-12-18)

- [x] **The tidy job's suggested fixes changed what code does, and broke main on macOS and everywhere that reads JSON.** `4b1ca6f1` (CI, 2026-12-17): `@if MACOS { return … } else { @if WEB { … } else { … } }` became `@if MACOS { return … }` then `@if WEB { … } else { … }`, so on macOS the last `else` was compiled and didn't check (`std/io/error.som`, `std/io/dir.som`, `std/math.som`); in `packages/json/json.som` it took out `else`s after branches that don't always leave (its brackets taken out were fine, as bitwise operators bind tighter than comparisons in som). Mended in `2e065d3c` (std's `@if` elses, json, the needless-else fix never given for an `@if`) and `3ea1f6c4` (unused `use`, unused parameter, `;` before `}`, needless `else`). What was left: every hint was worked out from what checking for one system sees, and the branch of an `@if` for another system isn't resolved at all (one on a constant, `@if DEBUG`, isn't checked; one around items isn't even parsed). So `let mut flags … @if MACOS { flags = … }` checked on Linux had "doesn't need `mut`", and `2380bab6` took the `mut` off `flags` and `layer` in `packages/sdl/sdl.som` (macOS stopped compiling) and off `repeating` (the web would have), and `&mut` off `example/cui`'s `script`, which the web's `script` in a top-level `@if WEB` still takes. Now `crates/driver/src/unseen.rs` keeps the branches not checked (with `Ast::skipped` for top-level ones), and no hint is given that a name written there could make wrong: an unused variable, a needless `mut` or `&mut`, an unused `use` or private item, `T!` never fails or `T?` never `none` (of a function named there), `.with_index()` not needed; the prover's settled conditions, `get(i)` as `[i]`, needless casts and `@` calls aren't said in a function with such a branch, nor `else` never runs of a call of one; and a loop isn't said to never repeat because of an `@if WINDOWS { return }`. `tests/corpus/fixes/` checks it, with a new `// fixes: none` header. Put back: sdl's three `mut`s, cui's `&mut`. Still rough: only the words in such a branch are known, so a name written there for something else keeps a hint away too; a hint on code inside a branch not checked (`if n < 0 { return none }` → `return none if n < 0`) is still given, from its text alone; a conversion of what a `c::` function gives can be needless on one system and needed on another (C types differ per system), and only holds today because the other systems' types are narrower; and on macOS `som check --platform x86_64-linux-gnu` can't check what uses SDL or wgpu (no headers for Linux or Windows), so a fix that breaks another system is only found where that system's headers are.
- [x] **`while x` with `x: T?` isn't allowed, though `if x` narrows.** `while at { let here = at else break … }` is "expected `bool`, found `Entity?`". Wrote a `loop` with `let up = … else break`. `while x { … }` narrowing as `if x` does would read better. Fixed (2026-12-21): `while x` of an optional narrows `x` in the body, until the body changes it, as `if x` does (and so a `match x { none => … }` in such a body is an error, as in an `if`).
- [ ] **Iterating `&list` of a `Copy` struct gives values, `list.get(i)` gives references.** `for e in &queued { let b = *e }` is "cannot dereference `Emit`"; `queued.get(i) else …` then needs `*e`. Likewise `frame.particles.get(k)` on a `List<*T>` gives a `&*T` with no `.at`, while `for p in &frame.particles` gives what has one. Pick one.
- [x] **`Material::adding()` still tests and writes depth.** Additive particles hid each other until `flat()` was set too, a name that says "user interface", not "no depth test". The modes (`flat`, `adding`, `over`, `bias`, `after_prepass`) are flags set before the first draw, and which go together is found at run time. A state given once (`blend`, `depth: test/write/off`) would say it. Done 2026-12-18: how a material draws is given where it's made, `.blend(Blend::Added).depth_test(DepthTest::Off)`, and where it draws is a `Destination` of its kind, one `draw`.
- [x] **A fragment shader has no pixel position.** `realtime::effects` and the glass work out which pixel they're in with `camera.project(position, w, h)` from the world position passed on, to read the G-buffer there (the `@builtin(position)` item above). Done 2026-12-18: `gpu::pixel()`, and the particles and the glass use it.
- [x] **Projecting to clip space with the jitter is copied by hand.** `gbuffer::projected` has it, private; `effects::place_sprite` repeats its four lines. `gpu::Camera` has `project` (to pixels) but no `clip(position, aspect, jitter) -> Vec4`. Done 2026-12-18: `gpu::Camera::clip(position, aspect, jitter)`.
- [ ] **A draw over a pool has to draw all of it.** `draw_target_instanced` takes a count from the CPU: the particles draw every slot, the dead ones as nothing. There's no indirect draw or dispatch (a count a kernel wrote).
- [ ] `docs/shaders.md` "Not yet" and the item above list instancing, which `Material::draw_instanced` and `gpu::instance()` do.

### Found giving materials one draw (2026-12-18)

- [x] **A method chain can't go on to the next line.** `let p = P { x: 1 }` with `.up()` on the line after is `self.up()`, "`self` only exists in methods": a line that starts with `.` is a field or method of `self`. So a material's builders go on one line, `wgpu::Material::new(place_sprite, shade_sprite).blend(wgpu::Blend::Added).depth_test(wgpu::DepthTest::Off)`, which is long. A line starting with `.` after an expression left open (no `self` in a free function, or always where the line before can go on) could carry it on, as Rust's and Swift's do; or the `.x` shorthand could need `self` in scope and be a chain elsewhere. Fixed (2026-12-21): a line starting with `.name` goes on the line above it when it is indented further (or as far as a `.name` line above it that does); at the line's own indent it is `self.name`, and the formatter keeps such chains on lines of their own.
- [ ] **A trait's method is `pub` in the trait, and can't be in an impl** ("`pub` on a method of a trait's impl"), but without it in the trait, calling it on a value is "`place` is only called through `Destination`". Fine once known; the first error could say the trait is where `pub` goes.
- [ ] **`Color<Linear>` is "cannot find type `Linear`" in `packages/rndr/scene/sky.som`**, though it works in `tracing.som`. `scene` uses `model::gltf`, which has enum variants named `Linear` (an interpolation and a texture filter), so the shorthand seems to find two and say it found none. Wrote `Color<ColorSpace::Linear>`, as the rest of that file does. The error should name both `Linear`s, or the variant shorthand of a type argument should only look among the parameter's own enum (`ColorSpace`), where it can't be ambiguous.
- [ ] **The shader compiler can't tell a `Color` from a `Vec4`.** `distinct` types are gone by MIR (a type argument keeps its distinct type since 2026-12-18, `Subst::apply_kept`, but a value's type is what it's made like, as codegen wants one C type for both), so any vector of three or four floats a fragment shader gives is drawn as a colour, and only `wgpu`'s `gpu::Pixel` bound (now colours alone, 2026-12-18) keeps a `Vec4` out. With `distinct` kept to the shader compiler, a `Vec4` could be a target of its own (`Material::targets`) and `gpu::shader(f)` refuse one where a colour is wanted.
- [ ] **`som check --fix` mends "can't tell `i < xs.len` holds here" by wrapping the call in `if i < xs.len { … }`**, which quietly skips what it did (a GPU buffer's write, in `example/nbody`), and in `vec3(a.get(i), b.get(i), c.get(i))` guards only `a`, so `b` and `c` still don't prove. For a buffer the fix wanted is `clamped(i)`, as `rndr` reads; a fix that changes what runs should be a hint the program chooses, not one `--fix` applies. Undone in nbody, whose three errors stay (2026-12-18).

### Found taking the stage markers away (2026-12-18)
- [ ] **What can run where doesn't see a shader passed through generic code.** With `@vertex`/`@fragment`/`@compute` gone, `driver/src/targets.rs` finds shaders by a function named straight in `gpu::vertex(f)`, `gpu::fragment(f)` or `gpu::compute(f)`. One passed to `Material::new(vertex, fragment)` reaches the request as a type parameter inside `wgpu`, so a `println` in it isn't reported with its chain (`chatty → helper → println → c::printf`); the shader compiler stops it instead, as it does a closure's. Run that check on MIR, where `stages` knows every shader asked for, and closures would get the chain too.
- [ ] **A function asked for as two stages is the first one asked.** `mir.stages` is keyed by the GPU instance, so `gpu::vertex(f)` and `gpu::fragment(f)` of one `f` compile both as whichever came first. Their signatures can't both fit, so it's only the error that would be odd; key by (function, stage), or say it's asked for as both.
- [ ] **`gpu::fragment(5)` written where it isn't run while compiling only fails when run.** A request of what isn't a function or a closure gives `None` at lowering, because generic code (`Compiled::closure(entry: &U)` with a uniforms struct for `U`) instantiates requests that never run. A check at the call site, of the type written there, would catch the plain mistake; `@gpu::fragment(5)` already fails while compiling.

### Found splitting packages/wgpu/wgpu.som (2026-12-18)
- [ ] **A trait's methods are file-private or `pub`, nothing between.** `mod fn` in a trait is an error ("a trait's methods are as visible as the trait"), yet a method without `pub` can't be called with `.` from another file of the same module. Splitting `wgpu.som` made `Attribute::format`/`bytes` (a `pub` trait) and `Texel`'s methods `pub` only so `material.som` could call them, which puts them in the package's API. `mod fn` in a trait should mean callable within the module.

### Found writing vertex shaders as closures (2026-12-18)
- [ ] **`gpu::Shaders` doesn't tie its two closures together.** Nothing in `Shaders<V, F>` says that what `V` passes on is what `F` takes: only `Material::closures`' bounds do, so `gpu::vertex(&pair)` alone takes any pair. `passed: 0.0` in a vertex closure that isn't bounded is an `f64`, and the shader compiler then says it can't be passed on. A struct can't bound its type parameters by each other (`V is fn(A) -> Vertex<S>, F is fn(S) -> P`, with `S` not a parameter of the struct).
- [ ] **A closure asked for alone and as one of a `gpu::Shaders` is compiled once, as the pair's.** `mir.paired` is keyed by the shader's function, as `mir.stages` is. Rarely hit (a pair is written as a struct literal), but the request should be the key, not the shader.
- [ ] **`Material::closures` draws a colour only.** No `closure_targets` (`Targets<T>`) or depth-only one yet. It compiles the pair in `load`, where `gpu::vertex(uniforms)` is instantiated for every material's `U`, the plain structs' too, which only fail if run (they aren't: their sources are set where they're made).

### Found typing a material by its colour (2026-12-18)
- [x] **A distinct type's arguments are gone by lowering.** `Color<Opaque, Linear>` reached lowering's impl lookup as the `Vector<3, f32>` it's made like (its id collapsed into the vector's when a type was rebuilt from its parts, in `Subst::replace` and `resolve_assoc`), so `impl Fmt for Color` was picked for a `Color<Linear>` too. Fixed (2026-12-18): a type argument keeps a distinct type's own id (`Subst::apply_kept`, rebuilding from `TypeTable::parts`, what it was written as), so an instance for `Color<Linear>` is its own, and `match_type` matches two written forms, binding an impl's `A` and `S`. A value's type in MIR is still what it's made like; `match_made_like` stays for a type given that way.
- [ ] **Light drawn to the screen says `Screen doesn't implement Destination<Color<Alpha::Opaque, ColorSpace::Linear>>`.** It should print `Color<Linear>` (defaults left out, variants unqualified) and hint "tone map it first, `.aces().to_screen()`".
- [x] **A `Target` takes light whether or not it's `hdr`.** Whether it holds 16-bit floats is a run-time bool (`gpu.target(w, h, samples, hdr)`), so `Color<Linear>` drawn to an 8-bit target compiles and clips at 1. A `Target<S: ColorSpace>` would say it in the type. Done 2026-12-18: there is no `Target`; a texture drawn to is a `gpu::Texture<F>` (`gpu.blank<F>`), and light only draws to `f16x4`.

### Found merging `Target` into `Texture<T, S>` (2026-12-18)

- [ ] **A std that doesn't compile shows as every package's `use` not found**: with an error in `std/gpu/history.som`, `som check example/level` said only "module `tria` not found", "module `wgpu` not found" and so on, not the error in std (`som check std` showed it). The std error should be what's reported.

- [ ] **A texture's `width` and `height` are `i32`, an `Image`'s `usize`**: a size can't be negative, so `Texture`, `TextureArray`, `Cube` and `DepthMap` should keep theirs unsigned (`u32`, or `usize` as `Image` does), and `gpu.blank`, `resize` and the rest take them so. Moving rndr's images to textures needed casts both ways (`picture.width.max(0) as usize` for `Exposure::meter`, `light.width as i32` for the denoiser's resize), and the prover can't tell an `i32` size fits a `usize`. Pixel positions stay `Vec2i`, which can be off an edge.

- [x] **A struct written without its arguments in a `let` annotation ignored their defaults**: `let cube: gpu::Cube = gpu.cube(8, 2)` left `T` and `S` to be worked out, and nothing did. One whose every parameter has a default is now that type; `List`, with none, is still worked out from the value.
- [x] **`Color<Linear>` was ambiguous where the program had a variant `Linear` of its own** (rndr wrote `Color<ColorSpace::Linear>`): a bare variant argument is now looked up in the enum of the parameter it goes to, `S: ColorSpace` (`Names::value_type`), placed as typeck places it.

- [x] **An impl's bounds on its parameters weren't checked when it was taken for a type.** `impl Can for W<T> where T is Four` made `W<B>` a `Can` though `B` isn't `Four`, and an inherent impl's methods (`impl Box<T, S> where T, S is Can<T>`) were a type's whose arguments didn't meet them, so `mask.written()` compiled for a byte mask. Fixed in typeck (`ImplInfo::bounds`, checked in `find_impl_within`), which found that a distinct integer wasn't `Copy` to a blanket impl's bound (`Score: CopyOf<&Score>`), fixed too.
- [x] **An impl's bound with arguments was checked as the trait alone**: `impl  where T, S is Holds<T> …` took `S` for any `Holds`. Its arguments are now what the impl's parameters were matched to (`impls::applied`), `I::Item` through the impl that gives it. Bounds written on an impl were resolved once per method, naming the last method's copy of the impl's parameters; `Checker::in_impl` maps them back. Still any: an argument made of known types into one that's never been made, `Holds<Vec<Foo>>` with no `Vec<Foo>` anywhere, as the impl lookup can't make types.

- [ ] **An `@for f in T` loop variable replaces `f` in a path too.** In `@for f in T { Fmt::f(&s.f) }` the trait method `Fmt::f` became `Fmt::<field>` ("cannot find function `Fmt::impossible`"). A loop variable should only stand for itself where it's a whole name, not a segment of `Trait::f`. Worked around by naming the method otherwise.
- [ ] **An `extern` function couldn't take type parameters.** `extern "wgsl" { fn textureSample(texture: &gpu::Texture, …) }` took only the default `Texture`; the parser now reads `fn textureSample<T, S>(texture: &gpu::Texture<T, S>, …)`, which the shader compiler doesn't mind, as WGSL's takes any texture. A C extern with type parameters means nothing and isn't refused.
- [x] **A kernel can't write a `Texture`.** It can now, `texture.written()` and `set`, where WebGPU lets one (`gpu::Writable`): four channels of bytes or halves, floats of any. Not one byte (`Texture<f32, gpu::Byte>`), nor read and written in one pass. rndr's masks and light, which kernels write and update in place, are still `Image<Vec4>`s of 32-bit floats: moving them needs each pass updating in place to read last frame's texture and write another. Drawing a struct to several textures at once, a field each, would let a G-buffer have byte masks and half-float light.
- [x] **`TextureArray` and `Cube` took `hdr: bool`**: they're `TextureArray<T, S>` and `Cube<T, S>`, as `Texture<T, S>` is; a `wgpu::Layer` or `Face` of one takes a material of its `T`.
- [ ] **A function's type parameters can't have defaults.** `gpu.blank<Color<Linear>>(w, h)` can't be written for `blank<T, S = T::Storage>`: "cannot infer the type". Worked around by naming the type where it's kept, `let light: gpu::Texture<Color<Linear>> = gpu.blank(w, h)`. A default for a function's parameter, as a struct's has, would let the first be written alone.
- [ ] **A missing gpu type is said to be "`som::gpu` isn't imported"** where the module is imported and the type's simply not there (a name from before a rename, `gpu::Target`): the hint should say the module has no such item, and name a near one.
- [ ] **Data pictures' mipmaps are averaged as colours**: a normal map's, a roughness map's levels are made as a colour's are, which bends normals that are averaged. A `Texel` saying how its levels are made (as numbers, normalised) would do it.
- [ ] **A long `impl … for &mut gpu::Texture<A, S>` laid out a type argument a line can't be formatted**: written `for &mut gpu::Texture<\n    Color<Translucent, C>\n    S\n> {`, as the formatter lays out a return type's, `som format` says it "parses as another program" and leaves the file. Written on one line it's kept. An impl's `for` type should take its arguments a line each as a return type does.
- [ ] **No BC6H or BC7 yet**: `gpu::Bc6` (half-float light, an HDR sky) and `gpu::Bc7` (colour at BC3's size, better looking) are left out until `packages/image` encodes them.
- [ ] **A picture whose kind is found out on loading is a `Texture<T, gpu::Chosen>`**, rndr's `scene::Picture`, and a plain texture is made into one with `.chosen()`; a `Texture<T>` and a `Texture<T, gpu::Chosen>` don't mix otherwise. Fine as it is, but a texture of any storage taking `any` storage would do away with the call.


### Found adding `gpu::Rgb10A2` (2026-12-19)

- [x] **A struct fragment output drew every field to a 32-bit target and packed them into an `Image<T>`**: a struct marked `@Targets`, of `Texture<T, S>`s and a `DepthMap`, is drawn to a field a texture, each kept as its `S` says (`gpu.targets`, `Material::draw`). Done 2026-12-19; rndr's G-buffer doesn't use it yet.
- [x] **No integer textures**: `Texture<u32>` (`gpu::Unsigned`, R32Uint) and `Texture<i32>`, `<Vec2i>`, `<Vec4i>` (`gpu::Signed`) are textures now, `get` loads them (`Texel::load`, WGSL `texture_2d<u32>` and `<i32>`, a bind group layout of that sample type). `sample` on one is a WGSL error, not a Fluent one. Done 2026-12-19.
- [ ] **Calling `S::kind()` from an impl's method made a struct of targets crash the compiler**: `impl Target for Texture where S is Drawable { fn made(…) = gpu.drawable(…, format_of(T::channels(), S::kind() else Stored::Byte), true) }`, which a `@Targets` struct's generated impl calls, panicked in `som_lower` ("MIR only has concrete types", `with_type_args`). Workaround: the method calls a function with the parameters of its own (`bare_texture`, `texture_part`) as `blank` has. Not reduced: the same shape with traits and structs of its own, no `som::gpu`, compiles and runs (2026-12-23).

### Found moving rndr's G-buffer to a struct of textures (2026-12-19)

- [x] (done: `gpu.draw_ms(&targets)`, be50c28e) **The G-buffer's draw time isn't reported**: `Gpu::draw_ms` and `pack_ms` belonged to an `Image`'s `Rendered`, which a draw to a struct of targets (`Surfaces`) doesn't make, so the real-time renderer's "raster" pass has no `gpu_ms` (`--profile` still times its render passes), the viewer's row says 0, and reallife's `Pack` pass is gone with the packing. A timer for the draws to a struct of targets (the first draw's start to the last's end) would give it back.
- [ ] **`fit` and `fit_points` of a struct of targets are `fit_targets` and `fit_points_targets`**: written `fit<T is Targets>(&mut self, set: &mut T)` beside the `Image` and `Texture` ones, a call on a `Texture` was "ambiguous call to `Gpu::fit_points`", as if the bound `T is Targets` didn't tell a `&mut Texture<_, _>` from it. An overload that is the only one whose bound holds should be picked.
- [ ] **`Surfaces` is `@Copy`**, as `Image` is, because a viewer's uniform struct holds it by value; a copy of it is a second owner of the same textures, which `&mut` doesn't stop. The same of every handle type.

### Found making the G-buffer's depth reversed (2026-12-19)

- [ ] **A struct captured by reference is lent only if it holds nothing but handles**: a `&Surfaces` (textures and a depth map) is captured by a kernel closure as it is, and the same struct with a `Camera` and a `Vec2` beside the textures is "a `Surfaces`, which doesn't copy", though it's `@Copy`, and the hint says to copy what it reads (`let camera = h.camera`). The compiler knows which fields the closure reads (`copies_read`), so it could copy them itself, as capturing the struct by value does. Wrote: `let h = &held; gpu.fill(&mut out, (p) => h.camera.eye.x + h.part.get(p) as f32)`. Worked around by not putting plain data in a `@Targets` struct.
- [ ] **A depth that is reversed is a property of the depth map, not the material**: `DepthMap::reversed` (set by `gpu.targets`, not by `gpu.depth_map`) picks the compare (`Greater`), the clear (0) and a vertex shader's depth (`Camera::clip_reversed`), and a material drawn to maps of both kinds fails ("depth maps that keep their depths one way"). Shadow maps and `gpu.depth_map` keep 0 near and 1 far.

### Found moving the G-buffer to the 32 B layout (2026-12-19)
- [ ] The triangle is no longer written to the G-buffer (the layout has no word for it): the debug map "triangles" became "faces" (a colour for each part and way of facing), the sponza CPU check no longer counts pixels on the same triangle, and `scene::Corner::triangle` and `Passed::triangle` carry a number nothing reads. Bring it back as a debug-only target when a draw can write a struct of targets with a field more (or fewer) than the material gives, and drop the vertex attribute if it isn't wanted.
- [ ] A struct field of `Array<WGPUTextureFormat, MOST_TARGETS>` (`wgpu::Material::unwritten`), set to `Array::empty()` in the struct's constructors, made `som test packages/rndr` fail in the C compiler ("initializing `int32_t` with an expression of incompatible type `struct som_data_Array_i32_8`"): the field was declared as `som_data_Array_i32_8_2` and the literal's value as `som_data_Array_i32_8`, two C types for one array, and every field after it was off by one. `som run` of the same code was fine. Worked round with an `Array<Output, MOST_TARGETS>`, which has one type.

### Found making rndr faster on an M1 (2026-12-19)
- [x] **`(width + 7) / 8` isn't known to be at least 1 after `return if width <= 0`**: dividing by it was "dividing by `across`, which might be 0" (`wgpu::Gpu::fill_texture`). The prover knows `width > 0` there; it should carry that through `+ 7` and `/ 8`. Worked round with `((width + 7) / 8).max(1)`. No longer reproduces (checked 2026-12-21).
- [ ] **wgpu-native on Metal says it has `TimestampQueryInsideEncoders` and writes nothing**: timestamps written between passes on an Apple GPU stay 0, so every `Span` read 0 ms (sun cascades, lamp shadows, display). `open_device` no longer asks for it on Metal, and a span there is timed by the passes in it (`Gpu::spanning`). Report it to wgpu-native, or have it not say so.
- [ ] **A timed kernel inside an open `Span` isn't counted in it on Metal**: `span.fill` (and `Span::fill` of a texture) makes its own pass with its own timestamps, so the outer span's passes don't include it; the display's span shows its upscale waiting for the film curve's kernel instead. Spans should nest: a pass with timestamps of its own could write the outer span's end too, in a second query.
- [ ] **A texture's first draw of a frame clears it unless a kernel bound it as `Written`**: what a kernel or a copy wrote is now kept (`Drawable::written`), but "the first draw clears" is still the rule a reader has to know to draw over a picture (the particles onto `picture`). An explicit `load`/`clear` choice on the draw would say it where it's done.
- [ ] **A closure that captures a texture can't be called in a shader**: `aged_by(s, (p) => noise::baked(lattice, p))` in a look said "the GPU has no a `&Texture<Vector<4, f32>, Half>` inside a struct" (sic: "no a"). A closure's captures are a struct, and a struct can't hold a texture on the GPU; the same closure works as a kernel's. Worked round with a trait (`noise::Smooth`, implemented by `noise::Worked` and the lattice's texture type).
- [ ] **`impl Trait for Alias` can't find the alias**: `impl Smooth for Lattice`, where `pub type Lattice = gpu::Texture<Vec4, gpu::Half>`, was "cannot find struct `Lattice`". Wrote the type out.
- [ ] **A function named as a kernel isn't one**: `gpu.fill(&mut lattice, noise::lattice_pixel)` was "the host can't give the GPU `kernel`, a `{fn 4629}`" (pointing into `wgpu/kernel.som`). A named function with the kernel's signature should do as a closure that calls it does; the message should name the function and say to wrap it. Wrote `(p) => noise::lattice_pixel(p)`.
- [x] **`let mut least = 2.0` is an `f64`, though it's only ever met with `f32`s after**: `least = least.min(d)` with `d: f32` was "expected `f64`, found `f32`". The literal's type should come from its uses, as an integer literal's does. Wrote `let mut least: f32 = 2.0`. Fixed (2026-12-23): such a number is of the type its method is given, and an `f32` where that says nothing.
- [x] **A struct field given by name alone needs a comma when another follows on the next line**: `Skin { lattice` then `diffuse: white` on the next line was "expected `;` or `}`", though a newline separates fields everywhere else. Wrote `lattice,`. Fixed (2026-12-21): a first field written as just its name on a line of its own, with another field on the next line, is a struct literal, and the formatter no longer adds a `,` after it.
- [ ] **A `gpu::Buffer` can't be freed or resized**: `bin_lights` makes a new one (`gpu.buffer(wanted)`) when the picture's size changes, and the old one's storage stays. `Gpu::resize` does it for textures.
- [ ] **Iterating a `&List<T>` gives `T` where `T` is `Copy`, `&T` where it isn't**: `for c in list { both.push(*c) }` was "cannot move `*c` out of a reference" until `Corner` was `@Copy`, and then "cannot dereference `Corner`". The same loop changes meaning with a struct's marks.


### Found adding 3D textures and the tonemap look-up table (2026-12-19)

- [x] The prover can't tell that a product of two values each `.max(1)` is nonzero: `block / (across * down)` in `wgpu::Gpu::fill_volume`, with `across` and `down` both `(… ).max(1)`, was rejected and auto-fixed into an `if (across * down) != 0` wrapper. Workaround: `let plane = (across * down).max(1)`. Expected: a product of positives is positive. Fixed (2026-12-21): a product of two values each at least 1 is at least 1. `(width + 7) / 8` after `return if width <= 0` already proved.
- [x] A `gpu::Volume` became a `Uniform::Texture` with a made-up `Texture`, and the host searched `Gpu::volumes` for its id to know it was a volume. Fixed: `Uniform::Volume` and `Uniform::WrittenVolume`, bound with `VOLUME_ID`; the list is only read for a written volume's format.

### Found profiling the level's SSAO and soft shadows with `--profile` (2026-12-19)

- [x] `--profile` wrapped every function and timed every C call where it was called (two clock reads round each `sinf`), and every shader counted each loop with atomics on shared counters: the level ran at about 2 s a frame, a black window, the ragdoll coming apart with the time step. Done: `--profile=<pattern>` (whatever its case) times only the functions whose name holds it, and only the shaders whose entry's does count their loops; C calls aren't timed at all, their time is their caller's.
- [ ] Killing `som run` leaves the program it started running (`$TMPDIR/som-run-<pid>/program`): three level windows were left open after the `som run`s were stopped. `som run` should stop its child when it's stopped itself.
- [x] (since then: with `--profile` a span has no timestamps, so the pass has the profiler's) `--profile` leaves out every pass that has a `Span` of its own ("a shader timed by its own `ms` isn't by `--profile` too"), and rndr times every pass with one: none of the SSAO's or the soft shadow's kernels were in the report. It should take the span's timestamps rather than drop the pass.
- [ ] With a pattern, the report's shares are of the profiled functions' time alone ("the GPU was busy 6562% of the time", a kernel at 3528%): they should be of the frame.
- [ ] The report said "timing them took about 11.7 s more" for 9,109 calls of 27 functions: the cost of the timing is mis-estimated, maybe since the C sites went.
- [ ] The level's `SOM_FRAMES` and `SOM_TIMES` only count when `SOM_SHOT` is set (`tria::game`): a run with `SOM_FRAMES=300` alone goes on for ever.

### Found adding the fire's look (2026-12-19)

- [x] A vector can't be put into text: `"{early}"` with `early: Vec3` fails with "`Vector<3, f32>` can't be written into text". Expected `vec3(…)` or `(x, y, z)`, as for a tuple. Wrote its components out by hand in `packages/rndr/particles/tests.som` (`what_cools_reddens`). Fixed (2026-12-21): a `Vector` of what can be shown is shown as `(1.5, 2, 3)`.

### Found making sunsets prettier (2026-12-19)

- [ ] `som test packages/rndr` on the M1: `rndr::post::the_exposure_is_measured_from_the_matte_light_…` fails at HEAD too (and now `the_sky_counts_for_its_weight_…`): in the forked
  child, the first `gpu.fill` pipeline fails with "Metal: Unable to reach MTLCompilerService … Connection init failed at lookup", while the other 404 tests, GPU ones included, pass. Not the
  sandbox (the same without it). Likely XPC not working after `fork` without `exec` (std/testing.som), for shaders Metal has to compile rather than finds cached; why only these two is open.
  A test runner that `exec`s itself per test (or `posix_spawn`) would avoid it.
- [x] The sky's "made" shader (`packages/rndr/scene/sky.som`) failed to compile on the M1 once the moon's sky was added beside the sun's: "Compilation failed due to an
  interrupted connection: XPC_ERROR_CONNECTION_INTERRUPTED" from `MTLCompilerService`. Metal inlines every call and unrolls the fixed loops: a 32-step march with two 8-step
  `sun_left` marches in each step, for two bodies, twice each (the ground's light from overhead), was about 2,000 copies of the inner step. Worked round by lighting the
  ground from the sky at the horizon instead of marching overhead. The fix: a transmittance look-up table (height by the sun's angle, as Hillaire's has), `sun_left` a
  read of it, and the harmonics summed on the GPU from the cube instead of on the CPU (which marches 3456 directions each time the hour changes).
  Done the same day: `Air` (`Marched` on the CPU, the table on the GPU) and `Harmonics::of_cube`; the ground is marched overhead again.
- [ ] "error: a shader can't keep a buffer in a variable" comes with no place and no shader named: it was `Harmonics::of_cube`'s kernel passing a closure
  that captured the sky's cube to a generic `row_sum<L is fn(Vec3) -> Vec3>` (fine when a closure is only captured, as `Exposure::meter`'s is). Worked round with a
  trait (`Seen`, implemented for the cube). The error should say where, and a closure passed down a call could be allowed as one captured is.

- [x] **A struct literal whose first field is a shorthand on a line of its own doesn't parse**: `Side {\n    face\n    roughness: 0.0 … }` is "expected `;` or `}`", the `{` taken for a block. `face,` with a comma parses, so `sky.som` writes `cube,`/`face,`/`sun,` first, which the formatter keeps but nothing else in the literal has. A `Name {` followed by a name and a newline could be a literal, as it is once a later field has a `:`. Fixed (2026-12-21): a first field written as just its name on a line of its own, with another field on the next line, is a struct literal, and the formatter no longer adds a `,` after it.
- [x] **`[32, 64, 128][q as usize]` after `let q = quality.clamp(0, 2)` is "possibly out of bounds"**: the prover doesn't know what `clamp` gives. Wrote `if few { … } else if many { … } else { … }` in `Clouds::at_quality`. `clamp` could carry a contract (`@contract result >= low && result <= high`). Fixed (2026-12-21): an integer `clamp` has `@contract low > high || (result >= low && result <= high)`.
- [ ] **Two file-private items of one name in two files of a module clash**: a private `struct Seen` in `scene/clouds.som` and a private `trait Seen` in `scene/sky.som` are "`Seen` is defined more than once", and the trait then "can't be found", though neither file sees the other's. Renamed the struct `Found`. A file-private item could be in its file's own scope, as it's only visible there.
- [x] **A method chain broken onto lines that start with `.` is read as fields of `self`**: `layer` then `.with_technique(…)` then `.at_quality(…)` on the lines under it (`packages/tria/clouds.som`, `Clouds::for_quality`) is "cannot find variable `self`", as `.x` inside a method is `self.x`. Put the chain on one line. A line starting with `.` right after an expression could continue it (a `self` field on a line of its own is rarely a statement), or the error could say the chain was split. Fixed (2026-12-21): a line starting with `.name` goes on the line above it when it is indented further (or as far as a `.name` line above it that does); at the line's own indent it is `self.name`, and the formatter keeps such chains on lines of their own.
- [ ] **A kernel's closure captures a whole struct when it reads only some of its fields**: `(p) => … shadow_place(p, shadow.extent, shadow.centre) …` in `SkyMaker::shade_by_clouds` captured `shadow`, a `CloudShadow`, texture and all, while filling that texture: "a texture can't be written and read in the same pass" (`packing.som:37`), which names neither the capture nor the field. Took `let (extent, centre) = …` out first. A closure could capture the fields it reads (as Rust 2021's do), or the error could name the captured value that holds the texture.
- [x] **Bloom lost the GPU on the M1** (`SOM_BLOOM=15`, or the F1 slider, in example/level): the device was lost before any error said why, and every call after was "Parent device is lost". Not its shaders: each timed kernel (`wgpu::Span`) made a query set of its own, Metal allows only a few on a device, and bloom's twenty-odd kernels went past it; with timing off it ran. Fixed (2026-12-19): one set of 4096 timestamps on the `Gpu`, each timer taking its two or three for good (`Gpu::take_timestamps`); bloom is on by default (0.15). Found by stopping `BloomPass::run` early, then trying it with timing off. Also: `--emit wgsl` named each shader by its function alone, so the `closure_52`s of every file overwrote one another (168 files for 350 shaders); a repeated name now gets a number. Still open: a lost device should say why (wgpu-native's device-lost callback, with the reason).

### Found fixing "an Array that's full" in the bind group layout (2026-12-19)

- [ ] **An `Array`'s size can't be an expression**: `Array<WGPUBindGroupLayoutEntry, { MAX_BOUND + 5 }>` is "expected a type" at the `{`, and `MAX_BOUND + 5` unbraced isn't a type either. Added `MAX_ENTRIES: usize = MAX_BOUND + 5` in `packages/wgpu/wgpu.som` and wrote `Array<…, MAX_ENTRIES>`. A const expression could stand there, as it does where a value is wanted.
- [ ] **`packing.som`'s layout and bind group sized their `Array` by hand (32) beside `MAX_BOUND` (48)**: a shader binding more than 27 resources stopped the program with "failed at packing.som:364:9 in bindings: an Array that's full", with no word of which limit. `Packing::bind` already says "more than {MAX_BOUND} textures and buffers in one shader" at its own limit; the arrays now follow `MAX_BOUND`. Worth asking whether `Array::push` on a full one could name the array's type.
- [x] **The level went black after its first frame on Linux (Vulkan), with nothing said** (2026-12-19). `Gpu::draw_ms` (a struct of targets' draw time, `set.som`) kept a `DrawTimer`, three timestamps, but the draws write only two (a pass's start and end, `material.som`); reading it back resolved all three. wgpu's Vulkan resolve waits for every query it copies, so the third, never written, hung the GPU: no error, no device lost, the CPU asleep in `get_current_texture` three frames on, no image coming back. Metal doesn't wait and gives 0, so the M1 never showed it. Fixed: a struct of targets is timed with a `Timer`, two timestamps, as a `Span` is. Found by waiting for the GPU after each pass and each step of the report.
- [ ] A frame that never ends is not said: with the GPU hung, `frame` blocks for ever in `wgpu_surface_get_current_texture` and nothing is printed (the device-lost callback added in `open_device` doesn't fire either, as the driver never resets). A watchdog (a frame's wait that gives up after a few seconds and says which pass was last recorded) would have named this in a minute, not an afternoon. Also `SOM_SHOT` can't help: it counts frames, and the frames stop.
- [ ] `DrawTimer` (three timestamps, for an image's draws and its packing) can hang the same way if the image is packed before any draw has written timestamp 0 since the queries were made: wgpu resets a query set at the start of a command buffer, so an unwritten one is unavailable, and a resolve waits for it. It can't happen in the level (each pack follows a draw) but nothing says so; a `DrawTimer` should resolve only the two it knows are written.
- [x] The bind group a `Bindings` keeps (`Bindings::group` in `packing.som`) is remade when `made_for` differs, and `made_for` holds only the first 20 ids a shader binds (`k + 1 < 21`) and their count: a shader binding more than 20 (the level has shaders with 22 to 32) keeps its old group when the 21st or a later texture is swapped for another of the same count, which would show a stale picture. `MAX_BOUND` is 48; the key should hold all of them, or a hash of them. It showed as a clustered mesh of several materials without pictures (a crossbow of wood, steel and string) drawing only its first part: the G-buffer's own bindings are past 20, so the other parts' buffers weren't compared and every part drew with the first's bind group. `made_for` now also holds two hashes of every id (2026-12-21).


### Found making the shine steady at the source (2026-12-19)
- [ ] **Toksvig for a normal map's mips can't be baked into the normal map itself**: a normal map is kept as BC5 (red and green, blue made again as a unit normal's) or bytes, and the mean of the normals a minified texel covers has a length under 1, which is the roughness they should add (alpha squared + 2(1 - l)/l). A unit normal has two numbers and the length is a third, so a mip that stores the direction (renormalized) has nowhere to put it, and one that keeps the box average (as it is) loses it into a flatter normal: a smoother surface, not a rougher one. Renormalizing the mips alone would make distant bumps sparkle more, not less. The way to it is baking the length into the roughness picture's mips (`metal_rough`'s green, times the material's factor, which is known at load), which needs the two pictures' places to agree, and a picture to bake into where the material has a roughness factor and no roughness picture (most of the cobbles and stones). Not done: `gbuffer::steadied` widens the roughness by how fast the sampled shading normal turns from pixel to pixel, which sees a normal map past its smallest picture only as far as neighbouring pixels land on different texels.



### Found adding blue noise (2026-12-19)
- [ ] **`som check packages/rndr` passes where `som check packages/tria` doesn't**: a kernel that captured a `noise::Blue` (a `@Copy` struct of one `gpu::Buffer`) and passed it by value to a function called in the kernel checked fine in `packages/rndr` and was "`Blue::pair(…)` is given a buffer that isn't one captured … give it the buffer the kernel or shader captures, `&cells`" only when a program that compiles the shaders (`packages/tria`) was checked. A buffer in a struct has to be passed as `&noise::Blue` (captured as `&*blue`, the way `&*surfaces` is), not by value. Checking a package that only has kernels in it should say so too, and the hint should name the struct, not `&cells`.
- [x] **An index of `x.min(n)` is proven written as a `let`, not inline**: `weights[(k).max(0) as usize).min(168)]` was "possibly out of bounds", `let k = (…).min(168); weights[k]` wasn't, and `energy[blue_spot(x, y).min(4095)]` was too until `blue_spot` got `@contract result < 4096`. The prover knows what `min` gives of a variable and not of an expression in the brackets, nor of a call's result without a contract. Fixed (2026-12-21): each part of an `&&` in a `@contract` is taken on its own, so `min`'s `result <= other` holds where its receiver is not a followed value.
- [ ] **A worktree runs the main tree's `std`**: the compiler finds `std/` next to the folder it was built from (`SOM_STD`, `std/` beside the compiler, then the source tree), so `target/debug/som` of another tree, run in a worktree, checks the worktree's packages against the *other* tree's std: a new std file is "cannot find function" until `SOM_STD=$PWD/std` is set. A `std/` next to the program (or the package's own root) would be the one to read first, or the compiler should say which std it loaded when something in `som::` isn't found.
- [ ] **A 3 by 3 blur is not much of a low-pass for blue noise**: the spectrum of `noise::blue_picture` has a thousandth of the low-frequency power of `gradient`, but a 5 by 5 box leaves 0.0195 of it against `gradient`'s 0.0221 (white: 0.0577), because the energy of blue noise sits just above the box's first zero. What the accumulated passes blur by (3 by 3, 9 by 9 where history is short) takes less out of it than the spectrum says. A wider-reaching blue noise (sigma 2 or more) or a blur that goes with it might do better; not tried.




### Found adding the view of quads (2026-12-19)
- [ ] **The view of 2 by 2 quads** (`realtime::SHOW_QUADS`, `SHOW_QUADS_SEEN`, `packages/rndr/realtime/inspect/quads.som`; "real time: 2 by 2 quads" in example/sponza) finds the quads from the model's triangles in a kernel, as a fragment shader can't see its quad (no subgroup quad operations in the compiler or wgpu). It leaves out the skinned characters, the glass and anything that moves between frames, and ignores the jitter. tria has no list of views to pick it from (only example/sponza does): `frame.view` is set by the program. For a screenshot of the level, edit `Frame::new`'s `view`.
- [ ] **A closure that captures a `&Surfaces` can't be given to a function the kernel calls**: `launch(…, (p) => surfaces.part(p) …)` was "the GPU has no a `&Surfaces` inside a struct" (the same as the closure-with-a-texture entry above, and "`Surfaces::part(…)` is given a buffer that isn't one captured"). Worked round with a trait (`Depths`, implemented for `gbuffer::Surfaces` and a test's `Flat`), as `noise::Smooth` was.
- [ ] **A `gpu::Reading` doesn't copy, and `gpu.take(self.reading, …)` in a method moves it out of `&mut self`**: wrote `gpu::Reading { id: self.reading.id, len: self.reading.len }` to give it. A `take(&mut reading, …)` that keeps the slot where it is would say it better.
- [ ] `som check` passes a kernel whose shader can't be made (the closure above, a `Flat` that isn't `@Copy` captured by a test's kernel): the errors came from `som run` and `som test`, as shaders are compiled for the GPU there. `som check` could make the shaders too.


### Found looking for the level's hang (2026-12-19)

- [x] **`0...cpu.len` doesn't parse**: a range up to a `.field` shorthand (`for i in 0...cpu.len`, meaning `0..self.cpu.len`) is read as `...`, and the error ("missing `{`", then a cascade of "`self` only exists in methods" for the rest of the impl) doesn't say why. Wrote `0..self.cpu.len`. The lexer could split `...` before an identifier, or the error say "write `0..self.cpu`". Fixed (2026-12-21): `...` where a range goes is "a range has two dots, not three", with a fix, and read as `..`.
- [ ] **The particles' step is not one of the pipeline's passes**: tria steps them in its game loop (`Particles::step`), so its GPU time is in no report; `SOM_WATCH` prints it apart ("particle step").
- [x] **The level hung after 90 to 160 frames whenever its frames were slow** (2026-12-19): the gait stepped a run's spring (`RUN_OMEGA` 13) by Euler's step on the frame's `dt`, which grows without end once `RUN_OMEGA * dt` passes 1; at 10 frames a second it reached infinity, `.spring * .run` with a `run` of 0 made the pose NaN, and Jolt's `SwingTwistConstraintPart::ClampSwingTwist` (`Ellipse::GetClosestPoint`, a `for (;;)` until it settles) spun for ever on it, on the main thread, the window black. Fixed by stepping the spring exactly (`gait::critically_damped`). Found by `sample` on the stuck process, then a NaN probe at each step from Jolt back to the gait.
- [ ] **A NaN anywhere in a ragdoll hangs the program in Jolt** with no word of why. `jolt::World::step` could check the bodies after each step (or the inputs to `drive`, `pin`, `push`, `place`, `carry`) and fail with which was not a number. And the gait's other per-frame Euler steps (`lead`, `counter`, `spring`'s cousins) are stable only up to the 0.25 s frame cap: worth stepping by the fixed step, not the frame's.
- [ ] **On the M1 the passes' timers undercount the frame by half**: with the fires burning, the timed passes came to about 42 ms and the frame to 100 ms, of which `sample` found 90 % waiting in `nextDrawable` for the GPU. Render passes' fragment work (the particles' blended sprites most of all) seems not to be in their timestamps. Worth checking against Xcode's GPU capture before trusting `SOM_TIMES` on a Mac.
- [ ] **The CPU phases (`Game::lap`, `.cpu`) read 0 in `SOM_WATCH`'s print**, though `lap` writes through `.cpu.get_mut(slot)`: either the write goes to a copy or something resets them. The F1 CPU panel reads the same list.
- [x] **The light clusters took 53 ms a frame on the M1** (2026-12-20): `bin_into` ran a thread for each lamp, which walked every cluster its box covers; a lamp that reaches the camera's plane (the player's torch) covers the whole screen, 120 × 68 tiles × 24 slices, in one thread. Now a thread for each tile goes through the lamps: 1.3 ms. Its timer said 0.13 ms all along: two kernels through one `Span`, and the reading is resolved at the first (the cheap clear).
- [ ] **A `Span` run through for two kernels times only the first**: `Timer::read_back` resolves once, so a pass that gives one span to several kernels reports the first's time. `SOM_PASS_TIMES=1` (each pipeline pass timed whole, by `Span::outer`, the other timers off; tria's work before and after the passes too) is what found it. Either a span should time from its first kernel to its last, or giving it a second should fail.
- [x] (2026-12-22: on a Mac, a test of a program that uses libraries starts it again for itself alone) **`som test` can't compile a new Metal shader**: each test runs in a `fork()`ed child (`std/testing.som`), and a forked child can't reach `MTLCompilerService` ("Connection init failed at lookup"), so every GPU test whose shader isn't in Metal's cache fails (16 in tria at the time, the exposure ones of the entry above among them). Run in one process (as on Windows and the web), all 753 pass. Each test could be run by `posix_spawn` of the test binary with its name, not `fork`.
- [x] **A struct literal over several lines can't follow `fn f() -> T =`**: `pub fn new(..) -> Stage<F> = Stage {` then a field a line was "missing `;`, expected a semicolon after the function's value". On one line it parses. Fixed (2026-12-21): a first field written as just its name on a line of its own, with another field on the next line, is a struct literal, and the formatter no longer adds a `,` after it.
- [x] **A flickering fire threw away every average over frames, every frame** (2026-12-20): `realtime::light_print` hashed each lamp's place and brightness, and a fire's light and the player's torch change both every frame, so nothing that averages over frames (SSAO, the sun's soft shadow, the froxels, subsurface, the screen probes) had a frame before to go by. Now `realtime::LightsSeen` keeps the lights it went by and says they changed only for a lamp lit, put out, moved half a metre, twice as bright or dim, or another colour; the occlusion (`Accumulator::unlit`) and the sun's shadow don't watch the lamps at all.
- [ ] **A private function of a sibling file hides a `pub` one of the file that calls it**: `rndr::realtime::shadows` has `fn sun_seen_at` in `rays.som`; a `pub fn sun_seen_at` added to `soft.som`, called from `soft.som` itself, was "`sun_seen_at` is private to `rays.som`", as was `shadows::sun_seen_at` from another module. A call should find the one it can see, or say the two clash where they are declared. Worked round by another name.
- [ ] **Measured on the M1 and dropped (2026-12-20)**, for whoever tries again: the deferred kernel blowing the sun's soft shadow up to the picture's size itself, to save `SunSoft`'s pass over every pixel, took the deferred kernel 5.2 -> 8.6 ms for the 1.3 the pass saved (the registers again, as the cascades' lookup it had for nothing did); and at most 16 steps into the parallax's depths on `Low`, not 48, saved nothing, as the steps are already as many as the pixels the ray crosses, fewer than 16 almost everywhere. What costs on the M1 is the many passes that each read round a pixel, about 1 ms each at the picture's size.
- [ ] **`--profile` times each draw in a render pass of its own**, so what draws many small things into one target (the lamps' shadow maps: `from_the_lamp` 6.8 ms profiled, 1.1 ms for the whole pass by `SOM_TIMES`) and what's drawn to the window (the display, 3.7 against 1.0, the wait for the window's picture in it) look far dearer than they are; compute kernels are about what `SOM_TIMES` says. Draws could be timed by a span round all the draws of one material into one target, or the render pass's own timestamps kept where it holds one draw.
- [ ] **`SOM_GPU_GROUPS=1` costs the level 5 ms on the M1**: a debug group can only be pushed on the command encoder, so each pipeline pass's group ends the compute pass its dispatches share, and Metal doesn't overlap dispatches across passes. Groups pushed on the compute pass itself (as each dispatch's is) would cost nothing, but wouldn't hold the render passes between.

### Found making room for a million particles (2026-12-20)

- [ ] Since `262787a4` (`Gpu::fill_both`), rndr's four exposure tests (`post/tests.som:108`, `:120`, `:185`, `:200`) fail every run: the test's forked process can't reach Metal's
  compiler, "Unable to reach MTLCompilerService … Connection init failed at lookup with error 3", at its first pipeline (`tests.som:86`). At `abdf3103` just before, all 431
  pass. The WGSL of every test shader is the same in both, closure numbers aside, and rndr's other GPU tests pass, so it isn't a shader: a child of `fork` can't look up
  XPC services, and Metal only gets by without the compiler where it has the pipeline cached, which would explain a change to the binary breaking some tests and not
  others. A test that uses the GPU wants a process of its own made by `exec`, not `fork`.
- [ ] A kernel couldn't write a buffer anywhere but at its own index, so a particle's look, which only changes when it's born, was rewritten every step with the rest of it.
  `gpu::Scattered<T>` (`buffer.scattered()`) is a buffer a kernel reads and writes at any index; nothing stops two threads writing one item in a run.
- [x] A shader looping over an array literal, `for (off, tap) in [(vec2(0.0, -1.0), b), …]` with 12 tuples of a `Vec2` and a `Vec3` (FSR's EASU, `post/fsr.som`),
  made the display pass about 5 times slower than the 12 written out one after another (15 ms against 3 at 2560x1440 on the M1): the array is likely made a
  local `var` indexed by the loop, which the GPU keeps in memory, not registers. A loop over an array literal of known length should be unrolled where it's
  emitted (or the array never made), so it costs what the written-out code does. Written out in `post/fsr.som` for now. Fixed: lowering writes out a GPU `for` through a range of known numbers or an array written out, of up to 16 values, without a `break`, `continue` or `return` (`6-lower/src/loops.rs` `unrolls`); `post/fsr.som` loops again.

### Found porting FSR 2 (2026-12-20)

- [ ] Two files of one module each with a private `fn luma` (`post/grade.som` and a new `post/fsr2.som`): `grade.som`'s call to its own was
  resolved to `fsr2.som`'s and refused as "`luma` is private to `fsr2.som`". A file's own private function should be the one its calls find,
  and two files' private functions of one name shouldn't meet at all. Renamed `fsr2.som`'s to `luminance` (and `squeezed` to `squeezed_by_most`).
- [ ] No way to read an `f32`'s bits as a `u32` (`to_bits`/`from_bits`, WGSL's `bitcast`), on the GPU or the CPU: FSR 2 keeps the nearest depth
  with an atomic `min` of the float's bits; `post/fsr2.som` keeps whole 4096ths of a metre instead (`depth_word`).

### Found writing ecs events (2026-12-20)

- [ ] A trait impl's method and an inherent method of the same name on one generic type make a call ambiguous: `impl Bus for Events<T> where T { fn update(&mut self) = Events::update(self) }` beside `Events::update` gave "ambiguous call to `Events::update`" (candidates: the two). Expected the inherent method to win, or `Events::update(self)` to pick it. Workaround: the trait method is called `end_frame` and calls `self.update()`.

### Found making the spells glue and example (2026-12-20)

- [x] A struct literal whose first field is a shorthand one, followed by a line `name: value`, is a parse error: `model::Model {\n meshes\n materials\n pictures: List::empty() }` gave "expected `;`, found `{`" at the `{`, which says nothing of the cause; the same on one line (`Scene { world, grimoire, vitals: … }`) is fine. Workaround: `meshes: meshes`. Expected either to parse, or an error pointing at the missing comma/shorthand. Fixed (2026-12-21): a first field written as just its name on a line of its own, with another field on the next line, is a struct literal, and the formatter no longer adds a `,` after it.
- [x] `string` has no `split` (nor `lines`, `find`): reading `SOM_CAST=1,2,3` took a loop over `slice(i, i + 1)`. A std `string::split(sep)` would do. Fixed (2026-12-21): `string` has `find`, `split` and `lines`.
- [x] A statement that starts with `.add<T>()` in a method (a call of the method on self with a type argument) is read as a comparison and gives "cannot find variable `T`", which is confusing. Workaround: `self.add<T>()`. Expected `.add<T>()` to be the call, or an error that says `.name<` is read as less-than. Fixed (2026-12-21): `.name<T>(…)` takes its type arguments as `self.name<T>(…)` does.
- [ ] A name that is two things in scope gives no ambiguity error: `Caster` of the program's own package and `rndr::realtime::Caster` (a shadow caster, seen through `use tria`) made `Caster::new()` say "cannot find function `Caster::new`", where the one that was found has no `new`. Expected "`Caster` is ambiguous: `spells::Caster` and `rndr::realtime::Caster`", or the one of the program's own packages winning. Workaround: the spells type is `Spellcaster`.
- [ ] `som test <package>` runs the tests of every package it uses as well (ecs, vitals under spells: 55 tests before its own), and has no way to name one test or only the package's own. The 10 s of ecs tests each time are noise; a `--only-this` (or a filter by name) would do. `som test --filter name` (2026-12-21) names the tests to run; running only the package's own tests is still open.
- [ ] `EnterWorktree` made a worktree whose `.build/` is empty, so `som check` of anything that uses a C library (stb, cui, jolt) says "cannot find library": the libraries' `.build/extern` and the program's own `.build` had to be copied from the main checkout by hand. A worktree could look for them in the repository's main checkout, or `som build` could be told to share the cache.

### Found making the cluster LOD package (2026-12-20)

- [ ] A C header's pointer *parameters* are imported as references: `const float *positions` is `positions: &f32`, a reference to one float, so an array can't be passed (`flat.as_slice() as *` is "expected `&f32`, found `*`") and NULL can't either. That is the common case in C APIs (meshoptimizer, stb's pixel buffers, anything taking a vertex array); a single `T *` is mostly an out-parameter. Workaround: the package's own header (`packages/cluster/clod.h`) says `const void *`, which comes in as `*`, and `clod.cpp` casts back. Expected: `*T` (a typed raw pointer) for a parameter, `&T` only where it can't be an array (a `const T *` of a struct by name?), or `&[T]` taken as pointer and length; at least a way for the header to say which, so as not to change what it says.
- [ ] Pointer fields of an imported struct and pointer returns are a plain `*` even when the header says what they point to (`ClodCluster *clusters` is `clusters: *`), so every read is `(lod.clusters as *ClodCluster).at(i)`, and a `struct ClodLod *` returned needs `made as *ClodLod` before `.at(0)`. Expected `*ClodCluster`, which already exists as a type (`*Closest` in `packages/jolt`), and `.at(i)` on it.
- [ ] The glue's header has to carry its own `#ifdef __cplusplus extern "C" {` guard, since the glue (C++) includes it and som reads it as C: without it `clod.cpp` fails with "declaration of 'clod_build' has a different language linkage", which doesn't say that. `docs/package-registry.md` could say so where it says "a C++ library gets its `extern "C"` header from the glue", or som could wrap the glue's include of its own header.
- [ ] `som` has no wall clock: timing a build on the CPU took `c::clock()` (CPU ticks), as `profile::now()` is only for `@if PROFILING`. A `time::now()` or `io::monotonic()` in std would do.
- [x] The prover can't carry `if at * 2 < list.len { list.set(at * 2, v) }`: "can't tell `(at * 2) < list.len` holds here", though the condition is the same text, where `if at < list.len { list.set(at, v) }` is fine. It is as if it doesn't see `at * 2` as the same value twice (a multiplication that could overflow?). Workaround: `let first = at * 2` and test and set `first`. Expected the same expression to be the same fact. Fixed (2026-12-21): a product of a place never below 0 and a number from 2 is a place of its own (`Place::Product`), the same each time it is written, never below what it is of, and within what its range says.

### Found building the grass meadow (2026-12-20)

- [x] **A struct literal whose first field is a bare name hit again** (`Surface {\n position\n …`, `Grass {\n terrain\n …`, `model::Model {\n meshes\n …`): the same bug as above, three more times in one afternoon, always "expected `;` or `}`" at the `{`. Wrote `position: position` for the first field. The error could say "a struct literal can't start with a shorthand field on its own line: write `name: name` or `name,`". Fixed (2026-12-21): a first field written as just its name on a line of its own, with another field on the next line, is a struct literal, and the formatter no longer adds a `,` after it.
- [ ] **`NVVM compilation failed: 3` on the NVIDIA driver, printed once at start-up, and not said which shader.** It appeared with `GlobalIllumination::LightProbes` (the default) in a scene with a large extent, and again with `Sky` once the model had 800+ parts (`example/meadow`). The picture is lit as expected, so it is some pass that quietly doesn't run. The host should print which pipeline failed (its label), and the pass that owns it should be findable; I didn't find which. Worked round: `Sky` global illumination in the meadow.
- [ ] **`println` output is block-buffered when stdout is a pipe**, so a program killed or still running shows none of its progress lines (made a slow start look like a hang). Flush at each newline when the output is a terminal or not: or have `println` flush.
- [ ] **`model::simplify::simplify` on a 2-million-triangle mesh (Poly Haven's `tree_small_02`) used more than 8 GB** and was killed. Fine to 70 thousand triangles (a boulder to 12 thousand takes a moment). A scan that size needs a streaming or a clustered simplifier (meshoptimizer's `meshopt_simplify`, as a C library behind a package, is the obvious one); worked round by leaving the trees out.
- [ ] **A `List` has `get` and `get_mut` but no `set`, and no `get_ref`** (an array has `get_ref`): `list.get(i)` gives a reference for a non-`Copy` item and a copy for a `Copy` one, which is not said anywhere I looked, and `for x in &list` gives plain values for `Copy` items (`*x` is an error there). Wrote `*list.get_mut(i)? = v`. `set` is on `IndexMut` now (2026-12-21); `get_ref` and the note on `get` are still open.
- [ ] **The sun's cascaded shadow map is striped on far ground at grazing angles** (long thin dark dashes on a hillside 200 m away in `example/meadow`): acne at the coarse cascades. A slope-scaled or normal-offset bias, or fading the shadow out with distance, would hide it.

### Found timing the grass (2026-12-20)

- [ ] **A material at `roughness <= 0.55` is ray traced for its reflection, whatever it is** (`REFLECT_ROUGHEST` in `realtime/indirect/reflection.som`): grass at 0.55 made the specular pass 18 ms instead of 0.7 ms (every blade pixel casts a ray into a 7 M-triangle scene) and the frame 27 ms instead of 9. Nothing says so where a material is made; the pass's timing is where it showed. A per-material "reflects" flag (or the cutoff in `scene::Material`) would let a scene say it; for now the grass is 0.7. `Grass::roughness` also never reached the G-buffer (the fragment shader had 0.55): now `Field::roughness`.


### Found drawing clustered meshes in the G-buffer (2026-12-20)

- [ ] **A stale `.build` of an example reports "cannot find library `cui`" / "`jolt`" although `packages/cui/.build/extern/cui/libcui.a` is there.** In a fresh worktree `som build example/meadow` said so even after `som build packages/cui` and `packages/jolt`; deleting `example/meadow/.build` and building again worked. Nothing says the cache is the problem (the message lists the system directories, not the package's own `.build/extern/<name>` it looked in first). Expected: the cache is rebuilt when a library it found missing is there now, or the message says to remove `.build`. Workaround: `rm -rf <program>/.build`.
- [ ] **`som check packages/tria` says the libraries `cui` and `jolt` aren't found where `som build packages/tria` succeeds.** The check of a package that is not a program looks for the libraries beside itself. Workaround: check by building, or check the example that uses it.
- [x] **A struct literal's first field as a bare name is again a parse error** (`Sight {\n eye\n planes: …`, `Drawn {\n draw: …\n base\n }` for a later one worked): write `eye: eye`. (Already listed above for others; it is the commonest slip.) Fixed (2026-12-21): a first field written as just its name on a line of its own, with another field on the next line, is a struct literal, and the formatter no longer adds a `,` after it.
- [ ] **Clustered meshes aren't in the ray tracer's scene** (reflections and indirect light don't see them), and lamp (point/spot) shadow maps don't draw them yet; the sun and its cascades do. Not a language quirk: the design's limits, to be lifted by `Whole` meshes in the BVH and a clustered draw in `shadows/local.som`.
- [ ] **glTF `alphaMode: BLEND` is drawn as a cut-out at `alphaCutoff` (0.5), not blended**: the scene only knew MASK; a blended material was drawn opaque, so a leaf's half transparent border showed as a dark outline. Real blending (sorted, over the picture) is the transparency pass, which only takes what `glass` names. Expected: a blended material that isn't glass goes there, or at least a dithered alpha.

### Found tuning the meadow's performance (2026-12-20)

- [ ] **`clustered_stamp` overflowed a `u64`** (`stamp * 31 + mesh.version`) with about twenty meshes and stopped the program: a hash must wrap. Fixed with `*%` and `+%` (`7b233459`'s parent); worth a lint-like hint where a multiply by a constant is folded over a loop into a hash.
- [ ] **A meadow run that takes a screenshot sometimes doesn't exit** (`SOM_SHOT` + `SOM_FRAMES`), and then holds the GPU: the next run says "Not enough memory left" for a BLAS. Found by `ps -C meadow`; the guard script kills it by pid.
- [ ] **Timing a pass needs a whole run of 70 s** (5 M ground triangles and 4000 props loaded each time). A cache of what `ground()` builds, or a smaller `SOM_PROPS` level, would make a try take seconds. `SOM_CL`-style switches had to be added and removed by hand to split the clustered raster's cost.
- [ ] **The clustered raster's cost is the leaves' triangles, not the cull or the tolerance** (`FOLIAGE_FLOOR`: 0.03 4.9 ms, 0.1 6.8, 0.3 12.6 ms of raster in the meadow; 1 px to 4 px tolerance saved 0.6 ms). A floor that depends on the distance, or leaves simplified as cards (billboard clouds), would keep the canopy for less.

### Found writing packages/goap (2026-12-21)

- [ ] **A block in statement position takes the type of its last call, and an `if` with two branches has to agree on it.** `if value == 0 { .slots.remove(at) } else { .slots[at] = Slot { fact, value } }` is "expected `Slot?`, found `()`", the error pointing at the `else` branch. The `if` is the last line of its block, which gives nothing, so neither branch's value is used. Wrote `let _gone = .slots.remove(at)` in the first branch. Expected: a branch that ends in a call whose result isn't wanted is a statement, or the message says to bind or drop the value.
- [ ] **`slice.get(i)` copies and `list.get(i)` borrows**, so `actions.get(i)` on a `&[Action]` is "cannot copy `Action` out of the array" and `list.get(i)` on a `List<Action>` is fine. Same asymmetry as the open `get_ref` note above; the compiler's hint (`get_ref`) was right and I used it. A slice and a list reading the same way would be less to remember.
- [x] **No infinity for floats** (`f32::INFINITY`, `f64::INFINITY`, and nothing for `MAX`/`MIN` of a float either). The planner's `plan_with` wanted "this action is not possible here" from a cost callback; wrote it as a negative cost. Expected `f32::INFINITY` as the cost. Fixed (2026-12-21): `f32` and `f64` have `MAX`, `MIN`, `EPSILON`, `INFINITY` and `NEG_INFINITY` (the last two not in a shader, whose WGSL has no way to write one).
- [x] **`use som::hash` is "module not found" and the hint doesn't say `Hash`, `Hasher` and `Eq` need no `use`.** The hint lists `List`, `Map`, `string`, `Rc` but a trait for `impl Hash for T` is in scope too. Cheap to add to the list, since `impl Hash for` is what someone reaching for `som::hash` is about to write. Fixed (2026-12-21): the hint names `Hash`, `Eq` and `Display`.
- [x] **`for i in 0...n` (three dots) is "missing `{`, expected an opening brace for the for body"** at the `0`, which doesn't say the range is what's wrong. A typo, but a likelier one than most: say "ranges are `a..b`". Fixed (2026-12-21): `...` where a range goes is "a range has two dots, not three", with a fix, and read as `..`.
- [ ] **`List` has no `Eq`/`Hash`**, so a struct holding one can't be `@Eq @Hash` and a state used as a `Map` key (`goap::Facts`) needs both impls by hand, field by field. A `List<T is Eq>` comparing item by item and a `List<T is Hash>` hashing them in order would make `@Eq @Hash` work over it, as it does for arrays.

### Found holding a crossbow in first person (2026-12-21)

- [ ] **The sun's soft shadow search still misses thin casters that aren't right over the point.** `look_up` (`tria/packages/rndr/realtime/shadows/cascades.som`) spreads its search taps over the widest penumbra the cascade can have (up to `MAX_RADIUS`, 128 texels), whatever is really in the way, so a caster a few texels across a little to the side (a bolt's vane beside a surface) is missed by most pixels' taps and shows as grain at the shadow's rim. The texel right under the point is read first, which fixed specks inside a shadow (the bolt on the held crossbow, the floor under a thin target). A first search of a few texels, whose blockers set the radius of the wide search, would find a near thin caster, and the wide one is only needed where it finds none.
- [ ] **A clustered mesh of several materials without pictures drew only its first part** until `Bindings::group` compared every bound id (see the fixed entry on `made_for` above): nothing said that a bind group was reused for a draw whose buffers were another's. A debug check that a group is made for the ids a draw binds, in a test build, would have found it without a screenshot.

### Found making the enemies ragdolls (2026-12-21)

- [ ] **`Ragdoll::balance` did nothing: a doll was made without its `balance` layer** (`tria/simulation.som`, `add_doll`: `if false { layers.add(balance_of(…), 0.0) }`), so `set_layer_weight(e, "balance", 1.0)` had no layer to weigh and a standing doll fell over on its own within a few seconds. It is added now. Nothing says why it was off; if it was for a reason (cost, a bug in the layer), that reason isn't written down anywhere.
- [ ] **`the_man_keeping_his_balance_stands_through_a_shove_at_the_chest_…` fails at `HEAD`** (`tria/tests.som`: "keeping his balance he still stands: 1.04419 then 0.982776", the test wants 0.95 of the first, 0.992). Same numbers with the layer added by the test or by `add_doll`, and the test skips silently when `example/level/ManBaseRigged.glb` isn't there, which it isn't in a clean checkout or a worktree (the model is git-ignored), so a failure shows only where the models are. A test that needs a file should say it is skipped.
- [ ] **`Layers::add` takes a second source of a name already there**, and a source of that name is found by the first. `replace` is the call for "this one in place of that", but `add` doesn't say so.

### Found in `tria/simulation.som` (2026-12-21)

- [x] **A bare variant compared to a value wasn't found from the other side's type.** `limb.kind != Arm` (`limb.kind: LimbKind`; `Place` has an `Arm` too) is "cannot find variable `Arm`", the hint listing `LimbKind::Arm` and `Place::Arm` as if either would do. `limb.kind` is a `LimbKind`, so `Arm` can only be that one: the operand of `==`/`!=` (and `<` … of an ordered enum) should be looked up in the enum of the other operand's type, as a pattern's and an argument's expected type are. Same for `limb.kind == Arm`, with the bare variant on either side. Fixed (2026-12-21): a bare name that several enums have, beside `==` or `!=`, is the variant of the enum of the other operand (through references and optionals; either side). Resolve records the candidates (`Names::ambiguous_variants`), typeck picks one in `pick_variant` and records it as the callee; compared with something that isn't one of the enums it is `AmbiguousVariant`. Elsewhere (an argument, a returned value, a `match` arm) a bare variant of two enums is still ambiguous, see the open entry above. Tests: `enums/a_bare_variant_compared_is_of_the_enum_it_is_compared_with`.
  ```som
  enum LimbKind { Arm, Leg }
  enum Place { Arm, Head }

  fn main() -> i32 {
      let kind = LimbKind::Leg
      if kind != Arm { return 1 }      // error: cannot find variable `Arm`
      0
  }
  ```
- [ ] **`physics::BodyId` has no `==`** ("cannot apply `==` to `BodyId` and `BodyId`", "mark it `@Eq`"), so the crossbow glue (`tria/crossbows.som`, `meet`) tells that a ray back from the far side of a bone found the same bone by comparing `ragdoll_bone`'s `(RagdollId, index)` instead. A handle that names a body wants `@Copy @Eq @Hash`.
- [ ] **A type two used modules have is silently the first one's**: in `tria/crossbows.som`, `-> Place` with `use vitals` is `rndr::scene::Place`, which `tria.som` passes on, and nothing says so until a value doesn't fit. `Place::Torso` says which it looked in and offers `vitals::Place::Torso`. A bare name could be an error where two modules are as near, or a file's own `use` could come before what its module passes on.

### Found putting a hand on a ragdoll's wound (2026-12-21)

- [x] `List<T>` has no `reverse`; I wrote `let mut k = up.len; while k > 0 { k -= 1; … }` to list the spine joints from the lowest. A `reverse` (and `reversed()` on an iterator) would do it. Fixed (2026-12-21): `reverse` is on `Sort` beside `swap`, so a list, an array and a slice have it.
- [ ] `just format .` in `~/tria` reflows ten files nobody had touched (`@package.som` one-liners, `torch.som`, `rndr/…`): the tree isn't kept formatted, so a whole-repo format drags unrelated files into a commit. I formatted only the folders I changed and reverted the rest.
- [ ] `let f = (x: f32) -> Vec3 = …` is rejected with a hint to write `(x) => …`, fine, but a closure that captures three `Vec3` locals is what I wanted and I wrote a function instead because I couldn't tell whether the captures are by reference or copy; the tour doesn't say.

### Found giving ragdolls reactions to hits, threats, falls and death (2026-12-21)

- [ ] **`for x in &list` gives the element by value for a `@Copy` struct or a `usize`, so `*x` is "cannot dereference"**, while for a non-`Copy` element it is a reference. `for t in &told { world.send(*t) }` (`Threat`, `@Copy`) and `for j in &.frame.spine { mix(layer, &curled, *j, …) }` (`usize`) both failed, and the code beside them that wrote `wanted.get(joint)` with no `*` worked. I expected one rule (always a reference, or always the value). Workaround: write what each case takes, by trying.
- [x] **A struct literal over several lines needs a comma after a field written as just its name** (`WoundReflex {\n morphology\n bone: none …` is "expected `;` or `}`"), but needs none after `bone: none`. `morphology,` then newline works. Either both take commas or neither does. Fixed (2026-12-21): a first field written as just its name on a line of its own, with another field on the next line, is a struct literal, and the formatter no longer adds a `,` after it.
- [ ] **A file's private `@const` is not visible to `tests.som` in the same package**, which is where its curve is tested: I wrote `mod @const` on every constant of `hit.som`, `shot.som`, `fall.som` and `death.som` so that the tests can name where a curve begins and ends. Tests of a file's own private items would be better written beside it.
- [x] **`som test` runs the whole program's tests and takes no name to run one**: `just test .` in `~/tria` is a minute (two with the build), and trying one root test (`tests.som`) after each change costs that. A name filter, as `cargo test <name>` has, would do. Fixed (2026-12-21): `som test --filter name` (`-f`) runs only the tests with `name` in theirs.
- [x] **`println` is not in scope in a package file without `use som::io`** ("cannot find function `println`"), but the hint that offers `som::io::println` is only in the diff below the error. For a debugging print in a file that has no `io` in it, the fix should be in the first line of the message. No longer reproduces (2026-12-21): the hint under the error says `println` is in `som::io` and offers `use som::io;`.

### Found writing `--check-proofs` (2026-12-22)

- [ ] **A `@contract result >= 1` doesn't survive an `as` cast**: with `@contract result >= 1 fn atleast(n: u32) -> u32`, `100 / (atleast(0) as i32)` says the divisor "might be 0", where `(100 / atleast(0)) as i32` is fine. A cast between integers of the same width keeps what's known of a value that fits; the prover could carry `result >= 1` of a `u32` through `as i32` (it fits, so the number is the same). Workaround: divide in the contract's own type and cast after.
- [ ] **`--check-proofs` leaves some of what the prover relies on unchecked**: a struct's `@contract` is asserted for each parameter at a function's start and for `&mut self` and the result at a return (not in a property, and not at a return that gives a reference, which keeps `self` borrowed), but not where a struct is made or one of its fields written, not of a field of a parameter, and not an `each` one. `@unchanged`/`@effect`, a `@contract kernel(i) => …` and a `@require` of `each …` aren't asserted, and neither is a `@contract` of a failable or optional function, as `result` is the whole `T!` or `T?` there.

### Found writing the prover fuzzer (2026-12-22)

- [ ] **`.min` / `.max` called on an expression made from a `for k in 0..xs.len` variable gives an `i32`**: `for k in 0..xs.len { let w = (k * 2).min(b) + 1usize }` is "cannot apply `+` to `i32` and `usize`", with `b: usize`; `usize::min(k * 2, b)` is a `usize`, and so is `(k * 2).min(b)` where `k` is declared `usize`. `xs.len.max(n) + 1usize` does the same (`n.max(xs.len)` is fine). Expected a `usize` in each. Workaround: the fuzzer writes `usize::min(a, b)` throughout.
- [ ] **`a < 6 && b > (c + 0usize)` is parsed as a call with type arguments** ("missing `>`: expected a closing angle bracket for type arguments"): a `<` earlier in the condition makes a later `b > (…)` look like the end of `a<…>(…)`. Expected a comparison. Workaround: parenthesise each comparison, `a < 6 && (b > (c + 0usize))`.
- [ ] **A self-assignment `v = v` makes the prover forget what it knew of `v`**: `if v < xs.len { v = v; acc += xs[v] }` is "possibly out of bounds". Harmless, but an assignment of the same value should keep the facts about it.
- [ ] **A plain `-` that goes below 0 is no prover error, only a stop while running** (`let s = a - b` of two `usize` parameters checks): fine as designed, but it means a generated program with one such `-` stops at its first bad input, and `--check-proofs` only says so where the prover had shown the `-` fits.

### Found adding hints and the hover (2026-12-22)

- [ ] **`let mut x = frame *% 2654435761 +% (salt as u64) *% 40503` has a `*%` that can't wrap** (`~/tria/magic.som:39`, `~/hiraeth/raid/enemy.som:178`): the `needless wrap` hint finds `*% 40503` of a `u64` below `2^16`. Left as it is, since the line is a hash written with `*%` and `+%` throughout; the hint is right that the plain `*` would do, and wrong that it's worth changing there. A hint that stays quiet where every other operator of the line wraps is one way to say it.
- [ ] **The fix for `%` of a divisor that's always 0 offers "check it first"**, which can never help: the error should say the divisor is always 0 and offer nothing.
- [ ] **The hover's "known here" is only of integer variables and fields**, and only what `range_of` and the facts' bounds say of them: not a `bool`, an optional (`x` is `some` inside `if x`), a length of an array held in a field, or what a `@contract` says of a struct. `Analysis::known` is worked out only when `Options::knowledge` is set, which the editor does.

### Found making `Quat` and `Matrix` generic (2026-12-22)

- [ ] **`impl Copy for Column<T> where T is Copy` isn't known of a `T is Copy` in generic code**: in `impl Table<T> where T is Copy { fn first(&self) -> Column<T> = .columns[0] }`
      with `columns: [Column<T>; 2]`, it's "cannot move `self.columns[_]` out of a reference". An `[T; 2]` there is copied fine. So `Matrix`'s functions are written per
      type (`@for T in [f32, f64]` in `std/data/matrix.som`) and not with bounds (`T is Default + Add + Multiply + Copy`), as `Vector`'s operators are.

### Found porting ssa's `orbit` (2026-12-22)


### Found porting ssa's `relief` (2026-12-22)

- [x] **What's known of a value is lost through a tuple**: `let (k1, k2) = ((k + 1) % 3, (k + 2) % 3)`, then `axes[k1]` of a `[f64; 3]` was "nothing is known about `k1`
      here". Fixed (2026-12-22): `pair[0]` and `size.w` are places to the prover as a struct's fields are, a field knows `hash % size` is below `size`, and `let b = a` of
      a struct knows of `b` what's known of `a`.
- [x] **`som format` wrote `Dual { v, g } * weight` as `Dual { v, g } *weight`.** Fixed (2026-12-22): after a `}`, an operator with a space after it stays one.
- The C compiler fuses `a * b + c` where the processor can (an M1 does, a plain x86-64 doesn't), so a last digit can differ between machines. Kept: it's faster.

### Found designing threads (2026-12-22)

- [x] **An `any` could outlive what the value in it refers to**: `fn boxed<W is Work>(w: W) -> any Work = w`, then `boxed(Look { at: &xs })` given back from the function
      `xs` is in, compiled, and read `xs` after it was freed. The same through a variable, or with a closure. Fixed (2026-12-22): lowering records the types made each `any`
      (`Mir::any_holds`) and which `any` a value is moved into (`Body::moved_into`), and the borrow checker follows both.
- [ ] **A conflict with a borrow that lasts until something is dropped says the wrong thing**: for `let a = look(&xs)`, then `xs.push(3)`, with `a` dropped at the end of `main`
      (an `any`, or a struct with `Drop`), the label is on `main`'s `{`: "immutable borrow used here, by the call this is an argument of", with a hint about arguments. It
      should say `a` is dropped at the closing `}`, and suggest a block around `a`, or `drop(a)` before.
- [ ] `packages/json/bench` doesn't build on macOS (`c::CLOCK_MONOTONIC`, which its header import hasn't got), and stops on `let mut best: u64 = 0 - 1`: that wants `u64::MAX`.
- [ ] `task::run` in a `@const` is refused with a hint to name a library ("say which library it's in with `extern`"), which is no help: it could be done on the spot, as `par` is.

### Found drawing a planet in tria (2026-12-22)

- [ ] **A folder of a package can't be tested alone once it uses another of the package's**: `som test packages/rndr/water`, whose `foam.som` says `use rndr::sunk`, is "`height` is only usable in module ``" of its own `mod` functions: the folder is there twice, as the program and as `rndr::water` (2026-12-23). Running the package's tests does it.
- [ ] **`som test std` fails `blue_noise_leaves_less_of_itself_in_a_blur_than_white_or_gradient_noise`**: the blue picture's averages "spread by inf, white noise's by 0", though every number is from 0 to 1 (2026-12-23, `27e463d0`). `box_spread` gives it, called three times with a closure each.
- [x] A kernel's counts in `--profile` were nonsense (a function run once an item 2,343 times): its group's counters weren't cleared. And a shader that takes derivatives had none named, as the profiler stops reading at the first line that isn't a comment.
- [ ] The importer of C headers skips a macro that names an enum's constant (`#define CLOCK_MONOTONIC _CLOCK_MONOTONIC`): `std/c/macos.som` has `CLOCK_MONOTONIC` and `CLOCK_REALTIME` written in by hand, which importing it again would lose.
- [x] A generic struct marked `@Copy` moved in generic code that asks `P is Copy`: what stands in for `P` there wasn't seen as `P`.
- [ ] `--profile`'s hint for `@variant` only sees `bool` uniforms: not `u.mode == RAYS`, nor a choice read from an array by a layer that differs per pixel, which is what sand's ripples in every ground pixel were.
- [ ] `@variant` goes by whole numbers and `bool`s. An `enum` with no fields could pick a version too, but is no uniform yet at all ("the host can't give the GPU `mode`"): it would be its number, a `u32`, in `each_uniform` and in the uniforms' struct. A comparison (`u.count > 4`) should make two versions, not one for each count: the `// variants:` line would say what's compared with (`5>4`), and `wgpu`'s `variants.som`, which reads it, work it out. Until then, a `bool` uniform set on the CPU.
- [ ] 16-bit numbers in shaders (`f16`, WGSL's `enable f16`): measured on FSR 3's last step before building any. Half as wide was 0.257 ms against 0.251 as generated and 0.237 written by hand in 32 bits on an RTX 5070 Ti, and about 6.1 ms against 6.8 for all of FSR 3 on an M1. Not worth it for this; an AMD card, or an older one, wasn't tried.

### Found giving the packages repositories of their own (2026-12-23)

- [x] **A git package can't be pointed at a folder of this computer for a while**: changing `wgpu` and a program that uses it together means editing its `@package.som` to `local(…)` and back, and a package that names it by git still gets the other copy. Fixed (2026-12-23): `@package.local`.
- [x] A program wasn't built again after `som package update` moved a git package to another commit: what it was built from didn't include the lock. Fixed (2026-12-23), with `@package.local`.
- [x] `som check --hints --fix` made `@variant if c { return x }` into `@variant return x if c`, which doesn't parse. Fixed (2026-12-23).
- [x] `som api` listed all of a C header a package imports (`mod extern::SDL3`, 2650 lines of `sdl`'s 2694), and `som release` took a header that changed for the package's code: the check for the header's banner didn't expect the stamp above it. Fixed (2026-12-23).

### Found making shaders hot-swappable (2026-12-23)

- [ ] **`a as * == b as * && c as * == d as *` doesn't parse**: the `&& c` after `as *` is read as part of the pointer type, so `c` is "cannot find type `c`" (with a hint to change it to `Fragment`, a type of that name). Written in `wgpu`'s `Material::swap_in`; worked around with a `let` for each comparison. A type after `as *` shouldn't take `&&`, or `as *` with nothing after it should end the type.
- [ ] **`println` without `use som::io`, in a file with `use som::c`, hints "did you mean `printf`?"** and offers `printf(...)`, a C function that takes a format, not `use som::io`. Without `use som::c` the hint offers `use som::io;` (see above). The import should be offered first whenever a function of that exact name is in std.
- [ ] **`som run --hot` swaps only shaders.** Next: code the CPU runs (functions called through a table, patched from a shared library of the C files that changed), each type's layout compared so a swap that can't work is refused, and a faster check (release compiler, lowering per package).
- [ ] **A host has to ask `gpu::current` to see a swapped shader.** `wgpu`'s `Material`, `Gpu::shader_at` and `kernel_at` do (needs releasing in the `wgpu` package); another host, or code that keeps a pipeline of its own, doesn't see swaps until it does.

### Found giving creatures brains in evolve (2026-12-24)

- [ ] **Calling a field as a method hints at itself**: with a field `nerves: f32`, `genome.nerves()` is "`Genome` has no method `nerves`" with "did you mean `nerves`?". It should say that `nerves` is a field, to be read without `()`.
- [ ] **A kernel that carries a big array by value takes NVIDIA's driver ages to compile**: copying a struct with a `[f32; 390]` a few times took the first dispatch from 3 s to over 50 s, with nothing said meanwhile. Worked round by keeping the array in a buffer of its own and working out each item where it goes. A warning when a pipeline takes more than a few seconds, naming the kernel, would have found it at once.

### Found importing the sockets' headers (2026-12-26)

- [ ] **A parameter that C lets be null is a reference**: `c::select(…, timeout: &mut Timeval)` can't be given none, which waits forever. The header doesn't say which can be null. `fd_set`, `addrinfo` and `sockaddr` are kept as `*` by name (`POINTED_TO` in `headers/ctype.rs`); a raw pointer given where C's parameter is a reference could be accepted instead.
- [ ] **`htons` isn't in `c::` on macOS**, where it's a macro taking an argument, which isn't imported. Work around it by swapping the port's bytes.
- [ ] **Structs with bit-fields, or packed ones, aren't imported**, as som can't say their layout: what takes one through a pointer takes a `*`.

### Found giving enums values of any type (2026-12-26)

- [ ] **`as` doesn't look through a reference**: with `header: &Header`, `header as string` is "cannot convert `&Header` to `string`", and `&Key` to `i32` too, so it's `*header as string`. What's copied, or an enum's value, could be read through it.
- [ ] **An integer variant's value has to be a number written out**: `enum Flag: u32 { A = 1 << 3 }` is "missing `}`" at the `<<`, while an `enum Speed: f64` takes any expression.

### Found making attributes structs (2026-12-26)

- [ ] **`@attribute(f, Range)` finds a field's attribute by its name, not by which `Range` it is**: where the `@for` and the field see two of the name, it's a type error in the `@for`'s copy, not `none`. The copies are written before names are resolved.
- [ ] **What an attribute is given isn't worked out while compiling**: `@Label(name())` calls `name` each time an `@for`'s code reads it. It could be a constant, once a constant can hold a `string`, or be refused where it isn't one.
- [ ] **A method, a variant or a variant's field can't have an attribute.** Nothing goes through a type's methods; `@for m in @methods(T)` would, and `Method` in `@attribute(…)` with it.

### Found making `*[T]` (2026-12-26)

- [ ] **A call in a type can't be given type arguments**: `[i32; @mem::size_of<i64>()]` is "missing `(`" at the `<`. Written
  through a function without them, `fn number_bytes() -> usize = mem::size_of<i64>()` and `[i32; @number_bytes()]`.
- [ ] **What's known of a slice of slots isn't followed through a chain**: `to.part(at, 4).put(0, x)` doesn't know the part has 4,
  where `let part = to.part(at, 4)` and `part.put(0, x)` does.

### Found making an impl bring in its struct's parameters (2026-12-26)

- [ ] **`where` can't compare**: `where S == Open || S == Paused`, `where T is u8` and `where I::Item is i32` are errors. A method for
  two states of three is written in an impl for each.
- [ ] **A method of a trait's impl can't have a `where`**, nor can a trait's method: what it asks for goes after the impl's target.
- [ ] **What a trait needs and what an enum's variants are still come after a `:`**, `trait IndexMut: Index` and `enum Key: i32`, where a
  bound is `T is Index`.
- [ ] **`impl Color` is of every `Color`, where the type `Color` is `Color<Opaque>`**, its parameters' defaults. An impl for the default
  alone writes it out, `impl Texel for Color<Opaque>`.
- [ ] **Renaming a type parameter in the editor only renames where it's declared**: `struct Held<T> { it: T }` becomes
  `struct Held<Item> { it: T }`, and the impls that bring `T` in keep it too. Its uses aren't among a name's occurrences.

### Found making a type in its own impl block `Self` (2026-12-26)

- [ ] A pattern doesn't take `Self`: `match self { Self::Circle(r) => … }` in `impl Shape` is "expected a pattern", and
  so is `Self { n }` in `impl Http`, though both are fine as values. Expected them to mean the block's type. Until then
  a variant is written alone, `Circle(r)`, and a struct by its name, which `CouldBeSelf` and `som format` leave as it is.
- [ ] **`som check --hints --fix` breaks `wgpu`**: `size_of<T>()` and `slot.capacity < size` end up an `i32` beside a `usize`, and
  `update_texture` is no longer given a `&mut` it takes. Expected it to check as before.
- [ ] **It also writes `for c in text.chars() if !ok.contains(&"{c}") return false`**, which is "missing `{`": a body without braces isn't
  read after a `for`'s `if`. Found in `registry/update.som`.


### Found checking an `@if` around items for every system (2026-12-26)

- [x] The editor warned that `c::__errno_location` doesn't exist on `windows`, in `posix_errno` (`std/io/error.som`), also with `@if WINDOWS { return 0 }` above it: only the `@if`s around a name counted. What follows an `@if` that leaves is for the other systems (2026-12-27).
- [ ] A branch left out for the target doesn't ask who calls its function: without that `@if WINDOWS { return 0 }`, `posix_errno` still gets the warning, though nothing calls it on Windows. Taking the callers into account, as `infer` does for resolved code, would make it needless.

### Found checking an `@if` among an impl block's members for every system (2026-12-26)

- [ ] `@if WEB { pub fn new() -> Self { … } } else { pub fn new() -> Self { … } }` in an `impl` is "duplicate overload", and calling it is ambiguous: `check_overloads` doesn't ask whether the two `@if`s can both hold. Expected it to work as it does around items. Until then the `@if` goes around the whole `impl`, or inside the function's body.

### Found writing a URL parser (2026-12-26)

- [x] **An enum written as a field's type couldn't be marked itself**: `Url` holds a `Map`, so it can't be `@Eq`, and `url.scheme == Https` had no `==`. Fixed (2026-12-26): an attribute above the field that's for enums and not for fields is the enum's.
- [x] **A tuple's values didn't become optionals**: `(before, after)` of two `string`s wasn't a `(string, string?)`. Fixed (2026-12-26): a tuple literal's values become what the tuple expected there has in their place, an optional, a `T!`, an `any` or a function's address.
- [x] An enum written as a field's type couldn't name the struct's type parameters. Fixed (2026-12-26): it has those it names, `Slot::State<T>`.
- [x] No method could be called on a character in quotes, `'e'.is_alpha()` or `for c in ['g', 'é'] { c.to_upper() }`: "a character has no method". Fixed (2026-12-26): it's a `char` there, as text in quotes is a `string`.


### Found adding up an ocean's waves with an inverse Fourier transform in tria (2026-12-25)
- [ ] **A `@const` `f64` converted to `f32` is "the GPU has no `f64`" in a shader.** Wrote `@const AGAIN: f64 = 600.0` and `AGAIN as f32` in a method a kernel calls. The value is known while compiling, so only the `f32` need get to the shader. Workaround: the const is an `f32`, and the CPU's code converts it (`AGAIN as f64`).
- [ ] **`som run --hot` takes 16 s from a save to `swapped in` for tria's `example/planet`** (494 files, one constant of one kernel changed, `target/debug/som`), and says nothing meanwhile, so it looks as if the save wasn't seen. A line when it starts to check (`changed: spectrum.som`) would tell. The faster check that's listed under hot-swapping is what would make it live.

### Found giving a body of Jolt's a weight, in the `physics` package (2026-12-25)
- [ ] **The importer leaves joltc's `JPH_MassProperties` (a `float` and a `JPH_Mat4`) out, and says so nowhere**: what takes one takes a bare `*`, and `JPHMassProperties` is "cannot find type". Expected the struct, or a line in the import that says which types it left opaque and why, which the error could then show. Workaround: `JoltExt_BodyCreationSettings_SetMass` in `jolt_ext.cpp`.

### Found giving the planet's sea its storms (2026-12-25)

- [ ] **wgpu: a shader that captures more than 4096 bytes is drawn with the rest missing, and nothing says so.** `Packing::word` (`packing.som`) leaves out each word past `UNIFORM_WORDS` (1024), and
      `Gpu::uniforms` then copies `bindings.size` bytes from those words, past their end. tria's `planet::Light` captures 3492 bytes; with a `[Vec4; 64]` more (4516) every frame was black, with no error. Expected:
      an error that names the shader and how many bytes it captures. `Packing::size` in `~/wgpu` stops the program with the size (2026-12-25, not released yet), but doesn't name the shader. Better while compiling: the compiler lays out the captures anyway, so a
      `gpu::uniform_bytes<F>()` that it writes, as it does `each_uniform`, would let `fill` and `draw` say `@require gpu::uniform_bytes<F>() <= UNIFORM_BYTES`. A `@contract` on `Packing` itself can't do it: `pack` gets it
      as a raw pointer from a closure, and how many values it's called with isn't known there. The limit could go up too: WebGPU promises 64 KB. Workaround: the storms are in a `gpu::Buffer`.
- [ ] A method can't be called `or`, as that's a keyword: `stands.or(found)`. After a `.` it could be a name.

### Found showing what an animal thinks in tria's planet (2026-12-26)

- [ ] **A closure that captures a narrowed optional field of a local makes C that doesn't compile.** `som check` says nothing, `som run` ends in "the C compiler rejected the generated code":
  ```som
  use som::io
  struct Seen { names: List<string>, kinds: List<u32> }

  impl Seen {
      fn name_of(&self, k: u32) -> string = *(.names.get(k as usize) else &"none")
  }

  struct Holder { seen: Seen? }

  fn main() {
      let holder = Holder { seen: Seen { names: ["one", "two"], kinds: [1, 0] } }
      if holder.seen {
          let kinds = &holder.seen.kinds
          let called = (kind: u32) => holder.seen.name_of(*(kinds.get(kind as usize) else &0))
          println(called(0))
      }
  }
  ```
  The capture is typed as what it's narrowed to and given the address of the optional: `struct closure called = {&holder.seen, kinds}` is "`struct Seen *` with an expression of type `struct som_opt_Seen *`". In
  the closure it then reads the optional's `seen` once more: `struct Seen* _3 = &_1->seen->kinds`. Expected: "two". It works when `holder` is a `&Holder`. Workaround: a method in place of the closure.

### Found building dragons in tria's `packages/creature` (2026-12-26)

- [ ] **A package that doesn't check is reported as another one that's missing.** While `packages/creature` had an error of its own (a constant defined twice), `som check example/planet`, which uses it, said only "module `cui` not found" at `use cui` in `badges.som`.
  `cui` comes in through `local("../..")`, and was found again as soon as `creature` checked, with nothing changed about the packages. Expected: the error in `creature`. Workaround: check each local package by itself.

### Found applying every hint to `example/` (2026-12-27)

- [ ] **The needless `,` hint's fix breaks an `@for` among fields.** `@for c in @columns("test.csv") { @ident(c.name): @ident(c.kind) }` in `example/test/test.som` has no `,`, but `som check --hints` says one isn't needed, once for each column, and points at the `)`.
  `--fix --hints` then removes that `)`, and the file no longer parses. Expected: no hint, as no `,` is written. Workaround: put the `)` back.

### Found qualifying the packages' functions (2026-12-27)

- [ ] **A name that isn't found in an `@for` is only said for the first type it's copied for.** `resolve_copies` drops the errors of every copy but the first. In `dessert`'s `derive.som`, `read_only(…)` in the `@for f in v` of an enum's variants isn't there in the first copy, whose variants hold nothing, so all that was said was "cannot infer the type of this expression".
  Expected: "a function of another file is written with its module: `dessert::read_only`". Errors of later copies could be left out only where the same place has one already. Workaround: read "cannot infer" there as a name that isn't found.

### Found replacing `@fail` with `panic` (2026-12-28)

- [x] **A `@const` or `@f()` in a branch left out for this system crashes the compiler.** `fn main() { @if WINDOWS { let a = @const f() } }`, on a Mac: `names.rs`, "every constant is defined". So does `@if MACOS { } else { @panic("only mac") }`. Expected: the branch is skipped, as without the `@const`.
- [ ] **A constant of a function isn't found as an array's length.** `@const A = f()` in `main`, then `[0; A]`: "cannot find type `A`". At the top level it works. Workaround: put the constant there.
- [ ] **`@const` before what isn't a call is refused at the top level**: "a constant needs a name", though `@const f(x)` in a function is a value.
- [x] **An error while compiling in a generic function doesn't say which call asked for it.** `@if N > 4 { @panic("no room for {N}") }` in `size<N>` points inside `size`, not at the program's `size<9>()`. Expected: both, first the call.
- [ ] **What failed is printed to the program's output**, by `print_failure`'s `printf`, not to its errors (stderr).
- [ ] The packages (`wgpu`, `image`, `ecs`, …) and `~/tria` still write `@fail`: `panic(…)`.

### Found adding `som::meta` (2026-12-28)

- [ ] **What a call in a type or an `@for`'s list warns of isn't said.** `[u8; @len(3)]`, where `len` calls `meta::warn`: nothing is shown, as those are worked out before the program is checked, apart from the rest. Its errors are. Expected: said once, with the others.
- [ ] **An error in a call in a type points at the function's own first line as what's being worked out**, "while working out `len`" at `fn len(…)`, not at the `@len(12)` in the type.
- [ ] `meta`: where the call being worked out is, `Location::caller()`, for a check to say something of an argument; a type's fields and attributes as values; `@deprecated("use …")` above a function, said where it's called; a fix with a message, which an editor can apply.
- [ ] `--stack` builds the program whole, so with packages it isn't built incrementally: frames over several C files would let `som run` have it on by default at `-O0` and `-O1`. What it costs as it runs: 1.0 to 1.7 times.

### Found adding functions that `yields` (2026-12-28)

- [ ] **A method can't yield.** `fn walks(&mut self) yields { … }` in an `impl`: its struct would be `Walker::walks::Coroutine`, given `self` at each `poll`. Workaround: a function given it, `walks(walker: &mut Walker)`.
- [ ] **A function that `yields` can't have a `where`, `@contract`, `@require` or `@draft`.** They would have to be copied to what it's written out as (`2-parser/src/coroutine.rs`), each to the right one. Workaround: `<T is Copy>`, or a function of its own it calls.
- [ ] **`for x in evens()`**, over what a function `yields`, as an iterator is gone through.
- [ ] **`finish()` of one that already gave what it made fails at the function's own line**, "in finish", not at the call.
- [ ] **`i32!?` doesn't parse**, an optional `i32!`: `(i32!)?` does.
- [ ] **No `take()` on an optional**, leaving `none`: `mem::swap` with one that's `none`.
- [ ] **`Shape::Rect { w: 1 }` isn't said to need no `Shape::`**, as `Shape::Circle(1)` is, though `Rect { w: 1 }` is the same.

### Found writing the tour's `yields` section (2026-12-28)

- [ ] **Import one item: `use som::io::println`**, and `use grid::Grid` of a type, so that `println("a")` is named alone in the file without all of `som::io::*`. "module `som::io::println` not found, looked in `som/io/println`" is said of it, a program's own modules' items too. A `use` names only a module, or all it has with `::*`.
  To decide: whether several go in one, `use som::io::{println, eprintln}` ("expected identifier, found `{`"); a module and an item of the same name; `pub use` of one, which `@prelude.som` below needs. Until then, the error could say that `println` is a function of `som::io`, and to write `use som::io` and `io::println`.

### Found adding `assert_recorded` (2026-12-28)

- [ ] **An `@if` in an `extern` block crashes the parser.** `extern { @if !WINDOWS { fn mkdir(path: cstr, mode: u32) -> i32 } }`: "the parser is stuck: it keeps looking at `struct`", at the item after the block. It should work, or be an error. Workaround: an `extern` block with no `@if` in it.
- [ ] **std can't make a folder**: no `io::create_dir`. `c::mkdir` is only in `std/c/windows.som`, as the others don't import `sys/stat.h`, and declaring it by hand on Linux is refused by that one: "`mkdir` doesn't match `libc`, takes 1 parameter there". Workaround in `std/recorded/recorded.som`: `mkdirat`, declared there. With `sys/stat.h` among the headers (`toolchain.rs`) that can go.
- [ ] **`x.exact` of a round number is in powers of ten**: `4170.0.exact` is "4.17e+03". It reads back as the same, but "4170" is as exact and what's expected.

### Packages (2026-12-28)

- [ ] **`@prelude.som`: what a package gives every file of a program that uses it, with no `use`.** Beside `@package.som`, written as `std/prelude.som` is: `pub use grid::Grid`, `pub use grid::cell`. With `package("grid", "0.1")` in a program's `@package.som`, `Grid` and `cell(…)` are then named alone in each of its files, as the standard library's prelude is.
  To decide: two packages giving the same name (an error where it's used, naming both, rather than the order they're listed in deciding); a program's own name or `use` goes before a package's, and the standard library's prelude can't be replaced; only for the packages a program names itself, not those its packages use; whether a program can leave one out, `package("grid", "0.1", prelude: false)` or so; whether a program's own `@prelude.som` is for its own files too.
  Also: `som api` counts it, as adding a name to it can clash in a program; hover and go to definition say which package a name is from; and the unused-`use` hint says `use grid::Grid` isn't needed.

### Found splitting a game into modules (2026-12-28)

- [ ] **Two types of one name in an error look the same**: "expected `&Place`, found `&Place`", where one is `world::Place` and the other a package's. It should say
  the module when the names are equal. The same `Place`, bare, was the package's as soon as the game's own moved to a module, with no word that two `use`s give one: that could be the error.
- [ ] **Nothing moves a file into a module**: each function and constant used from outside gets `module::` in front, and `mod` becomes `pkg`. Done with a script; `som check --fix`
  did the visibility well. A `som move <file> <module>` could do all of it.

### Found giving creatures a rig (2026-12-28)

- [ ] **Of two types with one name, the module that's `use`d first wins, and nothing says so.** `use one` and `use two`, each with a `pub struct Corner`:
  a bare `Corner` is `one::Corner`, and with the two lines the other way round it's `two::Corner`. So the order of the `use`s says what a type is, and
  moving a file or sorting them can change it. In `packages/creature` it showed only as "`Corner` has no field `wears`" far away. Expected an error at the bare name that
  gives both, as for a call that fits two functions; one of the file's own module should still win. Workaround: `bones::Corner`.
- [ ] **"expected `Chain`, found `Chain`"** where two modules have a `Chain`: when both print the same, the error should write them with their modules.
- [ ] **Nothing says that code after a `return` is never reached.** `return false` with its `if x > 3` on the next line is a `return false`, and the `if` begins
  another statement that takes the one after it as its body. It compiles, and the function always gives `false`. Expected a warning at what can't be
  reached, with the hint that an `if` of a `return` goes on its line. Workaround: `if x > 3 { return false }` for a condition that's too long for one line.
- [ ] **A `let` that takes a tuple apart can't say its type.** `let (mut grown, mut dabs): (List<Grown>, List<Dab>) = ([], [])` is "missing `=`" at the `:`.
  It's wanted for empty lists, whose type nothing else says. Workaround: a `let` for each.

### Found putting textures in one list and meshes in shared buffers (2026-12-28)

- [ ] **A cached build of a big program doesn't link: "duplicate symbol: som_text_…"**, one in `…-texts.c` and one in `…-base-texts.c`. `som build` of tria's
  `example/sponza`, from a new copy of the repository, every time; so it does with the som of f39e7e5b. Workaround: `--no-cache`.
- [ ] **A package's `@test`s are compiled into the programs that use it**, their shaders too: a test in `wgpu` whose shader a browser can't have broke the web build of
  every program with `wgpu` in it, though no test is run. Expected only the tests of what `som test` is given. Workaround: `@if !WEB { … }` in the test.
- [ ] **`@test` can't be in an `@if` at the top of a file**: "unknown built-in `@test`", where a `fn` can.

### Found giving the planet game more creatures (2026-12-28)

- [ ] A program that ends while pipelines are still built beside it can crash (a SIGSEGV in NVIDIA's shader compiler on its own thread, and now and then `double free or corruption`): Hiraeth does after a
  `SOM_SHOT`, with the picture saved. Expected: the end waits for those builds, or stops them, before the device goes. No workaround.
- [ ] A package that moves to a breaking version of a package it uses gets only a patch version itself: `cui` went from 0.7.0 to 0.7.1 with `wgpu` from 0.9 to 0.10. Its `wgpu` types are in its own API, so a program on
  `cui 0.7` and `wgpu 0.9` breaks. Expected: a minor version, as the types it takes are others. Workaround: ask for `"0.7.1"`.


### Found drawing a planet's shadows (2026-12-31)

- [ ] `for (layer, patch) in patches`, where `patches` is a `&List<(i32, Patch)>` and `Patch` isn't `Copy`, says "can't move ` let0.1` out of a reference" and "borrow it instead, with `& let0.1`": a name the compiler made up. Expected `patch` to be a reference, or an error that names it. Worked around with `for one in patches`, `one[0]` and `&one[1]` (tria's `ground::Drawer::cast`).
- [ ] `som format` takes the lines of a `+` chain after a comment out of it: `let a = 1.0`, `// why`, `+ 2.0` on lines of their own gives the comment and the first `+` after it the indent of the `let`, as if a new statement began there. What it's worth is right. Expected: the same indent as the rest of the chain. Workaround: put the comment over the `let`.
- [ ] **What a type's bare name is depends on what other files of the module `use`, and on their order.** `hiraeth/src/view/poses.som` takes a `seen: &Seen`, by its `use wildlife`. A new file `mist.som` beside it with `use rndr::storms` made that `storms::Seen` ("`Around` has no field `listed`"), and with `use air`, `air::Seen`; `rain.som`, with the same `use rndr::storms` but after `poses.som` in the alphabet, did not. Expected: the file's own `use`s first, and an error that it's ambiguous if two of those have it. Workaround: `wildlife::Seen`.

### Found taking pictures with hiraeth (2026-12-31)

- [ ] A program that quits while a `wgpu::KernelRecipe` is still being made in a task can abort in the graphics driver ("corrupted size vs. prev_size"): `main` is in `exit`, where `som_threads_close_jobs` waits for the task, while that's in `wgpuDeviceCreateComputePipeline`. Expected: the tasks are waited for before `exit` runs its handlers, as the driver's own may be among those that ran. Seen with NVIDIA 620.85, three times in four runs with a cold shader cache; what the program did was done by then. No workaround used.

### Found growing towns for tria's castles (2026-12-31)

- [ ] A closure taken by reference can't be called: in `fn f<F is fn(Vec2) -> bool>(open: &F)`, `open(p)` gives "`open` isn't a function, this is `&F`". Expected it to be called through the reference, so that one closure can be handed on to several functions. Worked round with a struct that has a method (`Bounds.has` in `packages/castle/town.som`).
- [ ] `if least > 999999999.0` with `least: f32` compiles without a word, though the literal rounds to 1000000000.0 as an `f32`, so it's false for `least = 1000000000.0`. A hint for a literal that an `f32` can't hold to the digits written would have found it.

### Found giving hiraeth its villages and roads (2026-12-31)

- [ ] A `Dependency::Extern` with an `include` and no `sources`, for the header of a library that another package already compiles (`meshoptimizer`, which `cluster` has), makes an empty archive: "can't read library `…/libmeshoptimizer.a`: Could not read file magic". Expected
  nothing to be linked. Workaround: compile the two files that are needed a second time.
- [ ] The importer leaves out the constants of an unnamed C `enum`: `meshopt_SimplifyPrune`, of `enum { meshopt_SimplifyLockBorder = 1 << 0, … }`, isn't in `meshoptimizer::`. Workaround: their numbers, written out.
- [ ] A C function's `const T*` that may be null comes in as `&T`, so there's no way to give it null: `vertex_lock` and `result_error` of `meshopt_simplifyWithAttributes`, whose comments say they can be. Workaround: a list of zeroes, and a variable nobody reads.
- [ ] Two private constants of one name, in two files of one module, are "defined twice", though neither is seen in the other file; and every use of the older one then says to write `castle::` before it, which is the wrong advice. Expected a private constant to be its file's own, as a
  private `fn` is said to be, or only the first error.

### Found giving arrays a `for` and an `if` (2027-01-01)

- [ ] `[if c { @for f in P { p.f } }]`: the values of an `@for` over a struct's fields in a literal's `for` or `if` aren't added to the list, and each is said to be "never used"; and an `@for` or `@if` can't be an item itself. Expected them to add their values as a `for` and an `if` do. Its copies are written out after parsing (`expand_reflected`), past where the parser adds the `push`es (`collected.rs`). Workaround: make the list with `push`.
- [ ] `if c { io::println("x")⏎ 1 } else { 2 }` in an array makes it a `List`, though it gives one value either way: the parser can't tell that the first line gives nothing. Workaround: put what's done before the array.

### Wanted (2027-01-01)

- [ ] Support `fail "negative" if m < 0`, as `return 0 if n < 3` and `continue if done` can be written: today it's "missing `;` or `}`" at the `if`. Workaround: `if m < 0 { fail "negative" }`.
