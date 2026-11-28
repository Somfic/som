// The functions `main.som` declares from `extern "shapes.js"`.
export function area(rect) {
    const r = som.read('Rect', rect);
    return r.visible ? r.size.x * r.size.y : 0;
}

export function grow(rect, by) {
    const { size } = som.read('Rect', rect);
    som.write('Rect', rect, { size: { x: size.x + by, y: size.y + by } });
}

export function id_doubled(rect) {
    return BigInt(som.read('Rect', rect).id) * 2n;
}
