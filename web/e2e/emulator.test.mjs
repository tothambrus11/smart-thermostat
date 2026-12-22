// End-to-end test of the browser emulator: boots the real VM in Chromium and
// drives the thermostat through the page, as a person would, with the mouse
// and the keyboard.
//
//   scripts/build-web.sh && (cd web && npm test)
//
// WEB_DIR overrides the directory served (default ../dist/web).

import { after, before, describe, test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';
import { serve } from '../../scripts/serve.mjs';

const here = fileURLToPath(new URL('.', import.meta.url));
const dir = process.env.WEB_DIR ?? fileURLToPath(new URL('../../dist/web', import.meta.url));
const shots = `${here}../test-results`;
const BOOT_MS = 180_000;

let server, browser, page;

const state = () => page.evaluate(() => ({ ...window.thermo.state }));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** Waits until `check()` holds, polling. */
async function until(what, check, timeout = 30_000) {
    const end = Date.now() + timeout;
    let last;
    while (Date.now() < end) {
        // A check that never answers must not hang the suite.
        let timer;
        const expired = new Promise((resolve) => { timer = setTimeout(resolve, end - Date.now(), null); });
        last = await Promise.race([check(), expired]);
        clearTimeout(timer);
        if (last) return last;
        await sleep(100);
    }
    throw new Error(`timed out waiting for ${what}; state ${JSON.stringify(await state())}`);
}

const shows = (text) => page.evaluate((t) => window.thermo.find(t), text);
const expectText = (text, timeout) => until(`"${text}" on the display`, () => shows(text), timeout);

/** Presses and releases a page button with the mouse, held for `ms`. */
async function press(selector, ms = 80) {
    const box = await page.locator(selector).boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    await sleep(ms);
    await page.mouse.up();
}

/** Turns the knob by single detents, slowly enough not to accelerate. */
async function turn(detents) {
    const id = detents > 0 ? '#cw' : '#ccw';
    for (let i = 0; i < Math.abs(detents); i++) {
        await page.click(id);
        await sleep(220);
    }
}

/** The first input to a dimmed display only wakes it: wake it first. */
async function wake() {
    if (await page.evaluate(() => window.thermo.contrast > 0)) return;
    await press('#mode');
    await until('the display to wake', () => page.evaluate(() => window.thermo.contrast > 0));
    await sleep(300);
}

before(async () => {
    server = await serve(dir, 0);
    browser = await chromium.launch();
    page = await browser.newPage({ viewport: { width: 1100, height: 820 } });
    page.on('pageerror', (e) => console.error('page error:', e.message));
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    await page.waitForFunction(() => window.thermo?.ready && window.thermo.frames > 0, null, { timeout: BOOT_MS });
    mkdirSync(shots, { recursive: true });
});

after(async () => {
    await browser?.close();
    server?.close();
});

describe('browser emulator', () => {
    test('boots to the home screen', async () => {
        assert.equal(await page.evaluate(() => crossOriginIsolated), true);
        await expectText('Normal');
        await expectText('Target 21.5');
        const s = await until('the sensor to read', async () => ((await state()).sensor === 'ok' ? state() : null));
        assert.equal(s.clock, 'ok');
        assert.equal(s.relay, '0');
        // The canvas shows lit pixels.
        const lit = await page.evaluate(() => {
            const c = document.getElementById('oled');
            const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data;
            let n = 0;
            for (let i = 0; i < d.length; i += 4) if (d[i + 2] > 128) n++;
            return n;
        });
        assert.ok(lit > 1000, `only ${lit} lit canvas pixels`);
        await page.screenshot({ path: `${shots}/home.png` });
    });

    test('the knob changes the target', async () => {
        await turn(3);
        await until('target 21.8', async () => (await state()).target === '21.8');
        await expectText('21.8');
        // The mouse wheel turns it too: down is anticlockwise.
        await page.locator('#knob').hover();
        for (let i = 0; i < 3; i++) {
            await page.mouse.wheel(0, 50);
            await sleep(220);
        }
        await until('target back to 21.5', async () => (await state()).target === '21.5');
    });

    test('a wheel notch is one detent, and dragging the ring turns one way', async () => {
        await wake();
        // Firefox reports lines (3 per notch), Chromium on Windows ~100 px.
        for (const [deltaY, deltaMode] of [[-3, 1], [-100, 0]]) {
            await page.evaluate(([deltaY, deltaMode]) => {
                document.getElementById('knob').dispatchEvent(
                    new WheelEvent('wheel', { deltaY, deltaMode, bubbles: true, cancelable: true }));
            }, [deltaY, deltaMode]);
            await sleep(220);
        }
        await until('target 21.7', async () => (await state()).target === '21.7');
        // A circle and a half clockwise around the knob's centre: 30 detents
        // of 18°, slowly enough not to accelerate.
        const box = await page.locator('#knob').boundingBox();
        const cx = box.x + box.width / 2;
        const cy = box.y + box.height / 2;
        const r = box.width / 2 - 4;
        const at = (deg) => [cx + r * Math.cos(deg * Math.PI / 180), cy + r * Math.sin(deg * Math.PI / 180)];
        await page.mouse.move(...at(0));
        await page.mouse.down();
        for (let deg = 6; deg <= 540 + 6; deg += 6) {
            await page.mouse.move(...at(deg));
            await sleep(deg % 18 === 6 ? 90 : 5);
        }
        await page.mouse.up();
        await until('target 24.7', async () => (await state()).target === '24.7', 10_000);
        await turn(-32);
        await until('target 21.5', async () => (await state()).target === '21.5');
    });

    test('MODE toggles night mode', async () => {
        await press('#mode');
        await expectText('Night mode on');
        await until('night', async () => (await state()).night === '1');
        await press('#mode');
        await expectText('Night mode off');
        await until('day', async () => (await state()).night === '0');
    });

    test('the menu opens, navigates and closes', async () => {
        await expectText('Normal', 10_000);
        await wake();
        await press('#select');
        await expectText('Schedule');
        await page.screenshot({ path: `${shots}/menu.png` });
        // Down to Information (Back, Schedule, Normal temp, Clock, Display,
        // Heating, Security, Language, Information) with the keyboard.
        for (let i = 0; i < 8; i++) {
            await page.keyboard.press('ArrowRight');
            await sleep(150);
        }
        // A key tap: the page sends the press and the release together.
        await page.keyboard.press('Enter');
        await expectText('Version');
        await page.screenshot({ path: `${shots}/info.png` });
        // Holding MODE goes home from anywhere.
        await press('#mode', 1200);
        await expectText('Target');
    });

    test('a cold room turns the heating on', async () => {
        await page.check('input[name=speed][value="10"]');
        await page.locator('#room').fill('17');
        await page.locator('#room').dispatchEvent('change');
        await until('the relay', async () => (await state()).relay === '1', 60_000);
        await until('the heat LED', () => page.evaluate(() => document.getElementById('relay-led').classList.contains('on')));
        await page.screenshot({ path: `${shots}/heating.png` });
    });

    test('an unplugged sensor stops the heating', async () => {
        await page.selectOption('#sensor', 'disconnected');
        await expectText('SENSOR ERROR', 60_000);
        await until('the relay off', async () => (await state()).relay === '0', 30_000);
        await page.selectOption('#sensor', 'ok');
        await until('the sensor back', async () => (await state()).sensor === 'ok', 60_000);
        await page.check('input[name=speed][value="1"]');
    });

    test('a power cut restarts the firmware and keeps the settings', async () => {
        await wake();
        const saves = Number((await state()).saves);
        await turn(2);
        const target = await until('target 21.7', async () => ((await state()).target === '21.7' ? '21.7' : null));
        // Wait for the save (5 s after the change).
        await until('a save', async () => Number((await state()).saves) > saves, 30_000);
        await page.click('#power');
        await until('the power off', async () => (await state()).power === '0', 10_000);
        assert.equal(await page.evaluate(() => window.thermo.lit), false);
        await until('the power back', async () => (await state()).power === '1', 30_000);
        await until('the display back', () => page.evaluate(() => window.thermo.lit), 30_000);
        await until('the saved target', async () => (await state()).target === target, 30_000);
        assert.deepEqual(await page.evaluate(() => window.thermo.errors), []);
    });
});
