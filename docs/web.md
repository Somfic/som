# The web

A som program can be built for the web: WebAssembly, with WASI's C library, run in a browser
or by node. It needs zig (`zig cc` builds it); running it outside a browser needs node.

```sh
som build --target web prog     # prog/.build/wasm32-wasi/: prog.wasm, index.html, som.js
som run --target web prog       # serves that folder on this machine, and opens a browser
som test --target web prog      # runs its @tests under node, results here
```

`--target web` is `wasm32-wasi`. The build folder is a page as it is: any static web server
can serve it. `som run` serves it from port 8000 up; arguments after `--` reach the program
through the address (`?arg=one&arg=two`).

## What a program has there

- **Output** goes to the page and the browser's console (under node, to the terminal).
- **Arguments**, **the time**, and **random numbers** work as elsewhere.
- **Files**: under node, the whole file system, relative to where it was started. In a
  browser there are none: opening one fails.
- **`@fail`** stops it with exit code 134, as an aborted native program has in a shell.
- **`som test`** runs every test in one process, as on Windows: there's no `fork`, so a test
  that fails stops the rest.

Pointers, `usize` and `isize` are 32 bits. `mem::size_of`, struct layouts and `usize::MAX` are
the web's while compiling too. A constant can call C while compiling only if no pointer or
`usize` crosses: the compiler's own C is 64-bit.

`@if WEB { … } else { … }` is code for the web alone, as `@if WINDOWS` is for Windows; what
only some systems have is checked as for them.

## JavaScript

An `extern` block naming a `.js` file declares functions a JavaScript module gives the
program. The module sits beside the `.som` file that names it, and is copied beside the
program when it's built; the page (or node) loads it.

```som
extern "page.js" {
    fn set_title(text: cstr);
    fn now() -> f64;
}

fn main() {
    @if WEB {
        page::set_title("hello");
    }
}
```

```js
// page.js
export function set_title(text) {
    document.title = som.text(text);
}

export function now() {
    return performance.now();
}
```

Its functions are the web's alone: calling one elsewhere needs an `@if WEB`, and a constant
can't call one while compiling.

What crosses is WebAssembly's numbers: integers up to 32 bits, `f32` and `f64` are JavaScript
numbers; `i64` and `u64` are BigInts; `bool` is 0 or 1. A pointer is a number, a place in the
program's memory, which the global `som` reads:

| `som.`                    |                                               |
|---------------------------|-----------------------------------------------|
| `text(pointer)`           | the text a `cstr` points to                   |
| `bytes(pointer, length)`  | a `Uint8Array` over that memory               |
| `view()`                  | a `DataView` over all of it                   |
| `memory`                  | the `WebAssembly.Memory`                      |

Take text as a `cstr` (`text.c_str`), and other memory as a pointer and a length.

## Not yet

- The page updates when the program ends: one that runs forever, like a game's loop, would
  freeze it. Games need the loop to give the browser each frame back.
- `libs/wgpu` doesn't run in a browser yet.
