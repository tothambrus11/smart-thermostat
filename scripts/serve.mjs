// A static file server for the browser emulator, with the headers that make
// the page cross-origin isolated (SharedArrayBuffer needs it).
//
//   node scripts/serve.mjs [dir=dist/web] [port=8080]
//
// GitHub Pages cannot send these headers; there web/sw.js adds them instead.
// NO_ISOLATION=1 (or serve(dir, port, { isolate: false })) leaves them out,
// to try that path.

import { createServer } from 'node:http';
import { createReadStream, statSync } from 'node:fs';
import { extname, join, normalize, resolve, sep } from 'node:path';
import { pathToFileURL } from 'node:url';

const root = resolve(process.argv[2] ?? 'dist/web');
const port = Number(process.argv[3] ?? process.env.PORT ?? 8080);

const TYPES = {
    '.html': 'text/html; charset=utf-8',
    '.js': 'text/javascript; charset=utf-8',
    '.mjs': 'text/javascript; charset=utf-8',
    '.css': 'text/css; charset=utf-8',
    '.json': 'application/json',
    '.wasm': 'application/wasm',
    '.svg': 'image/svg+xml',
    '.png': 'image/png',
    '.txt': 'text/plain; charset=utf-8',
    '.md': 'text/plain; charset=utf-8',
};

export function serve(dir = root, listenPort = port, { isolate = !process.env.NO_ISOLATION } = {}) {
    dir = resolve(dir);
    const server = createServer((req, res) => {
        let path;
        try {
            path = decodeURIComponent(new URL(req.url, 'http://x').pathname);
        } catch {
            res.writeHead(400, { 'Content-Type': 'text/plain' }).end('Bad request');
            return;
        }
        let file = normalize(join(dir, path));
        if (file !== dir && !file.startsWith(dir + sep)) {
            res.writeHead(403).end();
            return;
        }
        let stat;
        try {
            stat = statSync(file);
            if (stat.isDirectory()) {
                file = join(file, 'index.html');
                stat = statSync(file);
            }
        } catch {
            res.writeHead(404, { 'Content-Type': 'text/plain' }).end('Not found');
            return;
        }
        const headers = {
            'Content-Type': TYPES[extname(file)] ?? 'application/octet-stream',
            'Content-Length': stat.size,
            'Cache-Control': 'no-cache',
        };
        if (isolate) {
            headers['Cross-Origin-Opener-Policy'] = 'same-origin';
            headers['Cross-Origin-Embedder-Policy'] = 'require-corp';
            headers['Cross-Origin-Resource-Policy'] = 'same-origin';
        }
        res.writeHead(200, headers);
        if (req.method === 'HEAD') res.end();
        else createReadStream(file).pipe(res);
    });
    return new Promise((ok) => server.listen(listenPort, '127.0.0.1', () => ok(server)));
}

// Run as a program, not imported by the tests (a file URL, so that Windows
// paths compare too).
if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
    const server = await serve();
    console.log(`Serving ${root} on http://127.0.0.1:${server.address().port}/`);
}
