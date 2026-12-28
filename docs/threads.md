# Threads

*Status (2026-12-22): built. It's for a program that has to use every core and keep drawing while it does.*

## What it's for

Two things, measured against `ssa`, a game that would be ported:

- **A loop over every core, waited for**: baking a grid, a map, a noise volume. `ssa` has about 15.
- **A task worked on beside the frames, asked after each frame**: a tile of ground, a mesh, a level.
  `ssa` has about as many, some with hundreds of tasks waiting, many no longer wanted before they start.

Not for it: locks, channels, or threads a program starts and names itself. Nor waiting on many sockets
or files at once, which is what `async` and goroutines are for: these tasks compute.

## How it's written

```som
use som::parallel
use som::task

// Each item changed in place. Gives control back when all are done.
@parallel for height, i in &mut heights { *height = ground.sample(direction(i), 0.0).elevation }

// Made in order, whichever core made each.
let rows: List<Row> = parallel::map(6 * side, (row) => bake(row))

// A task: a call, done beside the program. What it's given is moved in.
let mut task: Task<Mesh> = @task build_tile(id, ground)

// Each frame: `none` until it's done, then what it made, once.
let mesh = task.poll()
if mesh { … }
let mesh = task.finish()    // or wait for it
drop(task)                   // or don't: never started if it hadn't, else it finishes and what it makes is dropped
```

`@parallel for` is read by the parser as `parallel::for_each(&mut heights, (i, height) => { … })`
(`2-parser/src/parallel.rs`), so what's asked of one is asked of the other. A `continue` in it returns
from the closure; `break`, `return`, `fail` and `?` are errors, as other cores may be past that value. It
goes over what it changes, not over a range: writing `heights[i]` would need a proof that no two
values write to one place. Making a list stays `parallel::map`, as a `for` gives no value.

`@task build_tile(id, ground)` is read as `task::run((id, ground), given => build_tile(given[0],
given[1]))` (`2-parser/src/task.rs`), a method with what it's called on given too. On the call it's seen where it happens, and any function can be called both ways.

`@task fn load(level: string) -> Level { … }` is for a function that always is one: it gives a
`Task<Level>`, and its body is what the task does. It can't have a `@require`, `@contract`, `@effect` or
`@test` beside it: what they say is about the body, which runs elsewhere and later.

A task dropped where it's asked for is an error, as it may never be started.

## What keeps it safe

**A closure can't write what it captures.** That is so of every closure today, so two cores in one
`parallel` loop can only race through a type that changes behind a `&`. Those are the ones to refuse:

- **`Parallel`, a trait the compiler gives**: numbers, and structs, enums, arrays, tuples and references of
  what is `Parallel`, and a closure if all it captures is. Not a `*T`, nor what holds one, unless it says
  so itself, with `@Parallel` above it. That vouches for its own raw pointers and C handles, and nothing
  else: another field that isn't is an error, and so is a `*T` to what isn't.
  `impl Parallel for Pool {}` vouches for all that's in it. In `std` it's said of `Alloc<T>` where `T` is (so `List`, `Map`, `Set` and `Queue` are), `string`,
  `Arc`, `Task` and `Error`. Not `Rc`, and not `any Shape`, which may hold anything. A type parameter has to say it. The
  error names the field that's the cause: `ground.kids` holds `Rc<i32>`. It's `4-typeck/src/contents.rs`,
  asked last, of types nothing can decide any further.
- **`parallel`** asks it of what the closure captures and of the items. The loop ends before the call does,
  so lending needs no new rule.
- **`task::run`** asks it of what's given and what's made, and that what's given is `Owned`, which the
  compiler says of what holds no reference: the function that started the task may have returned. What's
  made then can't hold one either, but to a constant. The work is a plain function, `fn(I) -> T`, not a
  closure, because a closure *lends* what it captures and nothing in som moves a value into one.

**Text is shared by counting, and the count has to be right on every core.** A
program that doesn't use `parallel` (`Mir::threaded`) counts as plainly as with no threads in the language. One
that does counts atomically only while a loop or a task is running, and looks at each count whether one is
(`som_threads_busy`): the thread that starts a loop says so before any other is on it, and takes it back
once all are done. Every thread goes by that, the one that started it too, as a plain count on one thread
loses an atomic one on another. A `*usize`'s `retain`, `release` and `owners` are how `string` and `Arc`
count, and codegen picks which. `example/cc`, which makes 800,000 lines of text of short pieces, on an M1:

