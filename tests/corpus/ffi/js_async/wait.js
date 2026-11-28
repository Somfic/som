// The functions `main.som` declares from `extern "wait.js"`: they pause it.
export async function sleep(ms) {
    await new Promise((done) => setTimeout(done, ms));
}

export async function later(callback, value) {
    await sleep(1);
    return som.call(callback, value);
}
