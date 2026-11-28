// What `wgpu.som` uses of SDL3, for a program built for the web: the window is a canvas, and
// its input the page's keyboard and mouse events on it, given as SDL gives them. Sizes are
// in CSS pixels, SDL's points; the canvas has a pixel for each of the screen's.
//
// Set up for each program (see `som.js`): its window is `options.canvas` if the page gives
// one, sized by the page, or else a canvas this makes to fill the page, and the window it's
// on. Its keys are those pressed while its canvas has focus, which a click gives it.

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

/// SDL's mask of the buttons a DOM event's `buttons` has.
function buttons(dom) {
    return BUTTONS.reduce((mask, [bit, sdl]) => (dom & bit ? mask | sdl : mask), 0);
}

export default function ({ som, options }) {
    let canvas;
    /// Whether the canvas is one this made, filling the page.
    let filling = false;
    /// Keys pressed and let go since `sdl_poll_event` last took them: each its event type and
    /// scancode.
    const events = [];
    /// Where the keyboard state is in the program's memory: a byte for each scancode.
    let keyboard = 0;
    const held = new Uint8Array(KEYS);
    const mouse = { x: 0, y: 0, buttons: 0, dx: 0, dy: 0 };
    let grabbing = false;

    /// The canvas's pixels, as many as the screen has where it is.
    function fit() {
        const scale = window.devicePixelRatio || 1;
        canvas.width = Math.round(canvas.clientWidth * scale);
        canvas.height = Math.round(canvas.clientHeight * scale);
    }

    /// The page's canvas, or one filling the page: `options.canvas` from then on, for
    /// `webgpu.js` to draw to. One the page doesn't size is `width` by `height` points.
    function sdl_create_window(title, width, height, flags) {
        canvas = options.canvas;
        if (canvas) {
            // Unstyled, a canvas is as big as its pixels, which would grow with each fit.
            if (canvas.clientWidth === canvas.width && canvas.clientHeight === canvas.height) {
                canvas.style.width = `${width}px`;
                canvas.style.height = `${height}px`;
            }
        } else {
            document.title = som.text(title);
            canvas = document.createElement('canvas');
            Object.assign(canvas.style, { position: 'fixed', inset: '0', width: '100%', height: '100%' });
            document.body.prepend(canvas);
            options.canvas = canvas;
            filling = true;
        }
        canvas.style.display = 'block';
        canvas.style.outline = 'none';
        canvas.style.touchAction = 'none';
        if (canvas.tabIndex < 0) canvas.tabIndex = 0;
        fit();

        const key = (down) => (event) => {
            const scancode = SCANCODES[event.code];
            if (scancode === undefined) return;
            if (!event.metaKey && !event.ctrlKey) event.preventDefault();
            if (down && !event.repeat) events.push([EVENT_KEY_DOWN, scancode]);
            if (!down) events.push([EVENT_KEY_UP, scancode]);
            held[scancode] = down ? 1 : 0;
        };
        canvas.addEventListener('keydown', key(true));
        canvas.addEventListener('keyup', key(false));
        canvas.addEventListener('blur', () => held.fill(0));
        const moved = (event) => {
            const box = canvas.getBoundingClientRect();
            mouse.x = event.clientX - box.left;
            mouse.y = event.clientY - box.top;
            mouse.dx += event.movementX;
            mouse.dy += event.movementY;
            mouse.buttons = buttons(event.buttons);
        };
        // Moving is followed outside the canvas too, as SDL follows a drag out of the window.
        window.addEventListener('pointermove', moved);
        window.addEventListener('pointerup', moved);
        canvas.addEventListener('pointerdown', (event) => {
            canvas.focus();
            moved(event);
        });
        canvas.addEventListener('contextmenu', (event) => event.preventDefault());
        // The pointer can only be locked when it's clicked.
        canvas.addEventListener('click', () => {
            if (grabbing && document.pointerLockElement !== canvas) canvas.requestPointerLock();
        });
        return 1;
    }

    return {
        sdl_init: () => 1,
        sdl_quit() {},
        sdl_create_window,
        sdl_destroy_window() {},

        /// Focuses the canvas filling the page; one on the page takes focus when it's clicked,
        /// not from the others.
        sdl_raise_window() {
            if (filling) canvas.focus();
            return 1;
        },

        sdl_get_window_size(_window, width, height) {
            som.view().setInt32(width, canvas.clientWidth, true);
            som.view().setInt32(height, canvas.clientHeight, true);
            return 1;
        },

        sdl_get_window_size_in_pixels(_window, width, height) {
            const scale = window.devicePixelRatio || 1;
            som.view().setInt32(width, Math.round(canvas.clientWidth * scale), true);
            som.view().setInt32(height, Math.round(canvas.clientHeight * scale), true);
            return 1;
        },

        /// The next key pressed or let go, as an `SDL_KeyboardEvent`: its type first, its
        /// scancode the seventh 32-bit word.
        sdl_poll_event(event) {
            const next = events.shift();
            if (!next) return 0;
            const view = som.view();
            view.setUint32(event, next[0], true);
            view.setUint32(event + 24, next[1], true);
            return 1;
        },

        sdl_get_keyboard_state(count) {
            if (!keyboard) keyboard = som.alloc(KEYS);
            som.bytes(keyboard, KEYS).set(held);
            if (count) som.view().setInt32(count, KEYS, true);
            return keyboard;
        },

        sdl_get_mouse_state(x, y) {
            som.view().setFloat32(x, mouse.x, true);
            som.view().setFloat32(y, mouse.y, true);
            return mouse.buttons;
        },

        /// How far the mouse moved since this was last asked.
        sdl_get_relative_mouse_state(x, y) {
            som.view().setFloat32(x, mouse.dx, true);
            som.view().setFloat32(y, mouse.dy, true);
            mouse.dx = 0;
            mouse.dy = 0;
            return mouse.buttons;
        },

        /// Locks the pointer to the canvas the next time it's clicked: a page can't before.
        sdl_set_window_relative_mouse_mode(_window, enabled) {
            grabbing = !!enabled;
            if (!grabbing && document.pointerLockElement === canvas) document.exitPointerLock();
            return 1;
        },

        sdl_get_ticks: () => BigInt(Math.floor(performance.now())),

        async sdl_delay(ms) {
            await new Promise((done) => setTimeout(done, ms));
        },
    };
}