| | |
|---|---|
| no `parallel` in the program | 248 ms |
| atomic while a loop or a task is running | 295 ms |
| always atomic | 468 ms |

`example/lisp` and reading and writing JSON take the same with any. Literals aren't counted.

The thread that starts a task says so too, and the worker takes it back when it won't count again: with
release and acquire, so whoever sees no one is at it sees the counts they left. While tasks run all the
time, text costs what it does when always atomic.

Marking only what crosses to another thread, as Lean does, would have `parallel` walk all it lends first.

**A failure can cross.** A `T!` holds an `any Display`, so `fail` asks that its value is `Parallel`,
and a `T!` is where `T` is: a task can give a `Mesh!`.

**`Arc<T>` beside `Rc<T>`**: its count is atomic, and it's `Parallel` where `T` is. `ground` above is
one: hundreds of tasks read the same planet. `Rc` stays as it is, plain and refused.

**`panic` on a worker stops the program**, as it does anywhere. Nothing is carried back to the caller.

## How it runs

- **Workers are started once and sleep between loops.** Starting and joining a thread takes 17 µs here.
- **`parallel`**: a loop starts on the caller alone, looking at the clock now and then, and wakes other
  cores once what's left looks like 30 µs of work or more. What an item took is remembered by loop, so
  the next time it's known from the start; it's only a guess, as items can differ. A new loop of 32
  items or fewer is taken to be of large ones and shared out at once. The caller works too, and the
  cores take pieces from one atomic counter, four for each core, so a slow core doesn't hold up the
  rest. On an M1, 8 items of nothing take 0.06 µs, 64 of 1.2 µs take 1.6 times less than on one core,
  and 64 of 125 µs 5.6 times less. `SOM_THREADS=1` in the environment runs every loop on
  one thread, `=4` on four.
- **A thread waiting for its loop works only on that loop**, never on another that's waiting: picking up
  something unrelated is how a lock held around a loop deadlocks. It can finish its loop alone, so loops
  in loops always end.
- **`task`**: workers of their own, as many as `parallel`'s, which make way for the frame: macOS' "utility"
  class, a higher `nice` on Linux, below normal on Windows. Tasks start in the order they were asked
  for. A `parallel` loop inside a task is shared among the tasks' workers, not the frame's.
- **Waiting for a task that hasn't started does it there**, so tasks that wait for tasks get there with any
  number of workers.
- **Beside 500 tiles** of some 36 ms each, a frame of `parallel` and plain work on an M1 (the middle of
  three runs; the worst of 477 frames beside "utility" tasks took 18.2 ms, the next worst run's 6.3):

  | | median | 99 of 100 | all 500 done in |
  |---|---|---|---|
  | no tasks | 2.1 ms | 3.1 ms | |
  | "utility", as it is | 1.7 ms | 4.4 ms | 2.6 s |
  | the default class | 4.5 ms | 10.6 ms | 2.5 s |

  "Background", the lowest, takes 3 times as long over the tiles.
- **Leaving the program** waits for the tasks running and forgets the rest.
- **The same result on any number of cores**: `map` keeps the order, and there's no parallel `sum`. Add
  up what `map` gives.
- **A small C runtime** (`10-codegen/src/threads.c`), put in only where used, as `--profile`'s is:
  pthreads, Windows' own, and on the web everything on the one thread, a task at its first `poll`.
- **`--profile`** times each thread's calls apart, adds them up in the report, and gives each a track in
  the trace. A piece of a loop another core ran is at the root of the call tree, not below the loop.

## In what order

1. Counting owners atomically, in a program with threads: built.
2. `Parallel`, and `fail` asking it of its value: built, its cases in `tests/corpus/parallel`.
3. The runtime, `parallel::for_each`, `parallel::map` and `Arc`: built, its cases in `tests/corpus/threads`.
4. `task` and `Owned`: built, its cases in `tests/corpus/tasks`.
5. `@parallel for`: built, its cases in `tests/corpus/parallel_for`; `@task`: built, with the tasks'.

It's done when:

- baking `relief`'s cube grid gives the same bits as on one core, and at least 3 times as fast on an M1
  (one core takes 1.85 ms and every one 0.5; `ssa`'s Rust goes from 1.84 to 0.53 ms);
- a loop at 60 frames a second, with 500 tiles waiting, never waits for a task;
- a program that uses neither is as fast as before;
- the corpus's threaded cases pass under clang's thread sanitizer.
