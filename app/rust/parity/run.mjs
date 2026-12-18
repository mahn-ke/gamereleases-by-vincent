#!/usr/bin/env node
// Black-box parity harness: runs the JS app (app/main.js) and the Rust port against copies of the
// same fixture database and the same fake IGDB/OIDC/SMTP/YouTube upstreams, replays every HTTP
// scenario of scenarios.mjs against both and diffs status, relevant headers and bodies, then the
// final databases, the upstream requests and the mails sent.
//   node app/rust/parity/run.mjs [--impl js|rust|both] [--keep]
//   --dump DIR  write each side's normalized responses, DB dump, upstream calls and mails as JSON
//   --impl js   JS against JS (determinism self-check); default both (JS vs Rust)
//   RUST_BIN    Rust binary (default app/rust/target/release/gamereleases)
import { spawn } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, mkdtempSync, openSync, rmSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { DatabaseSync } from 'node:sqlite';
import { NOW_MS } from './catalog.mjs';
import { buildFixture, sessionId } from './fixture.mjs';
import { CLIENT, startFakes } from './fakes.mjs';
import { diffRecords, diffValues, dumpDatabase, parseMail, record, summarizeLog, tokenNormalizer } from './compare.mjs';
import { scenarios } from './scenarios.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const APP = path.resolve(HERE, '../..');
const ORIGIN = 'https://gamereleases.example.test';
const args = process.argv.slice(2);
const mode = args.includes('--impl') ? args[args.indexOf('--impl') + 1] : 'both';
const keep = args.includes('--keep');
// --dump DIR writes every normalized response, the DB dump, upstream log and mails per implementation
const dumpDir = args.includes('--dump') ? path.resolve(args[args.indexOf('--dump') + 1]) : null;
// --record DIR runs the JS app once and writes the goldens of app/rust/tests/golden.rs: the fixture,
// the fake upstreams' data, every step (requests with random values as placeholders, fake state
// changes, waits) and the normalized responses, database, upstream calls and mails
const recordDir = args.includes('--record') ? path.resolve(args[args.indexOf('--record') + 1]) : null;
if (recordDir) Object.assign(process.env, { PARITY_FIXED_SIGNATURE: '1', PARITY_FAKES_PORT: '18617' });
const impls = recordDir ? ['js'] : mode === 'js' ? ['js', 'js'] : mode === 'rust' ? ['rust', 'rust'] : ['js', 'rust'];
const RUST_BIN = process.env.RUST_BIN ?? path.join(APP, 'rust/target/release/gamereleases');
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

// node:http instead of fetch: fetch adds Cache-Control: no-cache to conditional requests and other headers
function rawRequest(port, method, path, headers, body) {
    return new Promise((resolve, reject) => {
        const req = http.request({ host: '127.0.0.1', port, method, path, headers: { ...headers, ...(body != null ? { 'content-length': Buffer.byteLength(body) } : {}) } }, res => {
            const chunks = [];
            res.on('data', chunk => chunks.push(chunk));
            res.on('end', () => {
                const map = new Headers();
                for (const [key, value] of Object.entries(res.headers)) for (const v of [].concat(value)) map.append(key, v);
                resolve({ status: res.statusCode, headers: map, body: Buffer.concat(chunks) });
            });
        });
        req.on('error', reject);
        if (body != null) req.write(body);
        req.end();
    });
}

const freePort = () => new Promise(resolve => {
    const server = net.createServer().listen(0, '127.0.0.1', () => {
        const { port } = server.address();
        server.close(() => resolve(port));
    });
});

function command(impl) {
    if (impl === 'js') return [process.execPath, [path.join(HERE, 'js-server.mjs')]];
    if (!existsSync(RUST_BIN)) throw new Error(`Rust binary not found: ${RUST_BIN} (cargo build --release, or set RUST_BIN)`);
    return [RUST_BIN, []];
}

