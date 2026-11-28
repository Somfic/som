// Runs a program built for the web (WASI) under node: `node run_wasi.mjs program.wasm args…`.
// som passes this script to node with `-e`.
//
// The whole file system is open to it, from `/`, and it starts where node was started (the
// program moves to `$PWD`), so paths mean what they would for a native program. Its
// JavaScript modules, beside it, are loaded as the page loads them (see `som.js`).
import { WASI } from 'node:wasi';
import { readFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';

const [file, ...args] = process.argv.slice(1);
const wasi = new WASI({
    version: 'preview1',
    args: [file, ...args],
    env: { ...process.env, PWD: process.cwd() },
    preopens: { '/': '/' },
});
try {
    const base = pathToFileURL(file);
    const module = await WebAssembly.compile(await readFile(file));
    const imports = wasi.getImportObject();
    for (const { module: name } of WebAssembly.Module.imports(module)) {
        if (name.endsWith('.js') && !(name in imports)) {
            imports[name] = await import(new URL(name, base));
        }
    }
    const instance = await WebAssembly.instantiate(module, imports);
    globalThis.som = memoryHelpers(instance.exports.memory);
    process.exitCode = wasi.start(instance) ?? 0;
} catch (e) {
    if (!(e instanceof WebAssembly.RuntimeError)) throw e;
    // `abort` (`@fail`, `@unreachable`) traps as `unreachable`, having said why: exit as a
    // native program killed by SIGABRT does in a shell. Anything else is a crash.
    if (e.message === 'unreachable') {
        process.exitCode = 134;
    } else {
        process.stderr.write(`crashed: ${e.message}\n`);
        process.exitCode = 139;
    }
}

/// What a JavaScript module's functions read the program's memory with: as `som.js` has it.
function memoryHelpers(memory) {
    const decoder = new TextDecoder();
    return {
        get memory() {
            return memory;
        },
        view: () => new DataView(memory.buffer),
        bytes: (pointer, length) => new Uint8Array(memory.buffer, pointer, length),
        text(pointer) {
            const bytes = new Uint8Array(memory.buffer);
            let end = pointer;
            while (bytes[end] !== 0) end++;
            return decoder.decode(bytes.subarray(pointer, end));
        },
    };
}
