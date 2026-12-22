// The emulator page: starts the engine's worker (the VM, or the direct
// WebAssembly build), draws the simulator's frames on
// the OLED canvas, and turns clicks, the wheel and keys into the simulator's
// commands (crates/sim/src/protocol.rs).

const $ = (id) => document.getElementById(id);
const WIDTH = 128;
const HEIGHT = 64;
const PIXEL = 4;
const STDIN_BYTES = 64 * 1024;

/** What the tests and the console can see. */
const debug = {
    ready: false,
    frames: 0,
    frame: null,
    lit: false,
    contrast: 0,
    state: {},
    errors: [],
    exitCode: null,
    send: (line) => send(line),
    /**
     * Resolves to whether the display shows `text` (the simulator's `find`,
     * which ignores surrounding spaces); rejects if no answer comes.
     */
    find: (text) => new Promise((resolve, reject) => {
        text = String(text).trim();
        if (!text) {
            resolve(false);
            return;
        }
        const waiter = { text, resolve };
        waiter.timer = setTimeout(() => {
            const i = findWaiters.indexOf(waiter);
            if (i >= 0) findWaiters.splice(i, 1);
            reject(new Error(`no answer to find ${text}`));
        }, FIND_TIMEOUT_MS);
        findWaiters.push(waiter);
        send(`find ${text}`);
    }),
};
const FIND_TIMEOUT_MS = 10_000;
const findWaiters = [];
window.thermo = debug;

// ---- Cross-origin isolation ------------------------------------------------

async function ensureIsolated() {
    try {
        if (self.crossOriginIsolated) {
            // A hard reload bypasses the service worker: allow one more reload then.
            sessionStorage.removeItem('coi-reload');
            return true;
        }
        // In a frame (an embedding site) the reload trick is not ours to
        // play, and service workers are often refused there.
        if (self !== top || !('serviceWorker' in navigator)) return false;
        // sw.js adds the headers; it takes effect for the next load.
        const reloaded = sessionStorage.getItem('coi-reload');
        // Where registration is quietly ignored, it never settles: give up.
        const ready = navigator.serviceWorker.register('sw.js').then(() => navigator.serviceWorker.ready);
        const refused = new Promise((_, reject) => setTimeout(() => reject(new Error('no service worker')), 3000));
        await Promise.race([ready, refused]);
        if (!reloaded) {
            sessionStorage.setItem('coi-reload', '1');
            location.reload();
            return new Promise(() => {});
        }
    } catch (e) {
        // Refused (a sandboxed frame, private mode, a policy): no isolation.
        debug.errors.push(`isolation: ${e.message}`);
    }
    return false;
}

// ---- The engine ------------------------------------------------------------
//
// 'vm': the simulator in Linux under QEMU (worker.js); needs a cross-origin
// isolated page. 'direct': the same Rust code compiled to WebAssembly
// (direct-worker.js), which runs anywhere, e.g. in a sandboxed frame that
// allows no service worker. Both speak the simulator's line protocol.

let engine = 'vm';
let worker = null;
let stdin = null;
let stdinState = null;
const pending = [];
let outBuffer = '';
const encoder = new TextEncoder();

function send(line) {
    if (engine === 'direct') {
        worker?.postMessage({ line });
        return;
    }
    pending.push(line + '\n');
    pump();
}

/** Hands queued input to the VM when it is waiting for some (vm/stdin.js). */
function pump() {
    if (!stdinState || pending.length === 0 || Atomics.load(stdinState, 0) !== 1) return;
    let bytes = encoder.encode(pending.join(''));
    pending.length = 0;
    if (bytes.length > STDIN_BYTES) {
        // Cannot happen with clicks, but never overrun the buffer.
        bytes = bytes.subarray(0, bytes.lastIndexOf(10, STDIN_BYTES - 1) + 1);
    }
    new Uint8Array(stdin, 8, bytes.length).set(bytes);
    Atomics.store(stdinState, 1, bytes.length);
    Atomics.store(stdinState, 0, 2);
    Atomics.notify(stdinState, 0);
}

