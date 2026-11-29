// The functions `main.som` declares from `extern "page.js"`.
export function answer() {
    return 42;
}

export function length(text) {
    return som.text(text).length;
}

export function add(a, b) {
    return a + b;
}

export function twice(n) {
    return n * 2n;
}
