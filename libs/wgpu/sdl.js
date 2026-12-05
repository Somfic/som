// What `wgpu.som` uses of SDL3, for a program built for the web: the window is a canvas, and
// its input the page's keyboard and mouse events on it, given as SDL gives them. Sizes are
// in CSS pixels, SDL's points; the canvas has a pixel for each of the screen's.
//
// Set up for each program (see `som.js`): its window is `options.canvas` if the page gives
// one, sized by the page, or else a canvas this makes to fill the page, and the window it's
// on. Its keys are those pressed while its canvas has focus, which a click gives it.
//
// What `sdl_poll_event` gives are `SDL_Event`s laid out as SDL lays them out (for pointers of 4
// bytes): keys, the mouse's motion, buttons and wheel, text typed, and the window's focus and the
// mouse leaving. Text comes through a hidden text field the page focuses while the program asks
// for text input, so a browser's input method, and its dead keys, compose into it; the clipboard
// is what the page was last pasted, and what the program copied.

const EVENT_WINDOW_MOUSE_LEAVE = 0x20d;
const EVENT_WINDOW_FOCUS_GAINED = 0x20e;
const EVENT_WINDOW_FOCUS_LOST = 0x20f;
const EVENT_KEY_DOWN = 0x300;
const EVENT_KEY_UP = 0x301;
const EVENT_TEXT_INPUT = 0x303;
const EVENT_MOUSE_MOTION = 0x400;
const EVENT_MOUSE_BUTTON_DOWN = 0x401;
const EVENT_MOUSE_BUTTON_UP = 0x402;
const EVENT_MOUSE_WHEEL = 0x403;
/// The size of an `SDL_Event`.
const EVENT_BYTES = 128;
const KEYS = 512;
/// SDL's modifier bits, as a DOM event's flags set them.
const MOD_SHIFT = 1;
const MOD_CTRL = 64;
const MOD_ALT = 256;
const MOD_GUI = 1024;
/// A `Cursor`'s CSS name, by its number.
const CURSORS = ['default', 'pointer', 'text', 'ew-resize', 'ns-resize', 'move', 'not-allowed'];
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

/// SDL's modifier bits for a DOM event's flags.
function modifiers(event) {
    return (event.shiftKey ? MOD_SHIFT : 0) | (event.ctrlKey ? MOD_CTRL : 0)
        | (event.altKey ? MOD_ALT : 0) | (event.metaKey ? MOD_GUI : 0);
}