function log(text) {
    const el = $('log');
    el.textContent = (el.textContent + text).slice(-20000);
}

function showOverlay(text, progress = null) {
    $('overlay').hidden = false;
    $('overlay-text').textContent = text;
    const bar = $('progress');
    bar.hidden = progress === null;
    if (progress !== null) bar.value = progress;
}

function start() {
    worker?.terminate();
    debug.ready = false;
    debug.exitCode = null;
    outBuffer = '';
    pending.length = 0;
    for (const w of findWaiters.splice(0)) {
        clearTimeout(w.timer);
        w.resolve(false);
    }
    const params = new URLSearchParams(location.search);
    const args = [];
    for (const name of ['start', 'speed', 'room', 'outside']) {
        if (params.has(name)) args.push(`--${name}`, params.get(name));
    }
    if (params.has('ds1307')) args.push('--ds1307');
    const loaded = new Map();
    if (engine === 'direct') {
        showOverlay('Loading the firmware…');
        worker = new Worker('direct-worker.js', { type: 'module' });
    } else {
        stdin = new SharedArrayBuffer(8 + STDIN_BYTES);
        stdinState = new Int32Array(stdin, 0, 2);
        showOverlay('Loading the VM…', 0);
        worker = new Worker('worker.js', { type: 'module' });
    }
    worker.onmessage = ({ data }) => {
        switch (data.type) {
            case 'loading': {
                loaded.set(data.label, [data.loaded, data.total]);
                let done = 0, total = 0;
                for (const [l, t] of loaded.values()) { done += l; total += t; }
                // The sizes are known only as files arrive; the VM is about 20 MB.
                showOverlay('Loading the VM…', total ? done / Math.max(total, 20e6) : 0);
                break;
            }
            case 'phase':
                if (!debug.ready) showOverlay(data.text === 'Running' ? 'Starting the thermostat…' : `${data.text}…`);
                log(`== ${data.text}\n`);
                break;
            case 'stdout':
                onOutput(data.text);
                break;
            case 'stderr':
                log(data.text);
                break;
            case 'kernel':
                log(data.text);
                break;
            case 'stdin':
                pump();
                break;
            case 'done':
                debug.exitCode = data.code;
                showOverlay(`The emulator stopped (exit code ${data.code}). Restart it below; the log has details.`);
                break;
        }
    };
    worker.onerror = (e) => {
        debug.errors.push(String(e.message));
        showOverlay(`The emulator failed: ${e.message}`);
    };
    worker.postMessage(engine === 'direct' ? { args } : { stdin, args });
}

function onOutput(text) {
    outBuffer += text;
    let nl;
    while ((nl = outBuffer.indexOf('\n')) >= 0) {
        const line = outBuffer.slice(0, nl);
        outBuffer = outBuffer.slice(nl + 1);
        onLine(line);
    }
}

function onLine(line) {
    const space = line.indexOf(' ');
    const kind = space < 0 ? line : line.slice(0, space);
    const rest = space < 0 ? '' : line.slice(space + 1);
    if (kind === 'FRAME') {
        const [lit, contrast, data] = rest.split(' ');
        const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
        if (bytes.length !== WIDTH * HEIGHT / 8) return;
        debug.frame = bytes;
        debug.lit = lit === '1';
        debug.contrast = Number(contrast);
        debug.frames++;
        draw();
    } else if (kind === 'STATE') {
        for (const pair of rest.split(' ')) {
            const eq = pair.indexOf('=');
            if (eq > 0) debug.state[pair.slice(0, eq)] = pair.slice(eq + 1);
        }
        showState();
    } else if (kind === 'READY') {
        debug.ready = true;
        $('overlay').hidden = true;
        log(`== ${line}\n`);
        applyEnvironment();
    } else if (kind === 'FIND') {
        const text = rest.slice(2);
        const i = findWaiters.findIndex((w) => w.text === text);
        if (i >= 0) {
            const waiter = findWaiters.splice(i, 1)[0];
            clearTimeout(waiter.timer);
            waiter.resolve(rest[0] === '1');
        }
    } else if (kind === 'ERROR') {
        debug.errors.push(rest);
        log(`${line}\n`);
    } else if (line) {
        log(`${line}\n`);
    }
}

