// Runs a program built for the web (WASI) under node: `node run_wasi.mjs program.wasm args…`.
// som passes this script to node with `-e`.
//
// The whole file system is open to it, from `/`, and it starts where node was started (the
// program moves to `$PWD`), so paths mean what they would for a native program.
import { WASI } from 'node:wasi';
import { readFile } from 'node:fs/promises';

const [file, ...args] = process.argv.slice(1);
const wasi = new WASI({
    version: 'preview1',
    args: [file, ...args],
    env: { ...process.env, PWD: process.cwd() },
    preopens: { '/': '/' },
});
try {
    const { instance } = await WebAssembly.instantiate(await readFile(file), wasi.getImportObject());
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