export default function ({ som, options }) {
    let canvas;
    /// Whether the canvas is one this made, filling the page.
    let filling = false;
    /// What the page has seen since `sdl_poll_event` last took it: each a function that writes the
    /// event, `write` made it.
    const events = [];
    /// An event of `type`, to be written where `sdl_poll_event` is given room: `fill` writes its
    /// fields, at `at`, after the type.
    function write(type, fill) {
        return (view, at) => {
            view.setUint32(at, type, true);
            if (fill) fill(view, at);
        };
    }
    /// Where the keyboard state is in the program's memory: a byte for each scancode.
    let keyboard = 0;
    const held = new Uint8Array(KEYS);
    const mouse = { x: 0, y: 0, buttons: 0, dx: 0, dy: 0 };
    let grabbing = false;
    /// Whether the program has asked for typed text, and the field that takes it, made then.
    let typing = false;
    let field = null;
    /// What takes the keys of the canvas, and of the field too.
    let keydown;
    let keyup;
    /// What was last composed, to count it once where a browser tells it twice.
    let composed = { text: '', at: 0 };
    /// The clipboard's text, as far as a page knows it.
    let clipboard = '';
    /// What the last text event pointed to, freed at the next.
    let spoken = 0;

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
            // A key that's part of composing, a candidate chosen, isn't a key: the text is.
            if (event.isComposing || event.keyCode === 229) return;
            const scancode = SCANCODES[event.code];
            if (scancode === undefined) return;
            // A letter is left alone while text is taken, for the field to be typed into, and a
            // key with control or the command key held, for a copy or a paste to happen.
            const printable = event.key.length === 1;
            if (!event.metaKey && !event.ctrlKey && !(typing && printable)) event.preventDefault();
            if (down) {
                events.push(write(EVENT_KEY_DOWN, (view, at) => {
                    view.setUint32(at + 24, scancode, true);
                    view.setUint16(at + 32, modifiers(event), true);
                    view.setUint8(at + 36, 1);
                    view.setUint8(at + 37, event.repeat ? 1 : 0);
                }));
            } else {
                events.push(write(EVENT_KEY_UP, (view, at) => {
                    view.setUint32(at + 24, scancode, true);
                    view.setUint16(at + 32, modifiers(event), true);
                }));
            }
            held[scancode] = down ? 1 : 0;
        };
        keydown = key(true);
        keyup = key(false);
        canvas.addEventListener('keydown', keydown);
        canvas.addEventListener('keyup', keyup);
        canvas.addEventListener('blur', () => held.fill(0));
        // The window has the keyboard or doesn't, whichever of the canvas and the text field is
        // the one with it.
        window.addEventListener('focus', () => events.push(write(EVENT_WINDOW_FOCUS_GAINED)));
        window.addEventListener('blur', () => events.push(write(EVENT_WINDOW_FOCUS_LOST)));
        const moved = (event) => {
            const box = canvas.getBoundingClientRect();
            mouse.x = event.clientX - box.left;
            mouse.y = event.clientY - box.top;
            mouse.dx += event.movementX;
            mouse.dy += event.movementY;
            mouse.buttons = buttons(event.buttons);
        };
        // Moving is followed outside the canvas too, as SDL follows a drag out of the window.
        window.addEventListener('pointermove', (event) => {
            moved(event);
            events.push(write(EVENT_MOUSE_MOTION, (view, at) => {
                view.setUint32(at + 24, buttons(event.buttons), true);
                view.setFloat32(at + 28, mouse.x, true);
                view.setFloat32(at + 32, mouse.y, true);
                view.setFloat32(at + 36, event.movementX, true);
                view.setFloat32(at + 40, event.movementY, true);
            }));
        });
        /// SDL numbers the buttons left, middle, right; a DOM event, left, middle, right too, but
        /// from 0.
        const button = (down) => (event) => {
            moved(event);
            if (event.button > 2) return;
            events.push(write(down ? EVENT_MOUSE_BUTTON_DOWN : EVENT_MOUSE_BUTTON_UP, (view, at) => {
                view.setUint8(at + 24, event.button + 1);
                view.setUint8(at + 25, down ? 1 : 0);
                view.setUint8(at + 26, event.detail || 1);
                view.setFloat32(at + 28, mouse.x, true);
                view.setFloat32(at + 32, mouse.y, true);
            }));
        };
        window.addEventListener('pointerup', button(false));
        // Clicking keeps the keyboard where text is typed, the field, and else takes it.
        canvas.addEventListener('mousedown', (event) => event.preventDefault());
        canvas.addEventListener('pointerdown', (event) => {
            (typing && field ? field : canvas).focus({ preventScroll: true });
            button(true)(event);
        });
        canvas.addEventListener('pointerleave', (event) => {
            if (!event.buttons) events.push(write(EVENT_WINDOW_MOUSE_LEAVE));
        });
        // A notch of a wheel is 100 pixels, or 3 lines, as browsers have it; SDL gives notches,
        // down negative.
        canvas.addEventListener('wheel', (event) => {
            event.preventDefault();
            const notch = event.deltaMode === 0 ? 100 : event.deltaMode === 1 ? 3 : 1;
            events.push(write(EVENT_MOUSE_WHEEL, (view, at) => {
                view.setFloat32(at + 24, event.deltaX / notch, true);
                view.setFloat32(at + 28, -event.deltaY / notch, true);
                view.setFloat32(at + 36, mouse.x, true);
                view.setFloat32(at + 40, mouse.y, true);
            }));
        }, { passive: false });
        // Pasting is the one time a page can read the clipboard: what's pasted is kept for the
        // program to read, and not put into the field as well.
        window.addEventListener('paste', (event) => {
            const text = event.clipboardData?.getData('text/plain');
            if (text) clipboard = text;
            event.preventDefault();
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

        /// The next event, as an `SDL_Event` written at `event`.
        sdl_poll_event(event) {
            const next = events.shift();
            if (spoken) {
                som.free(spoken);
                spoken = 0;
            }
            if (!next) return 0;
            som.bytes(event, EVENT_BYTES).fill(0);
            next(som.view(), event);
            return 1;
        },

        /// What's typed, composed first by the browser's input method, comes from a field that's
        /// invisible and where the caret is, so its candidates are shown there. Focused until
        /// `sdl_stop_text_input`.
        sdl_start_text_input() {
            typing = true;
            if (!field) {
                field = document.createElement('textarea');
                Object.assign(field.style, {
                    position: 'fixed', left: '0', top: '0', width: '1px', height: '1em', margin: '0',
                    padding: '0', border: '0', outline: 'none', resize: 'none', opacity: '0',
                    pointerEvents: 'none', background: 'transparent', color: 'transparent',
                    caretColor: 'transparent', fontSize: '16px', overflow: 'hidden',
                });
                field.setAttribute('autocomplete', 'off');
                field.setAttribute('autocorrect', 'off');
                field.setAttribute('autocapitalize', 'off');
                field.setAttribute('spellcheck', 'false');
                field.setAttribute('aria-hidden', 'true');
                const say = (text) => {
                    if (!text) return;
                    const bytes = new TextEncoder().encode(text);
                    events.push((view, at) => {
                        view.setUint32(at, EVENT_TEXT_INPUT, true);
                        spoken = som.alloc(bytes.length + 1);
                        som.bytes(spoken, bytes.length + 1).fill(0).set(bytes);
                        view.setUint32(at + 20, spoken, true);
                    });
                };
                // Its keys are the canvas's: the program gets a Backspace, an arrow, a copy.
                field.addEventListener('keydown', keydown);
                field.addEventListener('keyup', keyup);
                field.addEventListener('input', (event) => {
                    if (event.isComposing) return;
                    const text = event.data ?? '';
                    // Told once: a browser that gave a composition's end gives its text again.
                    if (text && text === composed.text && performance.now() - composed.at < 100) {
                        composed.text = '';
                    } else if (event.inputType === 'insertText' || event.inputType === 'insertFromComposition'
                        || event.inputType === 'insertCompositionText') {
                        say(text);
                    }
                    field.value = '';
                });
                field.addEventListener('compositionend', (event) => {
                    composed = { text: event.data, at: performance.now() };
                    say(event.data);
                    field.value = '';
                });
                document.body.append(field);
            }
            field.style.display = 'block';
            field.focus({ preventScroll: true });
            return 1;
        },

        sdl_stop_text_input() {
            typing = false;
            if (field) {
                field.blur();
                field.style.display = 'none';
            }
            canvas.focus({ preventScroll: true });
            return 1;
        },

        /// Where text is being typed, in the canvas's points: the field goes there.
        sdl_set_text_input_area(_window, rect, _cursor) {
            if (!field) return 1;
            const view = som.view();
            const box = canvas.getBoundingClientRect();
            field.style.left = `${box.left + view.getInt32(rect, true)}px`;
            field.style.top = `${box.top + view.getInt32(rect + 4, true)}px`;
            field.style.width = `${Math.max(1, view.getInt32(rect + 8, true))}px`;
            field.style.height = `${Math.max(1, view.getInt32(rect + 12, true))}px`;
            return 1;
        },

        /// What the page has of the clipboard, as memory for `sdl_free` to give back.
        sdl_get_clipboard_text() {
            const bytes = new TextEncoder().encode(clipboard);
            const text = som.alloc(bytes.length + 1);
            // `alloc` is `malloc`: the zero byte C reads up to is written.
            som.bytes(text, bytes.length + 1).fill(0).set(bytes);
            return text;
        },

        /// Copies, which a page can do for a keypress it's seen; where it can't, the program still
        /// reads back what it put.
        sdl_set_clipboard_text(text) {
            clipboard = som.text(text);
            navigator.clipboard?.writeText(clipboard).catch(() => {});
            return 1;
        },

        sdl_free(memory) {
            if (memory) som.free(memory);
        },

        /// The pointer over the canvas.
        sdl_set_cursor_shape(shape) {
            canvas.style.cursor = CURSORS[shape] ?? 'default';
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
