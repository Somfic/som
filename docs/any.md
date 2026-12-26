# any

*Status (2026-11-24): `any Trait` as a type, made from any value implementing the trait
where one is expected, its methods called through the functions it holds, in code compiled
and run while compiling. Tests: `tests/corpus/any_traits`.*

An `any Shape` is a value of any type implementing `Shape`: which one is known only as the
program runs. A list of them holds circles and squares; a function can give either.

```som
trait Shape {
    pub fn area(&self) -> f64
}

fn pick(round: bool) -> any Shape {
    if round {
        return Circle { r: 1.0 }
    }
    Square { side: 2.0 }
}

let mut shapes: List<any Shape> = List::empty()
shapes.push(Circle { r: 1.0 })
shapes.push(Square { side: 2.0 })
for s in &shapes {
    println("{s.area()}")
}
```

- **It owns what it holds**, on the heap: moved, not copied, and dropping it drops that.
  It's a value of its own, so it goes anywhere a type does: `List<any Shape>`, a field,
  `&any Shape`, `&mut any Shape`, `Rc<any Shape>`.
- **It's made where one is expected**: a `Circle` passed for an `any Shape`. Numbers and
  text nothing's decided the type of are their usual types: `let d: any Display = 42` holds
  an `i32`.
- **It implements its trait**: a generic function requiring `Shape` takes one, and
  `any Display` is written into text as what it holds is.
- **Which traits**: each method an `any` holds, those implementations write, has to take
  `&self` or `&mut self`, and nothing else of type `Self`, nor have type parameters of its
  own; the trait can't have associated types or build on traits with methods. Otherwise
  it's an error at the `any` (`NotAny`), naming the method. A method with a body in the
  trait is called with `Self` the `any`, through the others.

Compared with a generic function, `fn f<T is Shape>`: that's compiled for each type it's used
with, so one call takes one type; an `any` takes any, chosen as the program runs, at the cost
of a call through an address and the value on the heap.

## `any Shape` or `<T is Shape>`

One rule: **ask whether the type can differ, as the program runs, in the one place you're
writing.** A place is a parameter, a field, a list's elements, a variable or a return.

- **It can't: write `<T is Shape>`.** The caller knows the type, so it's compiled for that type,
  with no heap and no call through an address. This is every parameter by default, and every
  `List<T>` whose elements are all one type.
- **It can: write `any Shape`.** A `List<any Shape>` holding circles and squares, a field set
  by whichever one a file names, a function that returns a `Circle` on one path and a `Square`
  on another.

Two more things settle it:

- A trait that can't be an `any` (it has an associated type, a method that takes or gives
  `Self`, or a generic method) can only be a bound. `NotAny` says so.
- If it's a parameter, make it generic even if an `any` would fit: the caller can still pass
  an `any Shape` to it, since an `any Shape` is a `Shape`.

So `any` is for holding or returning a mix, and `<T is Shape>` is for everything else.

## How it's built

- **The checker**: `Ty::Any(trait, args)`; a value made one where one is expected is
  recorded (`Typed::made_any`). `crates/compiler/4-typeck/src/check/anys.rs`.
- **In MIR it's a struct** (`crates/compiler/6-lower/src/anys.rs`), as a closure is:
  `value: *`, where the value is; `type: u64`, a number for its type; `drop: fn(*)`; then a
  `fn(*, …) -> …` for each method. Each type made an `any` gets a function per method,
  calling its implementation with the `*` as its `&self`.
- **A call of a method with `Self` an `any`** is a function reading the one it holds and
  calling through it. Everything after lowering (borrow checking, running while compiling,
  C) sees an ordinary struct of pointers, but for what the borrow checker is told of what's in it.
- **It lends what the value in it refers to**, until it's dropped: `Mir::any_holds` has the types
  made each `any`, and `Body::moved_into` which `any` a value goes into, which the pointers
  don't say. So a type holding a reference, made an `any Work` anywhere in a program, makes every
  `any Work` in it count as one that may.
- **`Error` holds an `any Display`**: a `fail NotFound { .. }` arm compares the number with
  `NotFound`'s, then reads the value through the `*`.
