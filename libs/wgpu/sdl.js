// What `wgpu.som` uses of SDL3, for a program built for the web: the window is a canvas on
// the page, and its input the page's keyboard and mouse events, given as SDL gives them.
// Sizes are in CSS pixels, SDL's points; the canvas has a pixel for each of the screen's.

const EVENT_KEY_DOWN = 0x300;
const EVENT_KEY_UP = 0x301;
const KEYS = 512;
/// SDL's mouse button masks, by the bit each is in a DOM event's `buttons`.
const BUTTONS = [[1, 1], [2, 4], [4, 2]];

/// SDL's scancode for each key, by `KeyboardEvent.code`.
const SCANCODES = { Enter: 40, Escape: 41, Backspace: 42, Tab: 43, Space: 44, Minus: 45, Equal: 46,
    BracketLeft: 47, BracketRight: 48, Backslash: 49, Semicolon: 51, Quote: 52, Backquote: 53,
    Comma: 54, Period: 55, Slash: 56, CapsLock: 57, Insert: 73, Home: 74, PageUp: 75, Delete: 76,
    End: 77, PageDown: 78, ArrowRight: 79, ArrowLeft: 80, ArrowDown: 81, ArrowUp: 82,
    ControlLeft: 224, ShiftLeft: 225, AltLeft: 226, MetaLeft: 227, ControlRight: 228,
    ShiftRight: 229, AltRight: 230, MetaRight: 231 };
for (let i = 0; i < 26; i++) SCANCODES[`Key${String.fromCharCode(65 + i)}`] = 4 + i;
for (let i = 1; i <= 9; i++) SCANCODES[`Digit${i}`] = 29 + i;
SCANCODES.Digit0 = 39;
for (let i = 1; i <= 12; i++) SCANCODES[`F${i}`] = 57 + i;

let canvas;
/// Keys pressed and let go since `sdl_poll_event` last took them: each its event type and
/// scancode.
const events = [];
/// Where the keyboard state is in the program's memory: a byte for each scancode.
let keyboard = 0;
const held = new Uint8Array(KEYS);
const mouse = { x: 0, y: 0, buttons: 0, dx: 0, dy: 0 };
let grabbing = false;

export function sdl_init(flags) {
    return 1;
}

export function sdl_quit() {}

/// The canvas, `width` by `height` points, at the top of the page.
export function sdl_create_window(title, width, height, flags) {
    document.title = som.text(title);
    canvas = document.createElement('canvas');
    canvas.style.width = `${width}px`;
    canvas.style.height = `${height}px`;
    canvas.style.display = 'block';
    canvas.style.outline = 'none';
    canvas.tabIndex = 0;
    document.body.prepend(canvas);
    fit();

    const key = (down) => (event) => {
        const scancode = SCANCODES[event.code];
        if (scancode === undefined) return;
        if (!event.metaKey && !event.ctrlKey) event.preventDefault();
        if (down && !event.repeat) events.push([EVENT_KEY_DOWN, scancode]);
        if (!down) events.push([EVENT_KEY_UP, scancode]);
        held[scancode] = down ? 1 : 0;
    };
    window.addEventListener('keydown', key(true));
    window.addEventListener('keyup', key(false));
    window.addEventListener('blur', () => held.fill(0));
    const moved = (event) => {
        const box = canvas.getBoundingClientRect();
        mouse.x = event.clientX - box.left;
        mouse.y = event.clientY - box.top;
        mouse.dx += event.movementX;
        mouse.dy += event.movementY;
        mouse.buttons = buttons(event.buttons);
    };
    window.addEventListener('pointermove', moved);
    window.addEventListener('pointerdown', moved);
    window.addEventListener('pointerup', moved);
    canvas.addEventListener('contextmenu', (event) => event.preventDefault());
    // The pointer can only be locked when it's clicked.
    canvas.addEventListener('click', () => {
        if (grabbing && document.pointerLockElement !== canvas) canvas.requestPointerLock();
    });
    return 1;
}

/// SDL's mask of the buttons a DOM event's `buttons` has.
function buttons(dom) {
    return BUTTONS.reduce((mask, [bit, sdl]) => (dom & bit ? mask | sdl : mask), 0);
}

/// The canvas's pixels, as many as the screen has where it is.
function fit() {
    const scale = window.devicePixelRatio || 1;
    canvas.width = Math.round(canvas.clientWidth * scale);
    canvas.height = Math.round(canvas.clientHeight * scale);
}

export function sdl_destroy_window(window) {}

export function sdl_raise_window(window) {
    canvas.focus();
    return 1;
}

export function sdl_get_window_size(window, width, height) {
    som.view().setInt32(width, canvas.clientWidth, true);
    som.view().setInt32(height, canvas.clientHeight, true);
    return 1;
}

export function sdl_get_window_size_in_pixels(_window, width, height) {
    const scale = window.devicePixelRatio || 1;
    som.view().setInt32(width, Math.round(canvas.clientWidth * scale), true);
    som.view().setInt32(height, Math.round(canvas.clientHeight * scale), true);
    return 1;
}

/// The next key pressed or let go, as an `SDL_KeyboardEvent`: its type first, its scancode
/// the seventh 32-bit word.
export function sdl_poll_event(event) {
    const next = events.shift();
    if (!next) return 0;
    const view = som.view();
    view.setUint32(event, next[0], true);
    view.setUint32(event + 24, next[1], true);
    return 1;
}

export function sdl_get_keyboard_state(count) {
    if (!keyboard) keyboard = som.alloc(KEYS);
    som.bytes(keyboard, KEYS).set(held);
    if (count) som.view().setInt32(count, KEYS, true);
    return keyboard;
}

export function sdl_get_mouse_state(x, y) {
    som.view().setFloat32(x, mouse.x, true);
    som.view().setFloat32(y, mouse.y, true);
    return mouse.buttons;
}

/// How far the mouse moved since this was last asked.
export function sdl_get_relative_mouse_state(x, y) {
    som.view().setFloat32(x, mouse.dx, true);
    som.view().setFloat32(y, mouse.dy, true);
    mouse.dx = 0;
    mouse.dy = 0;
    return mouse.buttons;
}

/// Locks the pointer to the canvas the next time it's clicked: a page can't before.
export function sdl_set_window_relative_mouse_mode(window, enabled) {
    grabbing = !!enabled;
    if (!grabbing && document.pointerLockElement === canvas) document.exitPointerLock();
    return 1;
}

export function sdl_get_ticks() {
    return BigInt(Math.floor(performance.now()));
}

export async function sdl_delay(ms) {
    await new Promise((done) => setTimeout(done, ms));
}
