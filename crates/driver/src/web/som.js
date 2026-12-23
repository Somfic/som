// Runs som programs built for the web in a page, as many as it likes:
//
//     const program = start('pathtracer.wasm', { canvas, output });
//     await program.exited;   // its exit code
//     program.stop();
//
// A program is built against WASI's C library, which calls the system through WASI's
// functions. This gives it those a page can: its output, written to `options.output` (if
// there is one) and the console; its arguments, `options.args`; its environment,
// `options.env`; the time; random numbers. There are no files: opening one fails. Anything
// else WASI has fails with ENOSYS.
//
// A JavaScript module the program declares functions from, `extern "canvas.js" { … }`, sits
// beside it, and is loaded and given to it. Its functions get the program's numbers: an
// `i64` is a BigInt; a pointer is a number, a place in the program's memory. An `async` one
// pauses the program until it's done.
//
// A module whose default export is a function is set up for each program: it's called with
// `{ som, options }`, that program's memory helpers and the options it was started with,
// and gives the functions. Each program then has its own of whatever the module keeps:
// the `sdl` package's `sdl.js` its canvas, from `options.canvas`. A module of plain exports is
// shared, and reads the program calling it from `globalThis.som`.

const ESUCCESS = 0;
const EBADF = 8;
const ENOENT = 44;
const ENOSYS = 52;

/// What `proc_exit` throws to stop the program, with its exit code.
class Exit {
    constructor(code) {
        this.code = code;
    }
}

/// What a pause throws once the program's been stopped.
class Stopped {}

/// Where a program's output goes: its `output` element, if it has one, and the console.
class Output {
    constructor(element, log) {
        this.element = element;
        this.log = log;
        this.line = '';
        this.decoder = new TextDecoder();
    }

    write(bytes) {
        const text = this.decoder.decode(bytes, { stream: true });
        if (this.element) this.element.textContent += text;
        this.line += text;
        const lines = this.line.split('\n');
        this.line = lines.pop();
        for (const line of lines) this.log(line);
    }

    flush() {
        if (this.line) this.log(this.line);
        this.line = '';
    }
}

