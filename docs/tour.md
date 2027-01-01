# A tour of som

Som from the start, one feature at a time. Each section is a whole program, and each one compiles and runs: put it in a folder as `main.som` and run `som run folder`.

## Contents

- [A tour of som](#a-tour-of-som)
  - [Contents](#contents)
  - [1. Hello](#1-hello)
  - [2. Values and numbers](#2-values-and-numbers)
  - [3. Text](#3-text)
  - [4. Functions](#4-functions)
  - [5. Control flow](#5-control-flow)
  - [6. Arrays, slices, lists and maps](#6-arrays-slices-lists-and-maps)
  - [7. Structs and methods](#7-structs-and-methods)
  - [8. Enums and match](#8-enums-and-match)
  - [9. Optionals](#9-optionals)
  - [10. Errors](#10-errors)
  - [11. Ownership and references](#11-ownership-and-references)
  - [12. Shared values](#12-shared-values)
  - [13. Generics](#13-generics)
  - [14. Traits](#14-traits)
  - [15. Closures and function values](#15-closures-and-function-values)
  - [16. any](#16-any)
  - [17. Aliases and distinct types](#17-aliases-and-distinct-types)
  - [18. Modules](#18-modules)
  - [19. Contracts](#19-contracts)
  - [20. Typestate](#20-typestate)
  - [21. Compile-time code](#21-compile-time-code)
  - [22. Tests](#22-tests)
  - [23. C libraries](#23-c-libraries)
  - [24. Shaders](#24-shaders)
  - [25. All together: guess a number](#25-all-together-guess-a-number)

## 1. Hello

A program is a folder with a `main.som`. `som run hello` compiles it and runs it. `println` comes from `som::io`.

```som
use som::io

io::println("Hello, world!")
```

## 2. Values and numbers

Variables are immutable unless they're declared with `mut`. A number written out takes whatever type it's used as, and is an `i32` (or an `f32`) where nothing else says. Number types never convert by themselves: `as` does it.

```som
use som::io

let answer = 42            // an `i32`: a whole number, where nothing says otherwise
let mut count = 0          // `mut` to change it later
count += 1
count = count * 10

let small: u8 = 200        // the type written out
let ratio = 0.5            // an `f32`
let precise: f32 = 640     // a whole number can be a float, where it's exact
let yes = true

// `as` converts between number types.
let total = small as i32 + answer
let half = answer as f32 * ratio

io::println("{count} {total} {half} {precise} {yes}")   // 10 242 21 640 true
```

A whole number that `+`, `-` or `*` takes past what its type holds stops the program, saying where: `200 + 100` isn't a `u8`. Where going round or stopping at the end is what's meant, the operator says so: `+%`, `-%` and `*%` wrap round, as a hash wants, and `+|`, `-|` and `*|` stay at the end. Each has its `+%=` too. While compiling, a constant that goes past is an error.

```som
let level: u8 = 250
let wrapped = level +% 10      // 4
let kept = level +| 10         // 255
let crashes = level + 10       // fails here: `+` went past what a `u8` holds
```

## 3. Text

`string` is text. Writing `{…}` inside text puts a value there; that works for anything that implements `Display`.

```som
use som::io

let name = "som"
let version = 1

// `{…}` in text puts a value there: anything `Display`.
let greeting = "Hello from {name} {version}, {name.len} letters long"
io::println(greeting)

// A number that's to be read again: as many digits as it takes. In text it has six at most.
io::println("{(2.0 / 3.0).exact} {2.0 / 3.0}")   // 0.6666667 0.666667

// Text joins with `+`, and compares with `==`.
let shout = name + "!"
if shout == "som!" { io::println(shout) }

// Pieces of it, and its bytes.
let world = "hello, world".slice(7, 12) else ""
let mut ls = 0
for b in "hello".bytes if b == 'l' as u8 { ls += 1 }
let trimmed = "  padded  ".trim()
io::println("{world} {ls} {trimmed}")   // world 2 padded

// Text in quotes is lent on its own where a `&string` is asked for; a variable is lent with `&`.
let sep = "/"
let parts = "usr/bin".split("/")
io::println("{parts.len == "usr/bin".split(&sep).len}")
```

## 4. Functions

A function's `->` says what it gives, and its block gives back its last expression, so short functions need no `return`. Without a `->`, a block gives nothing, whatever its last line is. A function whose body is one expression writes it after `=`, and there the `->` can be left out: what it gives is the expression's type.

A parameter can have a default, `= value` after its type, and a call can leave it out. Only the last parameters can, as arguments go by their order. The value is worked out again for each call that leaves it out, and can't name the other parameters. A trait's method has its defaults in the trait, not in an `impl`. Of functions sharing a name, one that takes just the arguments given goes before one with defaults for the rest, and two a call couldn't tell apart are an error where they're written.

```som
use som::io

/// The last expression of a block is what it gives.
fn add(a: i32, b: i32) -> i32 {
    a + b
}

/// One expression: written after `=`.
fn square(x: i32) -> i32 = x * x

/// After `=`, the `->` can be left out: this gives an `i32`.
fn double(x: i32) = x * 2

/// Nothing to give: no `->`. A block without one gives nothing, whatever its last line is.
fn greet(name: string) {
    io::println("Hi, {name}")
}

/// Functions can share a name, told apart by what they take.
fn describe(x: i32) -> string = "a number"
fn describe(x: bool) -> string = "a yes or no"

/// `greeting` can be left out.
fn welcome(name: string, greeting: string = "Welcome") -> string = "{greeting}, {name}"

/// A `mut` parameter is a copy to change.
fn countdown(mut n: i32) -> i32 {
    while n > 0 { n -= 1 }
    n
}

greet("som")
io::println("{add(2, 3)} {square(4)} {double(4)} {countdown(5)}")   // 5 16 8 0
io::println(describe(1))
io::println(describe(true))
io::println(welcome("som"))              // Welcome, som
io::println(welcome("som", "Hi again"))  // Hi again, som
```

## 5. Control flow

`if` is an expression. `for` goes over ranges and anything iterable, and can take a condition after what it goes over. `return`, `break` and `continue` can take one too: `return 0 if numbers.len < 3`.

```som
use som::io

let n = 7

// `if` gives a value, with or without braces. A branch starting with `-`, `(` or `[` is set
// apart from the condition by a space: `if n < 0 -1 else 1`, `if n < 10 (n * 2) else 0`.
let size = if n > 5 { "big" } else { "small" }
let parity = if n % 2 == 0 "even" else "odd"
io::println("{size} and {parity}")

// `for` over a range: 0, 1, 2, 3, 4.
let mut sum = 0
for i in 0..5 { sum += i }

// A condition after the range only runs the body when it holds.
for i in 0..10 if i % 3 == 0 { io::println("{i} divides by 3") }

// `while`, and `loop` until a `break`.
let mut x = 1
while x < 100 { x = x * 2 }
let mut tries = 0
loop {
    tries += 1
    break if tries == 3
}
io::println("{sum} {x} {tries}")   // 10 128 3
```

## 6. Arrays, slices, lists and maps

Indexing with `[i]` compiles only where the index is proven to be in range. Otherwise, use `get`, which gives an optional ([chapter 9](#9-optionals)).

```som
use som::io

/// A slice, `&[i32]`, is a view of any number of them: an array's, a list's, or part of one.
fn sum(numbers: &[i32]) -> i32 {
    let mut total = 0
    for n in numbers { total += n }
    total
}

// An array: a fixed number of values, `[i32; 5]`.
let mut numbers = [1, 2, 3, 4, 5]
numbers[0] = 10                         // the index is known to be in range
let zeros = [0; 3]                      // three zeros
let [first, _, third] = [7, 8, 9]       // a variable for each of its values; `_` skips one

// Each with its place, which is always in range. Numbers are copied out as their turn comes,
// so the loop may change the array it goes through.
for n, i in numbers { numbers[i] = n + 1 }

// Tuples, taken apart as their turn comes; with `, i` after the names, their place too.
for (name, count), i in [("ants", 3), ("bees", 5)] { io::println("{i}: {count} {name}") }

// An index that might not be in range is asked for: `get` gives `none` past the end.
let past = numbers.get(9) else -1

// Part of it: `slice` gives `none` if the range doesn't fit.
let middle = numbers.slice(1..4) else []

// A list grows: `List<T>`.
let mut list: List<i32> = List::empty()
for i in 0..5 { list.push(i * i) }
let last = list.pop() else 0

// Lists of lists can be written out, however long each is; `join` makes one text of what a list holds.
let faces: List<List<i32>> = [[0, 1, 2, 3], [1, 4, 2]]
let first_face = faces.get(0) else panic("there are two")
io::println("{first_face.join(", ")}")

// With a `for` or an `if` among its items, `[…]` makes a `List`: a body adds each value it gives.
let squares = [-1, for i in 0..4 if i != 2 { i * i }, if list.is_empty { 100 }]
io::println("{squares.join(", ")}")     // -1, 0, 1, 9

// A map finds a value by its key.
let mut ages: Map<string, i32> = Map::empty()
ages.insert("Ada", 36)
ages.insert("Alan", 41)
let name = "Ada"
let age = ages.get(&name)               // `none` if the key isn't there
if age { io::println("{name} is {*age}") }
let alan = ages.remove("Alan") else 0   // taken out, with its value; `swap_remove` is faster, and reorders

// Each with its position.
for x in list.with_index() { io::println("{x.index}: {x.value}") }

io::println("{alan} {first} {third} {sum(&numbers)} {sum(middle)} {past} {last} {list.len} {zeros.len}")
```

An array with a `for` or an `if` among its items is how a tree of things is written out, each on a line of its own:

```som
struct Text { value: string }

struct Column {
    gap: i32
    children: List<Text>
}

fn show(todos: &[string]) -> Column = Column {
    gap: 8
    children: [
        Text { value: "Todos" }
        for t in todos { Text { value: *t } }
        if todos.len == 0 { Text { value: "All done!" } }
    ]
}

let shown = show(&["Water the plants", "Sleep"])
assert(shown.children.len == 3)
```

In such a body each line that gives a value adds it, a call that gives nothing is only done, and `let`, `continue` and `?` are as anywhere. An `if … else …` that gives one value either way is one item, so an array of only those keeps its fixed length, `[i32; 2]`. With any other `for` or `if` it's a `List`: pass its `.slice` where a slice is wanted.

## 7. Structs and methods

Methods go in `impl` blocks. Inside a method, `.w` means `self.w`. A line starting with `.name` goes on the line above it, a chain of calls, if it is indented further than that line (as far as the one above, if that starts with a `.name` too); at the line's own indent it is `self.name`. A `prop` reads like a field but is worked out each time it's read. A `prop mut` names a place inside the value instead, fields and written-out indexes, so it can be assigned to as a field is: a vector's `prop mut x = .components[0]` is why `v.x = 1.0` works.

```som
use som::io

struct Rect {
    w: f64,
    h: f64,
}

impl Rect {
    /// No `self`: called as `Rect::square(2.0)`.
    fn square(side: f64) -> Rect = Rect { w: side, h: side }

    /// `&self` reads it, and `.w` is `self.w`.
    fn area(&self) -> f64 = .w * .h

    /// `&mut self` changes it.
    fn grow(&mut self, by: f64) {
        .w += by
        .h += by
    }

    /// A property: read like a field, worked out each time.
    prop is_square: bool = .w == .h
}

let mut r = Rect { w: 3.0, h: 4.0 }
r.grow(1.0)
let s = Rect::square(2.0)
io::println("{r.area()} {r.is_square} {s.is_square}")   // 20 false true

// Fields given by a variable of the same name.
let w = 1.0
let h = 2.0
let thin = Rect { w, h }
io::println("{thin.area()}")
```

A field can have a default, `= value` after its type. A literal that leaves the field out gets that value, worked out again each time one is made, so two values never share one list. A field that's left out and has no default is an error, as before. A private field with a default doesn't stop other modules making the struct: they leave it out, and it's its default. `..base` gives every field left out, defaults or not. `default()` is what any type with a `Default` starts as (`0`, `false`, `""`, an empty list), the type expected there deciding which: `tabs: List<string> = default()`, or `let s: string = default()`.

```som
struct Window {
    title: string,
    width: i32 = 800,
    height: i32 = 600,
    tabs: List<string> = List::empty(),
}

let w = Window { title: "som" }
println("{w.width}x{w.height}")   // 800x600
```

A struct moves and doesn't compare until it says so: an attribute above it, `@Eq`, gives it the impls written for every type marked with that attribute, here `Eq` from its fields, if each of them has it. Anyone can make one: `@attribute(Struct | Enum)` above a trait lets `@Count` be written above structs and enums, and `@for T in @Count { impl Count for T where T is @fields Count { … } }` gives each of those the impls inside, which go through the fields.

An attribute can be a struct too, and its fields are then what it takes, in their order:

```som
@attribute(Field)
struct Range { low: i32, high: i32, step: i32 = 1 }

struct Player {
    @Range(0, 120)
    age: i32
}
```

What's in parentheses in `@attribute(…)` is what it can be above: `Struct`, `Enum`, `Field`, or several with `|`. What it's given is checked where it's written, a field with a default can be left out, and one that isn't `pub` can be given. By itself it changes nothing: a `@for` that goes through the fields reads it, `let r: Range? = @attribute(f, Range)`, which is `none` where the field has none, so a derive can show a number as a slider by its range. For the type's own, `@for t in @itself(T) { … @attribute(t, Label) … }` is one copy of its body for `T`, and works for a type with no fields.

A `@for (k, v) in T` among a `match`'s arms goes through an enum's variants, `k` the variant's place and `v` the variant, and it can *make* one as well as match one: `match i { @for (k, v) in T { k => v, } _ => none }` is the `i`th variant of any enum `T` it's written for, in whichever module the enum is in. After the `=>` the `v` is the variant itself, by what it is and not by what it's called where it's written (which, in another module than the enum's, is nothing); before it, it's the pattern as always. A variant that holds values is the function that makes it.

A number is the variant at that place of an enum whose variants hold nothing and have no numbers of their own: `2 as Mode` is the third, and `as` back gives its place. A number that is no place, past the last, stops the program and says so. An enum with numbers written for it (`Low = 3`, in an `enum Grade: i32`) is what those say, so a number isn't made into one by `as`; ask with a `match`.

```som
@Copy @Eq @Hash
struct Point { x: i32, y: i32 }

let a = Point { x: 1, y: 2 }
let b = a                 // a copy: `a` is still usable
println("{a == b}")       // true
```

## 8. Enums and match

An enum is one of its variants, and each variant can hold its own values. A `match` must handle every variant, and gives a value. An arm can have several patterns with `|` between them, `North | South => …`, taken if any of them matches; none of those can name what it matches. A variant can be named without its enum, `Empty` for `Shape::Empty`. Where several enums in scope have one of that name, it's that of the enum expected there: of a `let` or parameter with a type, a field, a returned value, or the other side of a `==`. Where nothing says which, it's an error.

```som
use som::io

/// Each variant can hold values of its own.
enum Shape {
    Circle(f64),
    Rect { w: f64, h: f64 },
    Empty,
}

/// `match` has to cover every variant, and gives a value.
fn area(shape: &Shape) -> f64 = match shape {
    Circle(r) => 3.14 * r * r,
    Rect { w, h } => w * h,
    Empty => 0.0,
}

enum Direction { North, East, South, West }

impl Direction {
    fn turned_right(self) -> Direction = match self {
        North => Direction::East,
        East => Direction::South,
        South => Direction::West,
        West => Direction::North,
    }
}

/// One arm for several.
fn is_upright(d: &Direction) -> bool = match d {
    North | South => true,
    East | West => false,
}

/// A field every variant has is read without a `match`.
enum Animal {
    Dog { name: string, good: bool },
    Cat { name: string, lives: i32 },
}

let shapes = [Shape::Circle(1.0), Shape::Rect { w: 2.0, h: 3.0 }, Shape::Empty]
for s in &shapes { io::println("{area(s)}") }

// `_` stands for the rest.
let facing = Direction::West.turned_right()
let up = match facing {
    North => true,
    _ => false,
}

let pet = Animal::Cat { name: "Tom", lives: 9 }
io::println("{up} {is_upright(&Direction::South)} {pet.name}")
```

A variant can have a value, of the type after the enum's name, which can be any type. `as` gives it, and nothing else does: `"{header}"` is still the variant's name, and a `Header` where a `string` is expected is an error. Integers can be left out, and count on from the one before, the first being 0; with any other type each variant has one. The enum has a `Cast` to that type, so it goes where a `T is Cast<string>` is asked for.

```som
use som::io

enum Header: string {
    Authorization = "x-authorization"
    ContentType = "content-type"
}

enum Key: i32 { W = 87, S = 83, Up = 265, Down }

fn main() {
    let header = Header::ContentType
    io::println("{header}: {header as string}")   // ContentType: content-type
    io::println("{Key::Down as i32}")             // 266
}
```

An enum that only one field of a struct has can be written as that field's type. It's named after the struct and the field, `Url::Scheme` for `scheme` and `Style::BlendMode` for `blend_mode`, is as visible as the field, and has the struct's `@Copy`, `@Eq` and `@Hash`. Another attribute for an enum goes above the field: `@Eq` there gives the enum `==` where the struct can't have it. It's an enum as any other, with values, numbers and an `impl` of its own if it needs them, and has the struct's type parameters it names: `state: enum { Holds(T), Empty }` in `Slot<T>` is `Slot::State<T>`. A field can have only one.

```som
use som::io

@Eq
struct Url {
    scheme: enum { Http, Https } = Https
    port: u16
}

impl Url::Scheme {
    fn port(self) -> u16 = match self {
        Http => 80
        Https => 443
    }
}

fn main() {
    let url = Url { scheme: Http, port: 8080 }
    io::println("{url.scheme} {url.scheme.port()} {url.scheme == Url::Scheme::Https}")   // Http 80 false
}
```

## 9. Optionals

There's no null. `T?` is a `T` or `none`, and has to be checked before use: after an `if` checks it, it's the value itself, and `else` gives a fallback.

```som
use som::io

/// `T?` is a `T`, or `none`.
fn find(numbers: &[i32], want: i32) -> usize? {
    for x in numbers.with_index() {
        if x.value == want { return x.index }
    }
    none
}

struct User { name: string, nickname: string? }

let numbers = [4, 8, 15, 16]

// `else` gives a fallback in its place.
let at = find(&numbers, 15) else 99

// Inside an `if` that checks it, it's the value itself.
let maybe = find(&numbers, 23)
if maybe {
    io::println("found at {maybe}")
} else {
    io::println("not there")
}

// `else` can also leave.
let user = User { name: "Ada", nickname: none }
let called = user.nickname else user.name
io::println("{at} {called}")

/// In a function that gives an optional, `?` passes `none` on: `x?` is `x else return none`.
fn sum_of_first_two(numbers: &List<i32>) -> i32? = *numbers.get(0)? + *numbers.get(1)?
```

## 10. Errors

`T!` is a `T` or a failure, and any `Display` value can be a failure, unless there's an `Rc`, an `any` or a raw pointer in it. What each function can fail with is worked out from its body, so nothing has to be converted between libraries. A `T!` can't be ignored: dropping one is a compile error.

```som
use som::io

/// `T!` is a `T`, or why there isn't one. Anything `Display` is a why.
fn parse_age(text: string) -> u32! {
    let age = u32::parse(text) else fail "`{text}` is no number"
    if age > 150 { fail "{age} is too old" }
    age
}

/// `else fail "…"` passes a failure on, saying what was being done.
fn ages(texts: &[string]) -> u32! {
    let mut total = 0
    for t in texts {
        total += parse_age(*t) else fail "reading the ages"
    }
    total
}

/// A failure of a type of its own, to tell apart in a `match`.
struct TooYoung { age: u32 }

impl Display for TooYoung {
    prop display_len: usize = "too young".len
    fn display(&self, to: *u8) { "too young".display(to) }
}

fn check(age: u32) -> u32! {
    if age < 18 { fail TooYoung { age } }
    age
}

// The program can fail too: `?` here prints why, and exits with 1.
let age = parse_age("42")?
io::println("{age}")

// `else` gives a fallback, `else e =>` names the failure.
let bad = parse_age("old") else e => {
    io::println("error: {e}")
    0
}

match check(12) {
    age => io::println("ok, {age}"),
    fail TooYoung { age } => io::println("{age} is too young"),
    fail e => io::println("{e}"),
}

let total = ages(&["30", "x"]) else e => { io::println("{e}"); 0 }
```

What can't go on stops the program instead: `panic("why")` says why and where, and `@panic("why")` stops compiling. A function that never returns says so, `-> @impossible`, and a call of it, as of `panic`, stands for a value of whatever type is expected.

```som
use som::io

fn give_up(what: string) -> @impossible {
    io::println("giving up")
    panic("no {what}")
}

let numbers: List<i32> = [4, 5]
let first = *(numbers.get(0) else give_up("numbers"))
io::println("{first}")
```

How the program got there, it says when built with `--stack`, `som run --stack` or `som test --stack`: the calls that led to it, each with its line.

```
failed at main.som:10:5 in check: too much
  from main.som:16:24 in a closure in main
  from main.som:13:20 in each
  from main.som:16:5 in main
```

`meta::stack()`, of `som::meta`, gives the same calls as a `List<Location>`, to log them, say. Keeping track of them makes code that's mostly calls up to about twice as slow, so without `--stack` nothing does, and the list is empty.

## 11. Ownership and references

Each value has one owner. Passing it by value moves it; `&` and `&mut` lend it. The compiler checks that nothing is used after it's moved and that nothing borrowed outlives what it borrows. Cleanup goes in `Drop`, so there's no `defer` to forget.

```som
use som::io

struct Point { x: i32, y: i32 }

/// `&` lends it to read, `&mut` lends it to change. Nothing is copied.
fn length(numbers: &List<i32>) -> usize = numbers.len
fn add_one(numbers: &mut List<i32>) { numbers.push(1) }

/// Taking it as it is takes it over: the caller can't use it after.
fn consume(numbers: List<i32>) -> usize = numbers.len

/// Filled in by the function: `out p` makes the variable.
fn origin(p: &mut Point) { *p = Point { x: 0, y: 0 } }

/// Cleanup belongs to the type: `drop` runs when a value goes away, last made first.
struct Say { text: string }

impl Drop for Say {
    fn drop(&mut self) { io::println("bye {.text}") }
}

let mut numbers: List<i32> = List::empty()
add_one(&mut numbers)
add_one(&mut numbers)
io::println("{length(&numbers)}")      // 2
let n = consume(numbers)           // `numbers` is moved: using it now is an error

origin(out p)
io::println("{n} {p.x}")

let a = Say { text: "a" }
let b = Say { text: "b" }
// prints `bye b`, then `bye a`
```

## 12. Shared values

When a value really needs several owners, `Rc<T>` counts its copies and drops the value with the last one.

```som
use som::io
use som::mem

/// `Rc<T>` is a value shared by its copies, and dropped with the last one.
struct Node { value: i32, next: Rc<Node>? }

fn total(node: Rc<Node>) -> i32 {
    let rest = node.get().next
    node.get().value + (if rest total(rest) else 0)
}

let last: Rc<Node> = Rc::new(Node { value: 4, next: none })
let first = Rc::new(Node { value: 3, next: last })
let also = Rc::new(Node { value: 1, next: last })   // `last` is shared, not moved
io::println("{total(first)} {total(also)}")            // 7 5
```

An `Arc<T>` is an `Rc<T>` that more than one thread may use.

### Every core

`@parallel` before a `for` runs it on every core, and it's done when the loop ends:

```som
let mut heights: List<f32> = [1.0, 2.0, 3.0]
@parallel for height in &mut heights { *height *= 2.0 }      // each changed in its place
@parallel for height, i in &mut heights { *height += i as f32 }
```

`parallel::map` makes a list, in order, whichever core made each:

```som
use som::parallel

let doubled = parallel::map(heights.len, i => heights[i] * 2.0)
```

Two cores can't get in each other's way. The loop only changes the value it's at, and all it reads from around it has to be `Parallel`, which the compiler works out from what's in a type. An `Rc` isn't, as it counts its copies for one thread, nor is an `any` or a raw pointer, and a type parameter says it is: `T is Parallel`. `continue` goes on to the next value, but there's no `break`, `return` or `fail` out of the loop, as other cores may be past that value already. A loop finds out as it runs whether it's worth waking the other cores for, from about 30 microseconds of work; until then it runs on the one it started on. [threads.md](threads.md) has the rest.

A type that holds a raw pointer, of a C library say, can say itself that other threads may use what it points to, with `@Parallel` above it:

```som
@Parallel
struct Picture { pixels: *u8, width: i32, name: string }
```

Nothing checks that about the pointer, so it has to be true. The rest of the struct is checked as ever: with an `Rc` in it, it's an error.

### Beside the program

`@task` before a call does it on another core while the program goes on, as a game that keeps drawing while it builds a tile of ground:

```som
let mut task = @task build(3, ground)     // `build` is any function, and gives a `Mesh`

let mesh = task.poll()                    // each frame: `none` until it's done, then the mesh, once
if mesh { show(mesh) }
```

A function that's always worth doing this way says so itself, and each call of it is a task:

```som
@task
fn load(level: string) -> Level { … }

let mut task = load("moon")               // a `Task<Level>`, already asked for
```

`task.finish()` waits for it instead, for a few things done at once. Dropping a task says it isn't wanted any more: one not started yet never is, so a task nothing keeps is an error. What it's given is worked out at the call and moved in, and has to be `Owned`, holding no reference, as the function that asked for it may be long gone. What several tasks use goes in an `Arc`. `som::task` has the type, `Task<Mesh>`, and `task::run(given, function)`, which `@task` is short for.

### Stopping half way

A function that `yields` stops at each `yield` and goes on from there later, for what takes many frames: loading a level, a cutscene. After `yields` comes what it says of how far it is:

```som
use som::io

struct Gpu { uploads: i32 }
struct Level { meshes: i32 }

enum Loading {
    Reading
    Uploading { left: i32 }
}

fn loads(path: string, gpu: &mut Gpu) -> Level yields Loading {
    yield Reading
    let meshes = path.len as i32            // reads the file
    for i in 0..meshes {
        yield Uploading { left: meshes - i }
        gpu.uploads += 1
    }
    Level { meshes }
}

let mut gpu = Gpu { uploads: 0 }
let mut loading = loads("alps")             // a `loads::Coroutine`: nothing has run yet
loop {                                      // each frame
    let level = loading.poll(&mut gpu)      // on to the next `yield`: `none` until it's done, then the level, once
    if level { break }
    if loading.now {                        // what it yielded last
        match loading.now {
            Reading => io::println("reading")
            Uploading { left } => io::println("{left} left")
        }
    }
}

let level = loads("sea").finish(&mut gpu)   // all of it at once
```

What it's lent, a parameter that's a reference, isn't given at the call but to each `poll` and to `finish`, so it's free in between. The others are given at the call and kept. A function with nothing to say of itself has `yields` alone, and a `yield` alone stops without changing `now`. One that gives nothing has a `poll` that gives `true` once, when it's done.

Its variables are kept over a `yield`, but no reference is: `let first = &items[0]` has to be taken again after one. Dropping a coroutine half way stops it there and drops what it holds. It can fail as any function can, `-> Level! yields Loading`, and hold another coroutine that it polls. It stays on the thread it's on, and a method can't yield yet.

## 13. Generics

Type parameters, and value parameters such as `N: usize`. Both are worked out from use where possible. Generic code is compiled separately for each type it's used with.

`:` gives the type of a value, as everywhere: `N: usize`. `is` says what a type is, the traits it has: `T is Compare + Copy`.

An `impl` of a struct's bare name is of every one of them, with the struct's own parameters: `impl Stack` has `T`, and what `struct Stack<T>` says of it. `where` after it says more: `impl Hash for Stack where T is Hash` is only of stacks whose items are `Hash`. After a method's signature, it says what its `T` has to be for the type to have that method.

```som
use som::io

/// A type parameter: `Stack<i32>`, `Stack<string>`, …
struct Stack<T> { items: List<T> }

impl Stack {
    fn new() -> Stack<T> = Stack { items: List::empty() }
    fn push(&mut self, item: T) { .items.push(item) }
    fn pop(&mut self) -> T? = .items.pop()

    /// Only a stack of what compares has it.
    fn sort(&mut self) where T is Compare { .items.sort() }
}

/// A value parameter: the size is part of the type.
struct Buffer<N: usize> { bytes: [u8; N], len: usize }

impl Buffer {
    fn new() -> Buffer<N> = Buffer { bytes: [0; N], len: 0 }
    fn capacity(&self) -> usize = N
}

/// Worked out from what it's given: `N` from the array.
fn sum<N: usize>(numbers: [i32; N]) -> i32 {
    let mut total = 0
    for n in numbers { total += n }
    total
}

fn largest<T is Compare + Copy>(a: T, b: T) -> T = if a > b a else b

let mut stack: Stack<string> = Stack::new()
stack.push("a")
stack.push("b")
let top = stack.pop() else ""

let small: Buffer<16> = Buffer::new()
io::println("{top} {small.capacity()} {sum([1, 2, 3])} {largest(2.5, 1.0)}")   // b 16 6 2.5
```

With arguments, an `impl` is of those alone: `impl Stack<i32>`. A name in them that isn't a type is a parameter once `where` names it, so a misspelled one is an error: `impl Hash for [T; N] where T is Hash, N: usize`, `impl Share for &T where T`. A bare name is every one even where the struct's parameters have defaults: a `Color` is a `Color<Opaque>`, but `impl Color` is of the translucent ones too, and `impl Color<Opaque>` isn't.

## 14. Traits

A trait says what a type can do, and generic code asks for it with a bound (`S is Shape`). Operators, comparison and writing into text are all traits.

```som
use som::io

/// What a type can do: implemented for each type on its own.
trait Shape {
    pub fn area(&self) -> f64
    /// A default, which an implementation can replace.
    pub fn describe(&self) -> string = "a shape of {self.area()}"
}

struct Square { side: f64 }
struct Circle { r: f64 }

impl Shape for Square {
    fn area(&self) -> f64 = .side * .side
}

impl Shape for Circle {
    fn area(&self) -> f64 = 3.14 * .r * .r
    fn describe(&self) -> string = "a circle"
}

/// Any `S` that's a `Shape`: compiled once for each type it's used with.
fn total<S is Shape>(shapes: &[S]) -> f64 {
    let mut sum = 0.0
    for s in shapes { sum += s.area() }
    sum
}

/// Operators are traits too: `+` is `Add`, `==` is `Eq`, `<` is `Compare`.
struct Vec2 { x: f64, y: f64 }

impl Add for Vec2 {
    fn add(&self, other: &Vec2) -> Vec2 = Vec2 { x: .x + other.x, y: .y + other.y }
}

/// And `Display` says how it's written into text.
impl Display for Vec2 {
    prop display_len: usize = "({.x}, {.y})".len
    fn display(&self, to: *u8) { "({.x}, {.y})".display(to) }
}

let squares = [Square { side: 1.0 }, Square { side: 2.0 }]
io::println("{total(&squares)}")                         // 5
io::println(Circle { r: 1.0 }.describe())
io::println(Square { side: 3.0 }.describe())

let v = Vec2 { x: 1.0, y: 2.0 } + Vec2 { x: 3.0, y: 4.0 }
io::println("{v}")                                       // (4, 6)
```

A program implements a trait only where the trait or the type is its own: its own `Shape` for
`i32`, or `Display` for its `Vec2`, but not `Display` for `List<i32>`, and `From<Celsius> for
i32` only because `Celsius` is its own. Methods of a type's own (`impl Vec2 { … }`) are only
given by whoever defines the type, so `i32` gets them from the standard library alone. That way
what the standard library's code calls is settled by the standard library, which is checked
once for every program.

## 15. Closures and function values

A plain function is a value of type `fn(…) -> …`. A closure that captures variables is taken by a type parameter bounded by `fn(…)` instead.

```som
use som::io

/// A function is a value: `fn(i32) -> i32`.
fn double(x: i32) -> i32 = x * 2

fn twice(f: fn(i32) -> i32, x: i32) -> i32 = f(f(x))

/// A closure can capture what's around it, so it's taken as anything callable that way.
fn apply<F is fn(i32) -> i32>(f: F, x: i32) -> i32 = f(x)

struct Button { clicks: i32, on_click: fn(i32) -> i32 }

io::println("{twice(double, 3)}")                       // 12

let step = 5
let add_step = (x: i32) => x + step
io::println("{apply(add_step, 1)}")                     // 6

// Iterators take closures too: `n => …` for short.
let numbers = [1, 2, 3, 4, 5, 6]
let evens = numbers.count(n => n % 2 == 0)
let doubled: i32 = numbers.where(n => n > 3).map(n => n * 2).sum()
io::println("{evens} {doubled}")                        // 3 30

// A field can hold a function, and be called like a method.
let button = Button { clicks: 0, on_click: double }
io::println("{button.on_click(21)}")                    // 42

// A generic function is a value once its type arguments are written: `identity<i32>`, not called.
fn identity<T>(x: T) -> T = x
let same: fn(i32) -> i32 = identity<i32>
io::println("{same(7)}")                                // 7
```

## 16. any

Generics pick the type while compiling. An `any Trait` picks it as the program runs, so one list can hold several types. It owns its value, on the heap.

```som
use som::io

trait Speak {
    pub fn speak(&self) -> string
}

struct Dog {}
struct Robot { id: i32 }

impl Speak for Dog { fn speak(&self) -> string = "Woof" }
impl Speak for Robot { fn speak(&self) -> string = "Beep {.id}" }

/// An `any Speak` is any value implementing `Speak`: which one is known only as it runs.
fn pick(friendly: bool) -> any Speak {
    if friendly { return Dog {} }
    Robot { id: 7 }
}

let mut voices: List<any Speak> = List::empty()
voices.push(Dog {})
voices.push(Robot { id: 1 })
voices.push(pick(false))
for v in &voices { io::println(v.speak()) }
```

## 17. Aliases and distinct types

`type A = B` is just another name. `type A = distinct B` is a new type made like `B`: it keeps `B`'s operators, but the two can't be mixed without `as`.

```som
use som::io

/// An alias: another name for the same type.
type Grid = [[u8; 3]; 3]

/// A distinct type: made like an `f64`, but a type of its own. Meters and seconds don't mix.
type Meters = distinct f64
type Seconds = distinct f64

fn speed(d: Meters, t: Seconds) -> f64 = (d as f64) / (t as f64)

let grid: Grid = [[0; 3]; 3]
let d = 100.0 as Meters
let t = 9.58 as Seconds
let further = d + d               // its operators give a `Meters` back
io::println("{speed(further, t)} {grid.len}")
// `speed(t, d)` doesn't compile.
```

What a function or struct is written with can be named as a type too, without an alias of its own: `test::return` is the type `test` returns, `test::a` its parameter `a`'s, and `Window::title` the type of `Window`'s field `title`. A method's are `Window::open::return` and `Window::open::path`. Each stands for the type written there, so changing it there changes it everywhere it's named. A part of a generic function or struct can't be named this way yet, nor of a function that shares its name with others.

```som
fn area(width: i64, height: i64) -> i64 = width * height

/// Whatever `area` returns, this takes and gives.
fn double(of: area::return) -> area::return = of * 2
```

## 18. Modules

A folder next to `main.som` is a module, and `use` loads it. Names are private to their file unless they're `mod` (their folder), `pkg` (their package) or `pub`; each file can have a function of its own by a name another has.

`main.som`:

```som
use som::io
use shapes

let r = shapes::Rect::new(2.0, 3.0)
println("{r.area()}")
```

`shapes/rect.som`:

```som
/// Every `.som` file in a folder is part of the module named after it: `shapes`.
pub struct Rect { w: f64, h: f64 }

impl Rect {
    /// `pub`: seen from outside the module. Without it, only inside.
    pub fn new(w: f64, h: f64) -> Rect = Rect { w, h }
    pub fn area(&self) -> f64 = .w * .h
}
```

A `use` starts from the program's folder, or the package's, the one with the `@package.som`, whichever file it's in: a module `shapes/round` is `use shapes::round` everywhere, in `shapes` too. In a package called `shelf`, `use inner` and `use shelf::inner`, as others say it, are the same module.

A package is a module somewhere else, a folder of `.som` files, and the program's `@package.som`, beside `main.som`, says where it is:

```som
Package {
    name: "game"
    uses: [package("json", "0.1"), local("../shapes")]
}
```

After that every file in the program, and the modules in its folders, say `use json`. The name is the one the package's own `@package.som` gives, or else its folder's; `use json as js` calls it `js` here. A package says what it uses the same way, in its own `@package.som`, and a name is one package in a program. `package("json", "0.1")` is json 0.1.0 of [the registry](https://github.com/som-language/registry), or a later version that breaks nothing; `git("github.com/owner/repo", "main")` is one in any git repository, at a tag, branch or commit. Both are fetched once, at the commit `@package.lock` says; `som package update` goes to the newest. A C library that has to be installed is said there too, `system("raylib")`, and is `use raylib` in the package: `brew install $(som package system)` installs all a program needs.

Who sees a name is said in front of it, four ways:

- nothing: its own file, and for a field, method or property also its type's `impl` blocks;
- `mod`: its module, the folder it's in;
- `pkg`: every module of its package, and nothing outside it: for a program's own modules, the whole program;
- `pub`: everyone.

`pkg` is for what a package's modules share and keep to themselves: a package that reads several file formats, each in a module of its own, can keep their readers `pkg` and give programs only the one model its root makes of them.

`as` calls any module by another name where it's used, whatever it is: `use wgpu as gpu3d` makes it `gpu3d::Gpu`, `use som::io as out` makes it `out::println`, and `use extern "stb" as image2d` a C library's `image2d::stbi_load`. Renamed, it isn't called by its own name too. `pub use … as …` passes the name on.

A function or constant of another module is always written with it: `io::println` after `use som::io`, `c::puts` after `use som::c`. So is one of another file of the same module, which needs no `use`: `shapes::area()` in a second file of `shapes`. Alone, a name is this file's. The files beside `main.som` are the exception, as their module has no name. Its structs, enums and traits can be named alone, `File` for `io::File`, if nothing nearer has that name. `use som::io::*` gives those alone too: `println`, and `io::println` as well. What's there without a `use`, like `assert` and `vec3`, is named alone too.

## 19. Contracts

Contracts are proven while compiling, not checked as the program runs. `@require` is what a function needs from its callers. `@contract` is what a function gives back, or what always holds for a struct. The same prover checks every `[i]`.

```som
use som::io

/// Indexing is proven in range while compiling: here, `i < numbers.len` holds in the loop.
fn sum(numbers: &[i32]) -> i32 {
    let mut total = 0
    for i in 0..numbers.len { total += numbers[i] }
    total
}

/// `@require`: what a function needs, proven where it's called.
@require numbers.len > 0, "there's a last one"
fn last(numbers: &[i32]) -> i32 = numbers[numbers.len - 1]

/// `@contract` above a function: what's so of what it gives, `result`.
@require size > 0, "room for one"
@contract result < size
fn slot(hash: usize, size: usize) -> usize = hash % size

/// `@contract` above a struct: what's so of every one, kept by each method.
@contract .count <= .limit
struct Counter { count: i32, limit: i32 }

impl Counter {
    @require limit >= 0
    fn new(limit: i32) -> Counter = Counter { count: 0, limit }

    fn add(&mut self) {
        if .count < .limit { .count += 1 }
    }
}

let numbers = [3, 1, 4, 1, 5]
let table = [0, 0, 0, 0]
let at = slot(13, table.len)
let mut c = Counter::new(1)
c.add()
c.add()
io::println("{sum(&numbers)} {last(&numbers)} {table[at]} {c.count}")   // 14 5 0 1
// `last` of an empty array doesn't compile: "`(&empty).len > 0` is false here".
```

What a function's `@contract` says of its result is known wherever the call is used: `table[slot(13, table.len)]` needs no `let`.

`@contract f(i) => i < n` is said of a parameter that's a function: what it's called with. A closure written for it knows it, so `sum_below(numbers.len, (i) => numbers[i])` needs no check. Where the function calls `f` itself, each call is proven to keep it. The graphics library says it of a kernel's index: `gpu.fill(&mut items, (i) => …)` knows `i < items.len` (but where the kernel waits at a `shader::barrier()`, which every thread of the last group reaches).

`each` in a `@contract` says something of every element: `@contract each .sparse < .dense.len` holds of every position in `sparse`, skipping `none`s. Reading `.sparse[i]` gives what it says; writing a value there has to keep it true by the end of the method. Any other method that changes the list forgets it, unless it's marked `@unchanged each` (as `push`, `pop`, `clear` and `swap` are), which says it adds only what it's given.

To try something out before it's proven, put `@draft` above a function, or `@draft file` first in a file. What
can't be proven there is checked as the program runs, which stops where it doesn't hold:

```som
@draft
fn pick(xs: &List<i32>, i: usize) -> i32 = xs[i]

fn main() -> i32 {
    let xs: List<i32> = [1, 2, 3]
    pick(&xs, 2)
}
```

`pick(&xs, 3)` stops with "`xs[i]` is out of bounds". Take `@draft` away and what's left to prove is an error
again, as `--strict` shows without changing anything: `som check --strict`, or `run`, `test` and `build`. An editor puts faint dots under each thing that's checked. What a function promises with `@contract`, and what a shader runs, is proven in a draft too.

## 20. Typestate

An enum value can be a type parameter, so a state can be part of a type. `impl Door` is of a door in any state, `impl Door<Open>` of an open one. Each state has its own methods, and changing state consumes the old value, so a stale state can't be used.

```som
use som::io

/// The state is part of the type: a `Door<Closed>` has no `walk_through`.
enum DoorState { Open, Closed }

struct Door<S: DoorState> { name: string }

impl Door<Closed> {
    fn new(name: string) -> Door<Closed> = Door { name }
    fn open(self) -> Door<Open> = Door { name: self.name }
}

impl Door<Open> {
    fn walk_through(&self) { io::println("through the {.name} door") }
    fn close(self) -> Door<Closed> = Door { name: self.name }
}

let door = Door::new("front")
let open = door.open()
open.walk_through()
let closed = open.close()
// `closed.walk_through()` doesn't compile, and neither does using `open` again.
```

## 21. Compile-time code

Som has no macros. Ordinary functions can run while compiling. `@` marks what the compiler settles: `@const`, `@assert`, calls like `@fib(20)`, and `@for` and `@if`, which decide what code exists. The spec is in [compile-time-code.md](compile-time-code.md).

```som
use som::io

/// An ordinary function.
fn fib(n: i64) -> i64 = if n <= 1 n else fib(n - 1) + fib(n - 2)

/// `@const` runs it while compiling: only the number ends up in the program.
@const FIB_19 = fib(19)

/// A table worked out while compiling.
fn squares() -> [i32; 10] {
    let mut table = [0; 10]
    for i in 0..10 { table[i] = (i * i) as i32 }
    table
}
@const SQUARES = squares()

/// A check while compiling: if it doesn't hold, the program won't compile.
@assert(FIB_19 == 4181, "fib(19) is 4181")

/// `@for` writes its body out once for each value, while compiling. Over a struct's fields,
/// `f` is each field: `value.f` the field, `@name(f)` its name. This works for any struct.
fn describe<T>(value: &T) -> string {
    let mut text = ""
    @for f in T { text = text + "{@name(f)}={value.f} " }
    text
}

/// And over an enum's variants.
enum Color { Red, Green, Blue }

fn color_names() -> List<string> {
    let mut names: List<string> = List::empty()
    @for v in Color { names.push(@name(v)) }
    names
}

/// `@if` keeps only the branch it picks: here, per array size.
fn kind<N: usize>(values: &[i32; N]) -> string {
    @if N == 0 { return "empty" }
    "{N} values"
}

struct Point { x: i32, y: i32 }

io::println("{FIB_19} {SQUARES[9]} {@fib(20)}")          // `@fib(…)` runs it here, while compiling
let p = Point { x: 1, y: 2 }
io::println(describe(&p))                               // x=1 y=2
for name in &color_names() { io::println(name) }
io::println(kind(&[1, 2, 3]))
```

## 22. Tests

`som test folder` runs each `@test` in it and in the modules inside it, used or not, and reports `ok` or what failed; `som test folder --filter name` runs only those with `name` in theirs, and with `--exact` only the one called that. In VS Code, `run` above a test runs it alone. `assert` is an ordinary std function: called with `@`, as `@assert`, it checks while compiling instead. A test can use `?` and `fail` without a `-> !`: it fails if they do, saying why.

`assert_recorded(&now, 0.001)` is for what's too many numbers to write out, a pose or a mesh: `now` is a `Recording` (`use som::recorded`) with rows of numbers by name, `now.row("neck 1", &[x, y, z])`. The first run keeps them in `recorded/`, beside the test and by its name, to be committed. Later runs fail if one is farther off than that, naming it. Delete the file to record it anew. A test with several gives each a name, `assert_recorded(&now, 0.001, "mesh")`, and with `CI` set a missing file is a failure.

```som
/// `som test` runs each `@test` function, each in a process of its own; `som run` leaves
/// them out.
fn double(n: i32) -> i32 = n * 2

@test
fn doubles() {
    assert(double(2) == 4)
    assert(double(-1) == -2, "negative numbers too")
}

fn half(n: i32) -> i32! {
    if n % 2 != 0 { fail "{n} is odd" }
    n / 2
}

@test
fn halves() {
    assert(half(4)? == 2)
}
```

## 23. C libraries

A C library can be used straight from its header. `use extern "raylib"` reads `raylib.h`, writes its declarations out as som, and links the library. `extern "c"` does the same for the C standard library, as `c::…` (used in the next chapter).

A package that wraps C or C++ names the git repository it lives in in its `@package.som`, as a `Dependency::Extern`. som fetches and compiles it into a folder of the package's, `.build/extern/stb`, and a file of the package uses it as it uses a package, `use stb` (`docs/package-registry.md`). Its header, `stb.h`, can be anywhere in that folder, its library is `libstb.a` in it or in its `build/`, and every directory in it with a header is where the header's own `#include`s are found. A `link` file in it (and `link.linux`, `link.macos`, `link.windows` or `link.web` for one system) names what else the program is linked with, `-lstdc++` for a library of C++, a word or more a line, `#` for a comment. Nothing needs setting in the environment, and a library that isn't built yet says how to build it. Without one, the header and library are looked for beside the program, in the system's directories, and in `CPATH` and `LIBRARY_PATH`. A header named otherwise than its library is said with `from`: `use extern "SDL3" from "SDL3/SDL.h"`. That's for a program with no `@package.som`: one that has it says its installed libraries there, `system("raylib")`, and then `use raylib`.

A som function is given to C as a callback by its name, where the header says what it takes (`fn(*, *) -> i32`), or as `compare as *`. The other way round, an address C gives is called as the function it is: `dlsym(lib, "add") as fn(i32, i32) -> i32`. Nothing checks that it's one that takes and returns that. One that returns `()` is called as C's `void` function; a pointer to a function typedef in the header, `Callback *`, is that function type too. A C handle, an `extern struct`, is a pointer, so `as` converts it to `*` and to another handle as C's cast does: `sphere as Shape`. A header named with its folder, `from "jolt/jolt.h"`, brings in the `#define`s and enums of every header it includes from that folder.

```som
/// `use extern "raylib";` reads raylib's C header, `raylib.h`, into som: its functions,
/// structs, enums and constants, checked like any other code, and linked with the library.
use extern "raylib"

raylib::init_window(800, 450, "bouncing")
raylib::set_target_fps(60)

let mut x: f32 = 400.0
let mut y: f32 = 225.0
let mut dx: f32 = 4.0
let mut dy: f32 = 3.0

while !raylib::window_should_close() {
    x += dx
    y += dy
    if x < 20.0 || x > 780.0 { dx = -dx }
    if y < 20.0 || y > 430.0 { dy = -dy }
    if raylib::is_key_pressed(KeyboardKey::Space as i32) { dx = dx * 1.5 }

    raylib::begin_drawing()
    raylib::clear_background(Color::RAYWHITE)       // `#define`d colours are constants on `Color`
    raylib::draw_circle(x as i32, y as i32, 20.0, Color::MAROON)
    raylib::draw_text("space to speed up", 10, 10, 20, Color::DARKGRAY)
    raylib::end_drawing()
}
raylib::close_window()
```

## 24. Shaders

Shaders are written in som. A `@fragment` function, or a closure given where a shader is expected, is compiled to WGSL while compiling, along with everything it calls, and runs through WebGPU with the `wgpu` library that comes with som. `som build --emit wgsl` writes the WGSL out. `@vertex` shaders, meshes and compute kernels are in [shaders.md](shaders.md).

```som live
use som::shader
use sdl
use wgpu

/// Uniforms: what the program hands a shader each frame.
struct Waves { pub time: f32 }

/// Runs on the GPU for each pixel. It's compiled to WGSL while compiling, and it's still an
/// ordinary som function: callable, and testable, on the CPU.
fn stripes(frag: shader::Fragment, u: &Waves) -> Color {
    let k = 0.5 + 0.5 * ((frag.uv.x + frag.uv.y) * 10.0 + u.time).sin()
    rgb(k, k * 0.5, 1.0 - k)
}

let mut window = sdl::Window::open("shaders", 800, 450)
let mut gpu = Gpu::open(&window)
let mut striped: Shader<Waves> = Shader::fragment(stripes)
let mut overlay = Shader::empty()

while window.frame() {
    gpu.frame(&window)
    let time = window.time()
    striped.fullscreen(&mut gpu, Waves { time })

    // A closure is a shader too: what it captures, `time`, becomes its uniforms.
    overlay.draw(&mut gpu, 100.0, 100.0, 200.0, 200.0, (frag) => rgba(1.0, 1.0, 1.0, 0.5 * frag.uv.y * time.sin().abs()))
    gpu.present()
}
```

A shader pays for all the code in it, on some GPUs even for an `if` it never takes. `@variant` before an `if` or a `match` compiles it once for each way it goes, with only that way's code:

```som
struct Ground { sea: bool, kind: u32 }

fn shade(frag: shader::Fragment, ground: &Ground) -> Color {
    @variant if ground.sea { return waves(frag) }
    @variant match ground.kind { 0 => rock(frag), 1 => sand(frag), _ => grass(frag) }
}
```

Which version it is, is picked for each draw, before the GPU starts, by what the program gave its uniforms. So it goes by uniforms, whole numbers or `bool`s, with `!`, `&&` and `||`: what differs from pixel to pixel is an error. A version is made the first time it's drawn with, beside the program: until it's there, one with all of the code is drawn, which gives the same picture. `build` on a `Material` or `Shader` makes those you name ahead, and waits for them. Past 64 of one shader, one with all of the code does for the rest, and the program says so. On the CPU it's an `if` as any other.

`som run --profile` says where one may help: an `if` on a `bool` uniform, in a shader that takes long, with a loop, texture lookups or a lot of code behind it that didn't always run.

## 25. All together: guess a number

A complete program: random numbers seeded with the time from C (`extern "c"`, which makes the C library available as `c::…`), reading input, optionals and a loop.

```som
use som::io
extern "c"

/// A seed that's different each run: the time, from C.
fn seed() -> u32 {
    let mut now: i64 = 0
    c::time(&mut now)
    now as u32
}

let mut random = Random::new(seed())
let secret = random.below(20) + 1
let mut tries = 6
io::println("Guess a number between 1 and 20.")
loop {
    let line = io::read_line() else return 1
    let guess = u32::parse(line.trim()) else {
        io::println("That wasn't a valid number, try again.")
        continue
    }
    if guess == secret {
        io::println("You Win!")
        break
    }
    io::println(if guess < secret "Too Small" else "Too Large")
    tries = tries - 1
    if tries == 0 {
        io::println("Game Over - the number was {secret}")
        break
    }
}
io::println("Thank you for playing!")
```
