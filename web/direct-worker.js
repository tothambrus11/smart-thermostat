// Runs the simulator compiled straight to WebAssembly (crates/wasm): the same
// firmware, emulator and simulator code that runs in the VM, without the VM.
// The page uses it where it cannot be cross-origin isolated, which QEMU needs.
//
// Message in: { args: string[] } once, then { line: string } per command.
// Messages out, as worker.js: { type: 'phase', text }, { type: 'stdout', text },
// { type: 'stderr', text }, { type: 'done', code }.

const encoder = new TextEncoder();
const decoder = new TextDecoder();
/** The module's exports (crates/wasm/src/lib.rs). */
let wasm = null;
const queued = [];

/** Copies `text` into the module's input buffer; returns its length in bytes. */
function write(text) {
    const bytes = encoder.encode(text);
    const at = wasm.input_buffer(bytes.length);
    new Uint8Array(wasm.memory.buffer, at, bytes.length).set(bytes);
    return bytes.length;
}

function flush() {
    const length = wasm.output_len();
    if (length === 0) return;
    const text = decoder.decode(new Uint8Array(wasm.memory.buffer, wasm.output_ptr(), length));
    wasm.output_clear();
    self.postMessage({ type: 'stdout', text });
}

let last = 0;
function tick() {
    const now = performance.now();
    wasm.advance(now - last);
    last = now;
    // Catch up with real time, without holding the worker for long.
    while (wasm.busy() && performance.now() - now < 12) wasm.advance(0);
    flush();
    if (!wasm.running()) {
        self.postMessage({ type: 'done', code: 0 });
        return;
    }
    setTimeout(tick, 4);
}

async function boot(args) {
    try {
        self.postMessage({ type: 'phase', text: 'Loading the firmware' });
        const response = await fetch(new URL('thermo.wasm', self.location.href));
        if (!response.ok) throw new Error(`HTTP ${response.status}`);
        const { instance } = await WebAssembly.instantiate(await response.arrayBuffer(), {});
        wasm = instance.exports;
    } catch (e) {
        self.postMessage({ type: 'stderr', text: `Could not load the firmware: ${e?.message ?? e}\n` });
        self.postMessage({ type: 'done', code: 1 });
        return;
    }
    self.postMessage({ type: 'phase', text: 'Running' });
    const ok = wasm.start(write(args.join(' ')));
    flush();
    if (!ok) {
        self.postMessage({ type: 'done', code: 2 });
        return;
    }
    for (const line of queued.splice(0)) wasm.command(write(line));
    last = performance.now();
    tick();
}

self.onmessage = ({ data }) => {
    if (data.args) {
        boot(data.args);
    } else if (typeof data.line === 'string') {
        if (wasm) {
            wasm.command(write(data.line));
            flush();
        } else {
            queued.push(data.line);
        }
    }
};
