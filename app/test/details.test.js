import test from 'node:test';
import assert from 'node:assert/strict';
import { once } from 'node:events';
import { createApp } from '../src/server.js';
import { classifyLinks } from '../src/links.js';
import { seededStore, testConfig } from './helpers.js';

const quiet = { info() {}, warn() {}, error() {} };

async function startServer(igdb, fetch) {
    const { store, alice } = seededStore();
    const app = createApp({ config: testConfig(), store, igdb, auth: { configured: false }, log: quiet, clock: () => new Date('2026-11-10T12:00:00Z'), fetch });
    const server = app.listen(0);
    await once(server, 'listening');
    const base = `http://127.0.0.1:${server.address().port}`;
    return { store, alice, server, get: (path, cookie) => fetch ? globalThis.fetch(base + path, { headers: cookie ? { cookie } : {} }) : globalThis.fetch(base + path, { headers: cookie ? { cookie } : {} }) };
}

test('links are sorted into stores, community and other by domain', () => {
    const links = classifyLinks([
        'https://store.steampowered.com/app/1', 'https://www.xbox.com/games/x', 'https://store.playstation.com/concept/2',
        'https://discord.gg/abc', 'https://x.com/game', 'https://en.wikipedia.org/wiki/Game', 'https://game.example/presskit',
        'https://game.example/', 'javascript:alert(1)', 'https://store.steampowered.com/app/1?dupe',
    ]);
    assert.deepEqual(links.map(link => [link.kind, link.group]), [
        ['steam', 'store'], ['xbox', 'store'], ['playstation', 'store'], ['discord', 'community'], ['twitter', 'community'],
        ['press', 'other'], ['website', 'other'],
    ]);
});

test('the game modal shows details from IGDB, cached for a day', async (t) => {
    let calls = 0;
    const igdb = {
        configured: true,
        gameDetails: async id => {
            calls++;
            return { summary: 'A <b>mech</b> survival game.', videos: [{ videoId: 'abcDEF12345', name: 'Release Date Trailer' }], images: ['sc9'], websites: ['https://store.steampowered.com/app/1', 'https://discord.gg/x'] };
        },
    };
    const ctx = await startServer(igdb);
    t.after(() => ctx.server.close());
    const response = await ctx.get('/games/1/detail');
    assert.equal(response.status, 200);
    const fragment = await response.text();
    assert.match(fragment, /<h2>Ova Magica<\/h2>/);
    assert.match(fragment, /A &lt;b&gt;mech&lt;\/b&gt; survival game\./, 'summary is escaped');
    assert.match(fragment, /class="media-poster" data-video="abcDEF12345"[^>]*><img src="\/yt\/abcDEF12345\.jpg"/, 'trailer first, preview via this server');
    assert.match(fragment, /data-media-full="https:\/\/images\.igdb\.com\/igdb\/image\/upload\/t_1080p\/sc9\.jpg"/);
    assert.match(fragment, /class="game-link link-steam" href="https:\/\/store\.steampowered\.com\/app\/1"[^>]*>Steam<\/a>/);
    assert.match(fragment, /class="game-link link-discord"/);
    assert.doesNotMatch(fragment, /youtube/, 'nothing from YouTube until play is clicked');
    await ctx.get('/games/1/detail');
    assert.equal(calls, 1, 'cached');
    assert.equal((await ctx.get('/games/999/detail')).status, 404);
    assert.equal((await ctx.get('/games/abc/detail')).status, 404);
});

test('the modal falls back to cached details when IGDB fails, and the page allows the player', async (t) => {
    const ctx = await startServer({ configured: true, gameDetails: async () => { throw new Error('IGDB down'); } });
    t.after(() => ctx.server.close());
    const empty = await (await ctx.get('/games/1/detail')).text();
    assert.match(empty, /Details are not available right now/);
    ctx.store.saveGameDetails(1, { summary: 'Cached summary', videos: [], images: [], websites: [] });
    assert.match(await (await ctx.get('/games/1/detail')).text(), /Cached summary/);
    const page = await ctx.get('/hot');
    assert.match(page.headers.get('content-security-policy'), /frame-src https:\/\/www\.youtube-nocookie\.com/);
    assert.match(await page.text(), /<dialog id="game-dialog"/);
});

test('video previews are proxied and cached, invalid ids refused', async (t) => {
    let fetched = 0;
    const fakeFetch = async url => {
        fetched++;
        assert.equal(url, 'https://i.ytimg.com/vi/abcDEF12345/hqdefault.jpg');
        return { ok: true, arrayBuffer: async () => new TextEncoder().encode('jpeg').buffer };
    };
    const ctx = await startServer({ configured: false }, fakeFetch);
    t.after(() => ctx.server.close());
    const first = await ctx.get('/yt/abcDEF12345.jpg');
    assert.equal(first.headers.get('content-type'), 'image/jpeg');
    assert.equal(await first.text(), 'jpeg');
    await ctx.get('/yt/abcDEF12345.jpg');
    assert.equal(fetched, 1);
    assert.equal((await ctx.get('/yt/..%2F..%2Fetc.jpg')).status, 404);
});
