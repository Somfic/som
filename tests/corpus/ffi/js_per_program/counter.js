// The functions `main.som` declares from `extern "counter.js"`, set up for it.
export default function ({ som }) {
    let count = 0;
    return {
        next: () => ++count,
        length: (text) => som.text(text).length,
    };
}
