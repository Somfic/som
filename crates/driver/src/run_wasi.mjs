// Runs a program built for the web (WASI) under node: `node run_wasi.mjs program.wasm args…`.
// som passes this script to node with `-e`.
//
// The whole file system is open to it, from `/`, and it starts where node was started (the
// program moves to `$PWD`), so paths mean what they would for a native program. Its
// JavaScript modules, beside it, are loaded as the page loads them (see `som.js`): an
// `async` function pauses the program until it's done.
import { WASI } from 'node:wasi';
import { readFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';

/// What `proc_exit` throws, where the program can pause: node's WASI can't stop it then.
class Exit {
    constructor(code) {
        this.code = code;
    }
}

const [file, ...args] = process.argv.slice(1);
const wasi = new WASI({
    version: 'preview1',
    args: [file, ...args],
    env: { ...process.env, PWD: process.cwd() },
    preopens: { '/': '/' },
    returnOnExit: true,
});
try {
    const base = pathToFileURL(file);
    const module = await WebAssembly.compile(await readFile(file));
    const imports = wasi.getImportObject();
    let paused = false;
    for (const { module: name } of WebAssembly.Module.imports(module)) {
        if (!name.endsWith('.js') || name in imports) continue;
        const loaded = { ...(await import(new URL(name, base))) };
        for (const [key, value] of Object.entries(loaded)) {
            if (value?.constructor?.name === 'AsyncFunction') {
                loaded[key] = new WebAssembly.Suspending(value);
                paused = true;
            }
        }
        imports[name] = loaded;
    }
    if (paused) {
        imports.wasi_snapshot_preview1 = {
            ...imports.wasi_snapshot_preview1,
            proc_exit(code) {
                throw new Exit(code);
            },
        };
    }
    const instance = await WebAssembly.instantiate(module, imports);
    globalThis.som = helpers(instance);
    if (paused) {
        // WASI is given the memory by starting it, with a `_start` that only begins the
        // program: it runs as a promise.
        let running;
        const start = WebAssembly.promising(instance.exports._start);
        const { memory } = instance.exports;
        wasi.start({ exports: { memory, _start: () => void (running = start()) } });
        try {
            await running;
            process.exitCode = 0;
        } catch (e) {
            if (!(e instanceof Exit)) throw e;
            process.exitCode = e.code;
        }
    } else {
        process.exitCode = wasi.start(instance) ?? 0;
    }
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

/// What a JavaScript module's functions reach the program with: as `som.js` has it.
function helpers(instance) {
    const { memory, malloc, free, __indirect_function_table: table } = instance.exports;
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
        call: (pointer, ...args) => table.get(pointer)(...args),
        alloc: (length) => malloc(length),
        free: (pointer) => free(pointer),
    };
}
