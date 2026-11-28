// Runs a som program built for the web in a browser: `run('program.wasm')`.
//
// The program is built against WASI's C library, which calls the system through WASI's
// functions. This gives it those a page can: its output, written to the page and the
// console; its arguments; the time; random numbers. There are no files: opening one fails.
// Anything else WASI has fails with ENOSYS.
//
// A JavaScript module the program declares functions from, `extern "canvas.js" { … }`, sits
// beside it, and is loaded and given to it. Its functions get the program's numbers: an
// `i64` is a BigInt; a pointer is a number, a place in the program's memory, which
// `globalThis.som` reads: `som.text(pointer)` for a `cstr`, `som.bytes(pointer, length)`.
// An `async` one pauses the program until it's done.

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

/// Where the program's output goes: the page's `#output`, if it has one, and the console.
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

/// What a JavaScript module's functions reach the program with, as `som`: its memory, and
/// its functions by pointer.
export function helpers(instance) {
    const { memory, malloc, free, __indirect_function_table: table } = instance.exports;
    const decoder = new TextDecoder();
    return {
        get memory() {
            return memory;
        },
        view: () => new DataView(memory.buffer),
        bytes: (pointer, length) => new Uint8Array(memory.buffer, pointer, length),
        /// The text a `cstr` points to, up to its 0 byte.
        text(pointer) {
            const bytes = new Uint8Array(memory.buffer);
            let end = pointer;
            while (bytes[end] !== 0) end++;
            return decoder.decode(bytes.subarray(pointer, end));
        },
        /// Calls the program's function `pointer` points to (`f as *`).
        call: (pointer, ...args) => table.get(pointer)(...args),
        /// `length` bytes of the program's memory, for `free` to give back.
        alloc: (length) => malloc(length),
        free: (pointer) => free(pointer),
    };
}

/// The JavaScript modules `module` imports functions from, loaded from beside `base`. An
/// `async` function pauses the program until it's done (with JSPI): `paused` says if any is.
export async function jsModules(module, base) {
    const modules = {};
    let paused = false;
    for (const { module: name } of WebAssembly.Module.imports(module)) {
        if (!name.endsWith('.js') || name in modules) continue;
        const loaded = { ...(await import(new URL(name, base))) };
        for (const [key, value] of Object.entries(loaded)) {
            if (value?.constructor?.name !== 'AsyncFunction') continue;
            if (!('Suspending' in WebAssembly)) {
                throw new Error(`${name}'s ${key} is async, which needs a browser that can pause WebAssembly (JSPI)`);
            }
            loaded[key] = new WebAssembly.Suspending(value);
            paused = true;
        }
        modules[name] = loaded;
    }
    return { modules, paused };
}

/// Runs the program at `url`, with `args` after its name: its exit code.
export async function run(url, { args = [], env = {}, output = document.getElementById('output') } = {}) {
    let memory;
    const view = () => new DataView(memory.buffer);
    const bytes = () => new Uint8Array(memory.buffer);
    const encoder = new TextEncoder();

    const stdout = new Output(output, console.log);
    const stderr = new Output(output, console.error);
    const streams = { 1: stdout, 2: stderr };

    const argv = [url.split('/').pop(), ...args].map((a) => encoder.encode(a + '\0'));
    const environ = Object.entries({ PWD: '/', ...env }).map(([k, v]) => encoder.encode(`${k}=${v}\0`));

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
    const { modules, paused } = await jsModules(module, base);
    const instance = await WebAssembly.instantiate(module, {
        ...modules,
        wasi_snapshot_preview1: unsupported,
    });
    memory = instance.exports.memory;
    globalThis.som = helpers(instance);
    // Where a function can pause it, it runs as a promise, and the page goes on meanwhile.
    const start = paused ? WebAssembly.promising(instance.exports._start) : instance.exports._start;
    let code = 0;
    try {
        await start();
    } catch (e) {
        if (e instanceof Exit) {
            code = e.code;
        } else if (e instanceof WebAssembly.RuntimeError) {
            // `abort` (`@fail`, `@unreachable`) traps as `unreachable`, having said why.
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
