// GitHub Pages sends no COOP/COEP headers: the page must make itself
// cross-origin isolated with its service worker (web/sw.js) and still run.

import { after, before, test } from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';
import { serve } from '../../scripts/serve.mjs';

const dir = process.env.WEB_DIR ?? fileURLToPath(new URL('../../dist/web', import.meta.url));
let server, browser;

before(async () => {
    server = await serve(dir, 0, { isolate: false });
    browser = await chromium.launch();
});

after(async () => {
    await browser?.close();
    server?.close();
});

test('the service worker isolates the page and the emulator runs', async () => {
    const page = await browser.newPage();
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    await page.waitForFunction(() => window.thermo?.ready && window.thermo.frames > 0, null, { timeout: 180_000 });
    assert.equal(await page.evaluate(() => crossOriginIsolated), true);
    assert.equal(await page.evaluate(() => navigator.serviceWorker.controller !== null), true);
    assert.equal(await page.evaluate(() => window.thermo.find('Target')), true);
});
