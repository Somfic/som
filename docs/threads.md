# Threads

*Status (2026-12-22): `par`, `Arc`, `Parallel` and how owners are counted are built; `task` is a design. They're
for a program that has to use every core and keep drawing while it does.*

## What it's for

Two things, measured against `ssa`, a game that would be ported:

- **A loop over every core, waited for**: baking a grid, a map, a noise volume. `ssa` has about 15.
- **A job worked on beside the frames, asked after each frame**: a tile of ground, a mesh, a level.
  `ssa` has about as many, some with hundreds of jobs waiting, many no longer wanted before they start.

Not for it: locks, channels, or threads a program starts and names itself. Nor waiting on many sockets
or files at once, which is what `async` and goroutines are for: these jobs compute.

## How it's written

```som
use som::par
use som::task

// Each item changed in place. Gives control back when all are done.
par::for_each(&mut heights, (i, height) => { *height = ground.sample(direction(i), 0.0).elevation })

// Made in order, whichever core made each.
let rows: List<Row> = par::map(6 * side, (row) => bake(row))

// At least 4,096 at a time, where each takes a few nanoseconds.
par::for_each(&mut heights, (_, height) => { *height *= 2.0 }, 4096)

// A job: what it works on, moved in, and the function that does it.
let job: Job<Mesh> = task::run(Tile { id, ground }, build_tile)

// Each frame: `none` until it's done, then what it made, once.
if job.poll() { … }
let mesh = job.wait()      // or wait for it
drop(job)                  // or don't: never started if it hadn't, else it finishes and what it makes is dropped
```

## What keeps it safe

**A closure can't write what it captures.** That is so of every closure today, so two cores in one
`par` loop can only race through a type that changes behind a `&`. Those are the ones to refuse:

- **`Parallel`, a trait the compiler gives**: numbers, and structs, enums, arrays, tuples and references of
  what is `Parallel`, and a closure if all it captures is. Not a `*T`, nor what holds one, unless it says
  so itself: in `std`, `Alloc<T>` where `T` is (so `List`, `Map`, `Set` and `Queue` are), `string` and
  `Error`. Not `Rc`, and not `any Shape`, which may hold anything. A type parameter has to say it. The
  error names the field that's the cause: `ground.kids` holds `Rc<i32>`. It's `4-typeck/src/parallel.rs`,
  asked last, of types nothing can decide any further.
- **`par`** asks it of what the closure captures and of the items. The loop ends before the call does,
  so lending needs no new rule.
- **`task::run`** asks it of what's given and what's made, and that neither holds a reference: the
  function that started the job may have returned. The work is a plain function, `fn(I) -> T`, not a
  closure, because a closure *lends* what it captures and nothing in som moves a value into one.

**Text is shared by counting, and the count has to be right on every core.** A
program that doesn't use `par` (`Mir::threaded`) counts as plainly as with no threads in the language. One
that does counts atomically only while a loop is running, and looks at each count whether one is
(`som_threads_busy`): the thread that starts a loop says so before any other is on it, and takes it back
once all are done. Every thread goes by that, the one that started it too, as a plain count on one thread
loses an atomic one on another. A `*usize`'s `retain`, `release` and `owners` are how `string` and `Arc`
count, and codegen picks which. `example/cc`, which makes 800,000 lines of text of short pieces, on an M1:

| | |
|---|---|
| no `par` in the program | 248 ms |
| atomic while a loop is running | 289 ms |
| always atomic | 468 ms |

`example/lisp` and reading and writing JSON take the same with any. Literals aren't counted.

`task` has to keep to this: the thread that starts a job says so, and takes it back itself, once it
has seen the job is done. While jobs run all the time, text costs what it does when always atomic.

Marking only what crosses to another thread, as Lean does, would have `par` walk all it lends first.

**A failure can cross.** A `T!` holds an `any Display`, so `fail` asks that its value is `Parallel`,
and a `T!` is where `T` is: a job can give a `Mesh!`.

**`Arc<T>` beside `Rc<T>`**: its count is atomic, and it's `Parallel` where `T` is. `ground` above is
one: hundreds of jobs read the same planet. `Rc` stays as it is, plain and refused.

**`@fail` on a worker stops the program**, as it does anywhere. Nothing is carried back to the caller.

## How it runs

- **Workers are started once and sleep between loops.** Starting and joining a thread takes 17 µs here.
- **`par`**: the caller works too, and the cores take pieces from one atomic counter, four for each
  core, so a slow core doesn't hold up the rest. A last parameter says the fewest items worth a piece,
  for cheap ones. On an M1, 64 items are quicker on every core from about 30 µs in all, and 5.5 times as
  quick at 8 ms. `SOM_THREADS=1` in the environment runs every loop on one thread, `=4` on four.
- **A thread waiting for its loop works only on that loop**, never on another that's waiting: picking up
  something unrelated is how a lock held around a loop deadlocks. It can finish its loop alone, so loops
  in loops always end.
- **`task`**: workers of their own, at a lower priority, so jobs don't take the frame's time. Which
  priority is measured: how far `QOS_CLASS_UTILITY` keeps to the slow cores isn't clear. A `par` loop
  inside a job is shared among the jobs' workers, not the frame's.
- **Leaving the program** waits for the jobs running and forgets the rest.
- **The same result on any number of cores**: `map` keeps the order, and there's no parallel `sum`. Add
  up what `map` gives.
- **A small C runtime** (`10-codegen/src/threads.c`), put in only where used, as `--profile`'s is:
  pthreads, Windows' own, and on the web everything on the one thread, a job at its first `poll`.
- **`--profile`** times each thread's calls apart, adds them up in the report, and gives each a track in
  the trace. A piece of a loop another core ran is at the root of the call tree, not below the loop.

## In what order

1. Counting owners atomically, in a program with threads: built.
2. `Parallel`, and `fail` asking it of its value: built, its cases in `tests/corpus/parallel`.
3. The runtime, `par::for_each`, `par::map` and `Arc`: built, its cases in `tests/corpus/threads`.
4. `task`, with a corpus case for a reference in a job.

It's done when:

- baking `relief`'s cube grid gives the same bits as on one core, and at least 3 times as fast on an M1
  (one core takes 1.85 ms and every one 0.5; `ssa`'s Rust goes from 1.84 to 0.53 ms);
- a loop at 60 frames a second, with 500 tiles waiting, never waits for a job;
- a program that uses neither is as fast as before;
- the corpus's threaded cases pass under clang's thread sanitizer.
