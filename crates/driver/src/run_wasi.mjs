// Runs a program built for the web (WASI) under node: `node run_wasi.mjs program.wasm args…`.
// som passes this script to node with `-e`.
//
// The whole file system is open to it, from `/`, and it starts where node was started (the
// program moves to `$PWD`), so paths mean what they would for a native program. Its
// JavaScript modules, beside it, are loaded as the page loads them (see `som.js`): one
// whose default export is a function is set up for it, and an `async` function pauses it
// until it's done.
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
    let instance;
    const som = helpers(() => instance.exports);
    for (const { module: name } of WebAssembly.Module.imports(module)) {
        if (!name.endsWith('.js') || name in imports) continue;
        const loaded = await import(new URL(name, base));
        // Set up for the program, if its default export is a function.
        const functions = typeof loaded.default === 'function' ? loaded.default({ som, options: {} }) : { ...loaded };
        for (const [key, value] of Object.entries(functions)) {
            if (value?.constructor?.name === 'AsyncFunction') {
                functions[key] = new WebAssembly.Suspending(value);
                paused = true;
            }
        }
        imports[name] = functions;
    }
    if (paused) {
        imports.wasi_snapshot_preview1 = {
            ...imports.wasi_snapshot_preview1,
            proc_exit(code) {
                throw new Exit(code);
            },
        };
    }
    instance = await WebAssembly.instantiate(module, imports);
    globalThis.som = som;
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
function helpers(exports) {
    const decoder = new TextDecoder();
    const view = () => new DataView(exports().memory.buffer);
    /// The text a `cstr` points to, up to its 0 byte.
    const text = (pointer) => {
        const bytes = new Uint8Array(exports().memory.buffer);
        let end = pointer;
        while (bytes[end] !== 0) end++;
        return decoder.decode(bytes.subarray(pointer, end));
    };

    // What the program's structs are like, as it says (`som_layout`), read the first time
    // one's asked for.
    let layouts;
    const layout = (name) => {
        layouts ??= exports().som_layout ? JSON.parse(text(exports().som_layout())) : { pointer: 4, structs: {} };
        const structs = layouts.structs;
        if (structs[name]) return structs[name];
        // `WGPUBufferDescriptor` for `webgpu::WGPUBufferDescriptor`, if only one's called so.
        const found = Object.keys(structs).filter((key) => key.endsWith(`::${name}`));
        if (found.length === 1) return structs[found[0]];
        throw new Error(`the program has no struct ${name}`);
    };
    /// A 64-bit integer: a number if it's one exactly, else a BigInt.
    const big = (n) => (n >= Number.MIN_SAFE_INTEGER && n <= Number.MAX_SAFE_INTEGER ? Number(n) : n);
    const value = (type, at) => {
        const v = view();
        const pointer = layouts.pointer;
        switch (type) {
            case 'u8': return v.getUint8(at);
            case 'i8': return v.getInt8(at);
            case 'u16': return v.getUint16(at, true);
            case 'i16': return v.getInt16(at, true);
            case 'u32': return v.getUint32(at, true);
            case 'i32': return v.getInt32(at, true);
            case 'u64': return big(v.getBigUint64(at, true));
            case 'i64': return big(v.getBigInt64(at, true));
            case 'f32': return v.getFloat32(at, true);
            case 'f64': return v.getFloat64(at, true);
            case 'bool': return v.getUint8(at) !== 0;
            case 'usize': case 'ptr': return pointer === 4 ? v.getUint32(at, true) : big(v.getBigUint64(at, true));
            case 'isize': return pointer === 4 ? v.getInt32(at, true) : big(v.getBigInt64(at, true));
            case '?': return undefined;
        }
        const array = /^(.*)\[(\d+)\]$/.exec(type);
        if (array) {
            const size = sizeOf(array[1]);
            return Array.from({ length: Number(array[2]) }, (_, i) => value(array[1], at + i * size));
        }
        return read(type, at);
    };
    const sizeOf = (type) => {
        const sizes = { u8: 1, i8: 1, bool: 1, u16: 2, i16: 2, u32: 4, i32: 4, f32: 4, u64: 8, i64: 8, f64: 8 };
        return sizes[type] ?? (['usize', 'isize', 'ptr'].includes(type) ? layouts.pointer : layout(type).size);
    };
    /// Struct `name` at `at`, each field read.
    const read = (name, at) => {
        const out = {};
        for (const [field, type, offset] of layout(name).fields) out[field] = value(type, at + offset);
        return out;
    };
    /// Writes the fields `values` has of struct `name` at `at`.
    const write = (name, at, values) => {
        const v = view();
        for (const [field, type, offset] of layout(name).fields) {
            if (!(field in values)) continue;
            const x = values[field];
            const p = at + offset;
            switch (type) {
                case 'u8': case 'bool': v.setUint8(p, Number(x)); break;
                case 'i8': v.setInt8(p, x); break;
                case 'u16': v.setUint16(p, x, true); break;
                case 'i16': v.setInt16(p, x, true); break;
                case 'u32': v.setUint32(p, x, true); break;
                case 'i32': v.setInt32(p, x, true); break;
                case 'u64': v.setBigUint64(p, BigInt(x), true); break;
                case 'i64': v.setBigInt64(p, BigInt(x), true); break;
                case 'f32': v.setFloat32(p, x, true); break;
                case 'f64': v.setFloat64(p, x, true); break;
                case 'usize': case 'ptr': layouts.pointer === 4 ? v.setUint32(p, x, true) : v.setBigUint64(p, BigInt(x), true); break;
                case 'isize': layouts.pointer === 4 ? v.setInt32(p, x, true) : v.setBigInt64(p, BigInt(x), true); break;
                default: write(type, p, x);
            }
        }
    };
    return {
        get memory() {
            return exports().memory;
        },
        view,
        bytes: (pointer, length) => new Uint8Array(exports().memory.buffer, pointer, length),
        text,
        /// Calls the program's function `pointer` points to (`f as *`).
        call: (pointer, ...args) => exports().__indirect_function_table.get(pointer)(...args),
        /// `length` bytes of the program's memory, for `free` to give back.
        alloc: (length) => exports().malloc(length),
        free: (pointer) => exports().free(pointer),
        /// Struct `name`'s size, alignment, and fields: each `[name, type, offset]`.
        layout,
        read,
        write,
        /// The `count` structs `name` from `at` on.
        array: (name, count, at) => (count ? Array.from({ length: count }, (_, i) => read(name, at + i * layout(name).size)) : []),
    };
}