/// What a JavaScript module's functions reach a program with, as `som`: its memory, its
/// functions by pointer, and its structs by name, laid out as the program says they are
/// (its `som_layout`). A 64-bit integer read is a number if it's exactly one, else a BigInt.
/// `exports` gives the instance's exports, once there is one.
export function helpers(exports) {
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

/// The functions of the JavaScript modules `module` imports from, loaded from beside `base`
/// and set up for one program, `context` (`{ som, options }`). An `async` function pauses
/// it (with JSPI), and throws `Stopped` once `stopped()` says it's been stopped: `paused`
/// says if there's any.
export async function jsModules(module, base, context, stopped = () => false) {
    const modules = {};
    let paused = false;
    for (const { module: name } of WebAssembly.Module.imports(module)) {
        if (!name.endsWith('.js') || name in modules) continue;
        const loaded = await import(new URL(name, base));
        const perProgram = typeof loaded.default === 'function';
        const functions = perProgram ? loaded.default(context) : { ...loaded };
        const wrapped = {};
        for (const [key, value] of Object.entries(functions)) {
            if (typeof value !== 'function') continue;
            // A shared module reads the program calling it from `globalThis.som`.
            const call = perProgram ? value : (...args) => {
                globalThis.som = context.som;
                return value(...args);
            };
            if (value.constructor?.name !== 'AsyncFunction') {
                wrapped[key] = call;
                continue;
            }
            if (!('Suspending' in WebAssembly)) {
                throw new Error(`${name}'s ${key} is async, which needs a browser that can pause WebAssembly (JSPI)`);
            }
            wrapped[key] = new WebAssembly.Suspending(async (...args) => {
                const result = await call(...args);
                if (stopped()) throw new Stopped();
                return result;
            });
            paused = true;
        }
        modules[name] = wrapped;
    }
    return { modules, paused };
}

/// Starts the program at `url`. `options`: `args` after its name, `env`, the `output`
/// element its output is written to, and whatever its JavaScript modules read (`canvas`).
/// Gives at once `exited`, a promise of its exit code (`null` if it's stopped), and
/// `stop()`, which stops it the next time it pauses.
export function start(url, options = {}) {
    let stopping = false;
    const exited = launch(url, { ...options }, () => stopping);
    return {
        exited,
        stop() {
            stopping = true;
        },
    };
}

/// Runs the program at `url` to its end: its exit code.
export function run(url, options = {}) {
    return start(url, options).exited;
}

async function launch(url, options, stopped) {
    let instance;
    const som = helpers(() => instance.exports);
    const view = () => som.view();
    const bytes = () => new Uint8Array(instance.exports.memory.buffer);
    const encoder = new TextEncoder();

    const stdout = new Output(options.output, console.log);
    const stderr = new Output(options.output, console.error);
    const streams = { 1: stdout, 2: stderr };

    const argv = [url.split('/').pop(), ...(options.args ?? [])].map((a) => encoder.encode(a + '\0'));
    const environ = Object.entries({ PWD: '/', ...options.env }).map(([k, v]) => encoder.encode(`${k}=${v}\0`));

    // `args_get` and `environ_get`: pointers to each string, then the strings.
    const strings = (list) => ({
        sizes(count, size) {
            view().setUint32(count, list.length, true);
            view().setUint32(size, list.reduce((n, s) => n + s.length, 0), true);
            return ESUCCESS;
        },
        get(pointers, buffer) {
            for (const s of list) {
                view().setUint32(pointers, buffer, true);
                bytes().set(s, buffer);
                pointers += 4;
                buffer += s.length;
            }
            return ESUCCESS;
        },
    });
    const args_ = strings(argv);
    const env_ = strings(environ);

    const wasi = {
        args_sizes_get: args_.sizes,
        args_get: args_.get,
        environ_sizes_get: env_.sizes,
        environ_get: env_.get,

        fd_write(fd, iovs, count, written) {
            const stream = streams[fd];
            if (!stream) return EBADF;
            let total = 0;
            for (let i = 0; i < count; i++) {
                const at = view().getUint32(iovs + 8 * i, true);
                const len = view().getUint32(iovs + 8 * i + 4, true);
                stream.write(bytes().slice(at, at + len));
                total += len;
            }
            view().setUint32(written, total, true);
            return ESUCCESS;
        },
        // Nothing to read: standard input is at its end.
        fd_read(fd, iovs, count, read) {
            if (fd !== 0) return EBADF;
            view().setUint32(read, 0, true);
            return ESUCCESS;
        },
        // Standard input, output and error are character devices.
        fd_fdstat_get(fd, stat) {
            if (fd > 2) return EBADF;
            view().setUint8(stat, 2);
            view().setUint16(stat + 2, 0, true);
            view().setBigUint64(stat + 8, 0n, true);
            view().setBigUint64(stat + 16, 0n, true);
            return ESUCCESS;
        },
        fd_fdstat_set_flags: () => ESUCCESS,
        fd_close: (fd) => (fd <= 2 ? ESUCCESS : EBADF),
        fd_seek: () => EBADF,
        // No folders are open to it: there are no files.
        fd_prestat_get: () => EBADF,
        fd_prestat_dir_name: () => EBADF,
        path_open: () => ENOENT,

        clock_time_get(id, precision, time) {
            const ms = id === 0 ? Date.now() : performance.now();
            view().setBigUint64(time, BigInt(Math.round(ms * 1e6)), true);
            return ESUCCESS;
        },
        clock_res_get(id, resolution) {
            view().setBigUint64(resolution, 1000n, true);
            return ESUCCESS;
        },
        random_get(buffer, len) {
            // `getRandomValues` fills at most 65536 bytes at a time.
            for (let at = 0; at < len; at += 65536) {
                crypto.getRandomValues(bytes().subarray(buffer + at, buffer + Math.min(len, at + 65536)));
            }
            return ESUCCESS;
        },
        sched_yield: () => ESUCCESS,
        proc_exit(code) {
            throw new Exit(code);
        },
    };
    const unsupported = new Proxy(wasi, {
        get: (functions, name) => functions[name] ?? (() => ENOSYS),
    });

    const base = new URL(url, location.href);
    const module = await WebAssembly.compile(await (await fetch(base)).arrayBuffer());
    const { modules, paused } = await jsModules(module, base, { som, options }, stopped);
    instance = await WebAssembly.instantiate(module, {
        ...modules,
        wasi_snapshot_preview1: unsupported,
    });
    globalThis.som = som;
    // Where a function can pause it, it runs as a promise, and the page goes on meanwhile.
    const main = paused ? WebAssembly.promising(instance.exports._start) : instance.exports._start;
    let code = 0;
    try {
        await main();
    } catch (e) {
        if (e instanceof Exit) {
            code = e.code;
        } else if (e instanceof Stopped) {
            code = null;
        } else if (e instanceof WebAssembly.RuntimeError) {
            // `abort` (`@fail`, `@impossible`) traps as `unreachable`, having said why.
            if (e.message !== 'unreachable') stderr.write(encoder.encode(`crashed: ${e.message}\n`));
            code = e.message === 'unreachable' ? 134 : 139;
        } else {
            throw e;
        }
    }
    stdout.flush();
    stderr.flush();
    return code;
}
