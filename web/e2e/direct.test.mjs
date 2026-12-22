// Where the page cannot be cross-origin isolated (no headers, and service
// workers refused, as in a sandboxed frame), it runs the simulator compiled
// to WebAssembly instead of the VM. Same protocol, same firmware.

import { after, before, test } from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';
import { serve } from '../../scripts/serve.mjs';

const dir = process.env.WEB_DIR ?? fileURLToPath(new URL('../../dist/web', import.meta.url));
const shots = fileURLToPath(new URL('../test-results', import.meta.url));
let server, browser, context, page;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const state = () => page.evaluate(() => ({ ...window.thermo.state }));

async function until(what, check, timeout = 15_000) {
    const end = Date.now() + timeout;
    while (Date.now() < end) {
        const value = await check();
        if (value) return value;
        await sleep(100);
    }
    throw new Error(`timed out waiting for ${what}; state ${JSON.stringify(await state())}`);
}

before(async () => {
    server = await serve(dir, 0, { isolate: false });
    browser = await chromium.launch();
    context = await browser.newContext({ serviceWorkers: 'block', viewport: { width: 1100, height: 820 } });
    page = await context.newPage();
    page.on('pageerror', (e) => console.error('page error:', e.message));
    // The VM's files must not be needed: fail any request for them.
    await page.route(/\/(vm\/|thermo-sim$|worker\.js$)/, (route) => route.abort());
});

after(async () => {
    await browser?.close();
    server?.close();
});

test('runs the WebAssembly build where the VM cannot run', async () => {
    const started = Date.now();
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    await page.waitForFunction(() => window.thermo?.ready && window.thermo.frames > 0, null, { timeout: 15_000 });
    assert.ok(Date.now() - started < 10_000, 'boots in seconds');
    assert.equal(await page.evaluate(() => window.thermo.engine), 'direct');
    assert.equal(await page.evaluate(() => crossOriginIsolated), false);
    assert.equal(await page.evaluate(() => window.thermo.find('Target 21.5')), true);
    await until('a reading', async () => (await state()).sensor === 'ok');

    // The knob and MODE work as with the VM.
    await page.click('#cw');
    await until('target 21.6', async () => (await state()).target === '21.6');
    await sleep(300);
    const box = await page.locator('#mode').boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    await sleep(80);
    await page.mouse.up();
    await until('night', async () => (await state()).night === '1');
    assert.ok(await page.locator('.direct-only').first().isVisible());
    assert.ok(!(await page.locator('.vm-only').first().isVisible()));
    await page.screenshot({ path: `${shots}/direct.png` });

    // A power cut reboots the firmware, which keeps its saved settings.
    await until('a save', async () => Number((await state()).saves) > 0, 15_000);
    await page.click('#power');
    await until('the power cut', async () => (await state()).power === '0');
    await until('the reboot', async () => {
        const s = await state();
        // The firmware's save counter starts again at boot.
        return s.power === '1' && s.saves === '0' && s.sensor === 'ok';
    }, 15_000);
    // Night mode was saved, so it is still on.
    assert.equal((await state()).night, '1');

    // Switch the language to Hungarian with the keyboard: menu, down to
    // Language (Back, Schedule, Normal temp, Clock, Display, Heating,
    // Security, Language), edit, one step, confirm.
    const key = async (name) => {
        await page.keyboard.press(name);
        await sleep(150);
    };
    await key('Enter');
    await until('the menu', () => page.evaluate(() => window.thermo.find('Schedule')));
    for (let i = 0; i < 7; i++) await key('ArrowRight');
    await key('Enter');
    await key('ArrowRight');
    await key('Enter');
    await until('Hungarian', () => page.evaluate(() => window.thermo.find('Menü')));
    assert.equal(await page.evaluate(() => window.thermo.find('Magyar')), true);
    await page.screenshot({ path: `${shots}/direct-hu.png` });
    await key('Escape');
    await until('the Hungarian home screen', () => page.evaluate(() => window.thermo.find('Cél 18.0°')));
    assert.deepEqual(await page.evaluate(() => window.thermo.errors.filter((e) => !e.startsWith('isolation'))), []);
});