async function runImpl(impl, index, ctx) {
    const { fakes, work, fixtureDir, known } = ctx;
    fakes.reset();
    const dataDir = path.join(work, `${index}-${impl}`);
    cpSync(fixtureDir, dataDir, { recursive: true });
    const port = await freePort();
    const env = {
        PATH: process.env.PATH, HOME: process.env.HOME, NODE_ENV: 'production',
        PORT: String(port), APP_BASE_URL: ORIGIN, DATA_DIR: dataDir,
        OAUTH_URL: fakes.issuer, OAUTH_NAME: 'TestSSO', OAUTH_CLIENT_ID: CLIENT.oidcId, OAUTH_CLIENT_SECRET: CLIENT.oidcSecret,
        TWITCH_CLIENT_ID: CLIENT.twitchId, TWITCH_CLIENT_SECRET: CLIENT.twitchSecret,
        SMTP_HOST: '127.0.0.1', SMTP_PORT: String(fakes.smtpPort), SMTP_SECURITY: 'off', SMTP_USERNAME: '', SMTP_PASSWORD: '',
        SMTP_FROM: 'Game Releases <releases@example.test>',
        DEFAULT_FOLLOWS: 'user002:bob, newbie-user:alice', DEFAULT_USER_LOCALE: 'de',
        GAMERELEASES_TEST_NOW_MS: String(NOW_MS),
        GAMERELEASES_TEST_IGDB_URL: `${fakes.base}/v4`,
        GAMERELEASES_TEST_TWITCH_TOKEN_URL: `${fakes.base}/oauth2/token`,
        GAMERELEASES_TEST_YOUTUBE_URL: fakes.base,
    };
    const [bin, argv] = command(impl);
    const logFile = path.join(work, `${index}-${impl}.log`);
    const child = spawn(bin, argv, { cwd: APP, env, stdio: ['ignore', openSync(logFile, 'w'), openSync(logFile, 'a')] });
    const exited = new Promise(resolve => child.on('exit', resolve));
    const base = `http://127.0.0.1:${port}`;
    for (let i = 0; ; i++) {
        try { if ((await fetch(`${base}/healthz`)).ok) break; } catch { /* starting */ }
        if (i > 200 || child.exitCode != null) throw new Error(`${impl} did not start; see ${logFile}`);
        await sleep(100);
    }

    const dbFile = path.join(dataDir, 'gamereleases.sqlite');
    const admin = { cookie: `gr_session=${sessionId('admin')}` };
    const idle = async () => {
        const status = await (await fetch(`${base}/api/admin/status`, { headers: admin })).json();
        const pop = await (await fetch(`${base}/api/popscore`, { headers: admin })).json();
        const db = new DatabaseSync(dbFile, { readOnly: true });
        const notified = db.prepare("select value from meta where key = 'last_notify_day'").get()?.value;
        db.close();
        return !status.sync.running && status.sync.lastResult && !status.events.running && status.events.lastSync && !pop.running && notified === '2026-11-10';
    };
    const settle = async () => {
        for (let i = 0, streak = 0; streak < 2; i++) {
            if (i > 600) throw new Error(`${impl} background work did not settle`);
            streak = (await idle()) ? streak + 1 : 0;
            await sleep(250);
        }
        // Mails are sent after last_notify_day is written only on failure paths; wait for the sink to be quiet
        for (let last = -1; last !== fakes.state.mails.length;) {
            last = fakes.state.mails.length;
            await sleep(600);
        }
    };
    await settle();

    const normalize = tokenNormalizer(known);
    const records = [];
    const steps = [];
    const sessions = new Map();
    // Fake state changes made by the scenarios become steps too
    const trackedFakes = {
        ...fakes,
        state: new Proxy(fakes.state, { set(target, key, value) { steps.push({ kind: 'fake', key, value }); target[key] = value; return true; } }),
        release() { steps.push({ kind: 'release' }); fakes.release(); },
    };
    const h = {
        impl, fakes: trackedFakes, base, tokens: ctx.tokens, salt: ctx.salt, sessions,
        async settle() { steps.push({ kind: 'settle' }); await settle(); },
        async sleep(ms) { steps.push({ kind: 'sleep', ms }); await sleep(ms); },
        async authorize(location) {
            steps.push({ kind: 'authorize' });
            const response = await fetch(location, { redirect: 'manual' });
            const callback = new URL(response.headers.get('location'));
            return callback.pathname + callback.search;
        },
        async popscoreIdle() {
            steps.push({ kind: 'popscore-idle' });
            for (let i = 0; i < 100; i++) {
                const status = await (await fetch(`${base}/api/popscore`, { headers: { cookie: `gr_session=${sessionId('admin')}` } })).json();
                if (!status.running) break;
                await sleep(100);
            }
        },
        async req(name, opts = {}) {
            const method = opts.method ?? (opts.json !== undefined || opts.form !== undefined || opts.body !== undefined ? 'POST' : 'GET');
            const headers = { ...(opts.headers ?? {}) };
            const cookie = opts.cookie ?? (opts.as ? `gr_session=${sessions.get(opts.as) ?? sessionId(opts.as)}` : null);
            if (cookie) headers.cookie = cookie;
            if (opts.origin) headers.origin = opts.origin === true ? ORIGIN : opts.origin;
            if (opts.accept) headers.accept = opts.accept;
            let body = opts.body;
            if (opts.json !== undefined) {
                headers['content-type'] = 'application/json';
                body = JSON.stringify(opts.json);
            } else if (opts.form !== undefined) {
                headers['content-type'] = 'application/x-www-form-urlencoded';
                body = typeof opts.form === 'string' ? opts.form : new URLSearchParams(opts.form).toString();
            }
            steps.push({ kind: 'req', name, method, path: opts.fromAuthorize ? '<callback>' : normalize.tokens(opts.path ?? '/'),
                headers: Object.fromEntries(Object.entries(headers).map(([k, v]) => [k, normalize.tokens(v)])), body: body == null ? null : normalize.tokens(body),
                compareBody: opts.compareBody !== false, isStatic: (opts.path ?? '').startsWith('/static/') });
            const response = await rawRequest(port, method, opts.path ?? '/', headers, body);
            const buffer = response.body;
            records.push(record(name, response, buffer, normalize, { compareBody: opts.compareBody !== false, isStatic: (opts.path ?? '').startsWith('/static/') }));
            const text = buffer.toString('utf8');
            const setCookie = response.headers.getSetCookie().find(c => c.startsWith('gr_session='));
            return { status: response.status, headers: response.headers, text, location: response.headers.get('location'),
                session: setCookie ? setCookie.slice('gr_session='.length).split(';')[0] : null, json: () => JSON.parse(text) };
        },
    };
    await scenarios(h);
    await settle();
    child.kill('SIGTERM');
    await Promise.race([exited, sleep(8000).then(() => child.kill('SIGKILL'))]);
    const dbNormalize = tokenNormalizer(known);
    return {
        records,
        steps,
        db: dumpDatabase(dbFile, known),
        upstream: summarizeLog(fakes.state.log),
        mails: fakes.state.mails.map(mail => parseMail(mail, dbNormalize)).sort((a, b) => a.to.join().localeCompare(b.to.join())),
    };
}