// ---- Drawing ---------------------------------------------------------------

const canvas = $('oled');
const ctx = canvas.getContext('2d');

function draw() {
    ctx.fillStyle = '#050607';
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    if (!debug.frame || !debug.lit) return;
    // An OLED's brightness follows its contrast setting; keep the dimmest
    // still readable on a monitor.
    const level = 0.3 + 0.7 * (debug.contrast / 255);
    ctx.fillStyle = `rgba(191, 232, 255, ${level})`;
    const f = debug.frame;
    for (let page = 0; page < HEIGHT / 8; page++) {
        for (let x = 0; x < WIDTH; x++) {
            const byte = f[page * WIDTH + x];
            if (!byte) continue;
            for (let bit = 0; bit < 8; bit++) {
                if (byte & (1 << bit)) ctx.fillRect(x * PIXEL, (page * 8 + bit) * PIXEL, PIXEL - 0.6, PIXEL - 0.6);
            }
        }
    }
}

function showState() {
    const s = debug.state;
    $('r-time').textContent = s.time === 'none' ? 'not set' : (s.time ?? '–').replace('T', ' ');
    $('r-room').textContent = s.room ? `${Number(s.room).toFixed(2)} °C` : '–';
    $('r-target').textContent = s.target ? `${s.target} °C${s.night === '1' ? ' (night)' : ''}` : '–';
    $('r-radiator').textContent = s.radiator ? `${s.radiator} °C` : '–';
    $('r-relay').textContent = s.relay === '1' ? 'on (heating)' : 'off';
    $('r-sensor').textContent = s.sensor ?? '–';
    $('r-clock').textContent = s.clock ?? '–';
    $('r-saves').textContent = s.saves ?? '–';
    $('relay-led').classList.toggle('on', s.relay === '1');
}

// ---- Buttons and the knob --------------------------------------------------

function holdable(element, button) {
    let down = false;
    const press = (e) => {
        e.preventDefault();
        if (down) return;
        down = true;
        element.classList.add('down');
        // Keep the release even if the pointer leaves the button.
        if (e.pointerId !== undefined) element.setPointerCapture(e.pointerId);
        send(`down ${button}`);
    };
    const release = () => {
        if (!down) return;
        down = false;
        element.classList.remove('down');
        send(`up ${button}`);
    };
    element.addEventListener('pointerdown', press);
    element.addEventListener('pointerup', release);
    element.addEventListener('pointercancel', release);
    element.addEventListener('lostpointercapture', release);
    return { press: () => press({ preventDefault() {} }), release };
}

const mode = holdable($('mode'), 'mode');
const select = holdable($('select'), 'select');

let knobAngle = 0;
let lastDetent = 0;
/** One detent; the gap since the last tells the firmware how fast the knob spins. */
function turn(direction) {
    const now = performance.now();
    // The simulator takes at least 10 ms a detent, as fast as a hand turns.
    const gap = Math.round(Math.min(Math.max(now - lastDetent, 10), 200));
    lastDetent = now;
    knobAngle += direction * 18;
    $('knob-ring').style.transform = `rotate(${knobAngle}deg)`;
    send(`rotate ${direction} ${gap}`);
}

$('cw').addEventListener('click', () => turn(1));
$('ccw').addEventListener('click', () => turn(-1));

let wheel = 0;
$('knob').addEventListener('wheel', (e) => {
    e.preventDefault();
    // A mouse wheel notch is one detent, whatever distance the browser
    // reports for it (lines, pages, or 50-120 pixels); trackpads send many
    // small pixel deltas, which add up.
    if (e.deltaMode !== 0) {
        wheel = 0;
        if (e.deltaY) turn(-Math.sign(e.deltaY));
        return;
    }
    wheel += e.deltaY / 50;
    if (Math.abs(wheel) >= 1) {
        const dir = Math.sign(wheel);
        turn(-dir);
        wheel = Math.abs(e.deltaY) >= 50 ? 0 : wheel - dir;
    }
}, { passive: false });

