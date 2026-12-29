# som runtime exception

The som compiler and its tools are licensed under the GNU General Public License, version 3 or
(at your option) any later version: see [LICENSE](LICENSE). This is an additional permission
under section 7 of that license.

The standard library, `std/`, is not under that license but under the Apache License 2.0 with LLVM
exceptions: see [std/LICENSE](std/LICENSE).

"Runtime code" is any part of the compiler that it puts in, or places beside, what it makes from
a program, in source or compiled form. It includes:

- the C, WGSL, JavaScript and HTML that the compiler writes, and the text in its own source that
  it writes them from;
- `clock.c`, `hot.c`, `stack.c` and `threads.c` in `crates/compiler/10-codegen/src`, and the
  profiler's C code in `profile.rs` there;
- `web/som.js`, `web/index.html` and `run_wasi.mjs` in `crates/driver/src`.

"Output" is what the compiler makes from a program: generated source, object files, libraries,
executables, WebAssembly modules, shaders, and the files placed beside them to run them.

You have permission to use, copy, change and convey output, including the runtime code in it,
under terms of your choice, with no requirement from the GNU General Public License. Compiling a
program with som does not by itself place that program under the GNU General Public License.

This permission does not cover the compiler itself: using runtime code as part of a compiler, or
of another work that is not output, is under the GNU General Public License alone.

If you change the compiler, you may extend this exception to your version, but you do not have
to. If you do not wish to, delete this file from your version.

## Linking with inferno

The `som` command draws flame graphs with [inferno](https://github.com/jonhoo/inferno), whose
license, the CDDL-1.0, is not compatible with the GNU General Public License. As a further
additional permission under section 7, you may link or combine the compiler and its tools with
inferno, or a changed version of it under the same license, and convey the result. The GNU
General Public License still applies to all of it but inferno, which stays under its own.