async function main() {
    const work = mkdtempSync(path.join(process.env.PARITY_TMP ?? tmpdir(), 'gr-parity-'));
    const fixtureDir = path.join(work, 'fixture');
    mkdirSync(fixtureDir);
    const { tokens, salt } = buildFixture(fixtureDir);
    const known = new Set([...Object.values(tokens), salt]);
    const fakes = await startFakes();
    const ctx = { fakes, work, fixtureDir, known, tokens, salt };
    let failures = 0;
    try {
        const results = [];
        for (const [index, impl] of impls.entries()) {
            const started = Date.now();
            results.push(await runImpl(impl, index, ctx));
            if (dumpDir) {
                mkdirSync(dumpDir, { recursive: true });
                writeFileSync(path.join(dumpDir, `${index}-${impl}.json`), JSON.stringify(results.at(-1), null, 1));
            }
            console.log(`ran ${impl}: ${results.at(-1).records.length} requests in ${((Date.now() - started) / 1000).toFixed(1)} s`);
        }
        if (recordDir) {
            const { writeGolden } = await import('./record.mjs');
            writeGolden(recordDir, { result: results[0], fixtureDir, tokens, salt, known });
            return;
        }
        const [a, b] = results;
        let same = 0;
        const total = Math.max(a.records.length, b.records.length);
        for (let i = 0; i < total; i++) {
            const left = a.records[i];
            const right = b.records[i];
            const diff = !left || !right ? 'missing on one side' : diffRecords(left, right);
            if (diff) {
                failures++;
                console.log(`FAIL ${left?.name ?? right?.name}\n${diff}`);
            } else {
                same++;
                console.log(`PASS ${left.name}`);
            }
        }
        console.log(`\nparity: ${same}/${total} scenarios identical (${impls[0]} vs ${impls[1]})`);
        const checks = [
            ['database', diffValues('database dump differs', a.db, b.db)],
            ['upstream (IGDB/Twitch/discovery set)', diffValues('background upstream calls differ', a.upstream.background, b.upstream.background)],
            ['upstream (popularity ids)', diffValues('popularity ids differ', a.upstream.popularityIds, b.upstream.popularityIds)],
            ['upstream (OIDC/YouTube in order)', diffValues('interactive upstream calls differ', a.upstream.interactive, b.upstream.interactive)],
            ['mails', diffValues('mails differ', a.mails, b.mails)],
        ];
        for (const [label, diff] of checks) {
            if (diff) failures++;
            console.log(`${diff ? 'FAIL' : 'PASS'} ${label}${label === 'mails' ? ` (${a.mails.length} vs ${b.mails.length})` : ''}${diff ? `\n${diff}` : ''}`);
        }
    } finally {
        await fakes.close();
        if (!keep) rmSync(work, { recursive: true, force: true });
        else console.log(`kept ${work}`);
    }
    process.exit(failures ? 1 : 0);
}

main().catch(error => {
    console.error(error);
    process.exit(2);
});