// Dragging the ring: every 18° of the pointer around the centre is a detent.
let dragAngle = null;
/** The same angle in [-180, 180). */
const wrapAngle = (a) => ((((a + 180) % 360) + 360) % 360) - 180;
const ring = $('knob-ring');
const angleOf = (e) => {
    const r = $('knob').getBoundingClientRect();
    return Math.atan2(e.clientY - (r.top + r.height / 2), e.clientX - (r.left + r.width / 2)) * 180 / Math.PI;
};
ring.addEventListener('pointerdown', (e) => {
    dragAngle = angleOf(e);
    ring.setPointerCapture(e.pointerId);
});
ring.addEventListener('pointermove', (e) => {
    if (dragAngle === null) return;
    let delta = wrapAngle(angleOf(e) - dragAngle);
    while (Math.abs(delta) >= 18) {
        const dir = Math.sign(delta);
        turn(dir);
        delta -= dir * 18;
        dragAngle = wrapAngle(dragAngle + dir * 18);
    }
});
const endDrag = () => { dragAngle = null; };
ring.addEventListener('pointerup', endDrag);
ring.addEventListener('pointercancel', endDrag);

window.addEventListener('keydown', (e) => {
    if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement) return;
    if (e.key === 'ArrowRight' || e.key === 'ArrowUp') turn(1);
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') turn(-1);
    else if (e.repeat) return;
    else if (e.key === 'Enter' || e.key === ' ') select.press();
    else if (e.key === 'm' || e.key === 'M' || e.key === 'Escape') mode.press();
    else return;
    e.preventDefault();
});
window.addEventListener('keyup', (e) => {
    if (e.key === 'Enter' || e.key === ' ') select.release();
    else if (e.key === 'm' || e.key === 'M' || e.key === 'Escape') mode.release();
});
window.addEventListener('blur', () => {
    select.release();
    mode.release();
});

// ---- The room and faults ---------------------------------------------------

function bindRange(id, unit, command) {
    const input = $(id);
    const output = $(`${id}-out`);
    const update = () => {
        output.textContent = `${Number(input.value).toFixed(1)} ${unit}`;
    };
    input.addEventListener('input', update);
    input.addEventListener('change', () => send(`${command} ${input.value}`));
    update();
}
bindRange('room', '°C', 'room');
bindRange('outside', '°C', 'outside');

for (const radio of document.querySelectorAll('input[name=speed]')) {
    radio.addEventListener('change', () => {
        send(`speed ${radio.value}`);
        // Give the arrow keys back to the knob.
        radio.blur();
    });
}
$('sensor').addEventListener('change', (e) => send(`sensor ${e.target.value}`));
$('clock-off').addEventListener('change', (e) => send(`clock ${e.target.checked ? 'disconnected' : 'ok'}`));
$('display-off').addEventListener('change', (e) => send(`display ${e.target.checked ? 'disconnected' : 'ok'}`));
$('flash-off').addEventListener('change', (e) => send(`flash ${e.target.checked ? 'broken' : 'ok'}`));
$('clock-lose').addEventListener('click', () => send('clock lose'));
$('power').addEventListener('click', () => send('power 3000'));
$('restart').addEventListener('click', () => {
    for (const el of ['clock-off', 'display-off', 'flash-off']) $(el).checked = false;
    $('sensor').value = 'ok';
    start();
});

/** After a restart the simulator starts from its defaults: send the page's settings again. */
function applyEnvironment() {
    const speed = document.querySelector('input[name=speed]:checked').value;
    if (speed !== '1') send(`speed ${speed}`);
    const outside = $('outside').value;
    if (outside !== '5') send(`outside ${outside}`);
}

// ---- Start -----------------------------------------------------------------

draw();
// #direct asks for the WebAssembly build even where the VM could run.
engine = location.hash !== '#direct' && (await ensureIsolated()) ? 'vm' : 'direct';
debug.engine = engine;
document.body.dataset.engine = engine;
start();
