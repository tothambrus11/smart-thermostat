// Boots the Linux VM and runs the thermostat simulator in it. One worker per
// run: the VM cannot be shut down cleanly, so the page terminates this worker
// to stop it (vm/run-linux.js).
//
// Message in: { stdin: SharedArrayBuffer, args: string[] }.
// Messages out: runLinux's own (loading, phase, stdout, stderr, stdin,
// kernel, mark), then { type: 'done', code }.

import { runLinux } from './vm/run-linux.js';

self.onmessage = async ({ data }) => {
    const post = (msg) => self.postMessage(msg);
    let program;
    try {
        const response = await fetch(new URL('thermo-sim', self.location.href));
        if (!response.ok) throw new Error(`HTTP ${response.status}`);
        program = new Uint8Array(await response.arrayBuffer());
    } catch (e) {
        post({ type: 'stderr', text: `Could not load the simulator: ${e?.message ?? e}\n` });
        post({ type: 'done', code: 1 });
        return;
    }
    const code = await runLinux({
        arch: 'x86_64',
        program,
        args: data.args,
        stdin: data.stdin,
        options: { emulation: 'system', cpus: 1 },
        post,
        // The directory holding vm/x86_64/ (scripts/fetch-vm.sh).
        base: new URL('./', self.location.href),
    });
    post({ type: 'done', code });
};
