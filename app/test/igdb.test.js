import test from 'node:test';
import assert from 'node:assert/strict';
import { IgdbClient, coverUrl, mapGame, releaseDay } from '../src/igdb.js';

const NOV14 = Date.UTC(2026, 10, 14) / 1000;
const NOV20 = Date.UTC(2026, 10, 20) / 1000;

test('mapGame keeps dated releases with readable platform names and skips TBD', () => {
    const game = mapGame({
        id: 1, name: 'Example Quest', slug: 'example-quest', url: 'https://www.igdb.com/games/example-quest', hypes: 12,
        cover: { image_id: 'co1' }, screenshots: [{ image_id: 'sc1' }], videos: [{ video_id: 'abc' }],
        release_dates: [
            { date: NOV14, date_format: 0, platform: { name: 'PlayStation 5', abbreviation: 'PS5' } },
            { date: NOV14, date_format: 0, platform: { name: 'Xbox Series X|S', abbreviation: 'Series X|S' } },
            { date: NOV14 + 3600, date_format: 0, platform: { name: 'PlayStation 5' } }, // duplicate region
            { date: NOV20, category: 0, platform: { name: 'PC (Microsoft Windows)', abbreviation: 'PC' } },
            { date: NOV20, human: 'Nov 20, 2026', platform: { name: 'Nintendo Switch 2' } },
            { date: NOV20, date_format: 2, human: '2026', platform: { name: 'Nintendo Switch' } },
            { date: NOV20, human: 'Q4 2026', platform: { name: 'Android' } },
            { date: NOV20, date_format: 0, platform: 34 },
            { human: 'TBD', platform: { name: 'iOS' } },
        ],
    });
    assert.deepEqual(game.releases, [
        { day: '2026-11-14', platform: 'PlayStation 5', precision: 'day' },
        { day: '2026-11-14', platform: 'Xbox Series X', precision: 'day' },
        { day: '2026-11-20', platform: 'PC', precision: 'day' },
        { day: '2026-11-20', platform: 'Switch 2', precision: 'day' },
        { day: '2026-12-31', platform: 'Switch', precision: 'year' },
        { day: '2026-12-31', platform: 'Android', precision: 'quarter' },
    ]);
    assert.equal(game.coverImageId, 'co1');
    assert.equal(game.artImageId, 'sc1');
    assert.equal(game.videoId, 'abc');
    assert.equal(game.hypes, 12);
    assert.equal(coverUrl('co1'), 'https://images.igdb.com/igdb/image/upload/t_cover_big/co1.jpg');
    assert.equal(coverUrl(null), null);
});

function fakeFetch(handler) {
    const calls = [];
    const fn = async (url, options = {}) => {
        calls.push({ url: String(url), options });
        const { status = 200, body } = handler(String(url), options, calls) ?? {};
        return { ok: status < 400, status, json: async () => body, text: async () => JSON.stringify(body) };
    };
    fn.calls = calls;
    return fn;
}

test('IgdbClient authenticates once, paginates and sends Apicalypse queries', async () => {
    const pages = [Array.from({ length: 500 }, (_, i) => ({ id: i + 1, name: `Game ${i + 1}` })), [{ id: 501, name: 'Last' }]];
    const fetch = fakeFetch((url) => {
        if (url.startsWith('https://id.twitch.tv')) return { body: { access_token: 'tok', expires_in: 3600 } };
        if (url.endsWith('/games/count')) return { body: { count: 501 } };
        return { body: pages.shift() };
    });
    const client = new IgdbClient({ clientId: 'cid', clientSecret: 'secret', fetch, sleep: async () => {} });
    const progress = [];
    const games = await client.gamesReleasingBetween(100, 200, p => progress.push(p));
    assert.equal(games.length, 501);
    assert.deepEqual(progress, [{ fetched: 0, total: 501 }, { fetched: 500, total: 501 }, { fetched: 501, total: 501 }]);
    const countCall = fetch.calls.find(c => c.url === 'https://api.igdb.com/v4/games/count');
    assert.match(countCall.options.body, /^where release_dates\.date >= 100 & release_dates\.date < 200;$/);
    const tokenCalls = fetch.calls.filter(c => c.url.startsWith('https://id.twitch.tv'));
    assert.equal(tokenCalls.length, 1);
    assert.match(tokenCalls[0].url, /grant_type=client_credentials/);
    const apiCalls = fetch.calls.filter(c => c.url === 'https://api.igdb.com/v4/games');
    assert.equal(apiCalls.length, 2);
    assert.equal(apiCalls[0].options.headers['Client-ID'], 'cid');
    assert.equal(apiCalls[0].options.headers.Authorization, 'Bearer tok');
    assert.match(apiCalls[0].options.body, /where release_dates\.date >= 100 & release_dates\.date < 200;/);
    assert.match(apiCalls[1].options.body, /offset 500;/);
});

test('IgdbClient refreshes an expired token once on 401', async () => {
    let tokens = 0;
    let apiCalls = 0;
    const fetch = fakeFetch((url) => {
        if (url.startsWith('https://id.twitch.tv')) return { body: { access_token: `tok${++tokens}`, expires_in: 3600 } };
        apiCalls++;
        return apiCalls === 1 ? { status: 401, body: {} } : { body: [{ id: 7, name: 'Seven' }] };
    });
    const client = new IgdbClient({ clientId: 'cid', clientSecret: 'secret', fetch, sleep: async () => {} });
    const games = await client.gamesByIds([7]);
    assert.equal(games[0].name, 'Seven');
    assert.equal(tokens, 2);
});

test('IgdbClient search neutralises quotes and reports errors', async () => {
    const fetch = fakeFetch((url, options) => {
        if (url.startsWith('https://id.twitch.tv')) return { body: { access_token: 'tok', expires_in: 3600 } };
        assert.match(options.body, /^search "a  b"; fields /);
        return { status: 400, body: { message: 'bad' } };
    });
    const client = new IgdbClient({ clientId: 'cid', clientSecret: 'secret', fetch, sleep: async () => {} });
    await assert.rejects(client.search('a"\\b'), /IGDB games failed with HTTP 400/);
    assert.equal(new IgdbClient({}).configured, false);
});

test('popularity fetch batches and paginates both primitives, preserving successful zeros', async () => {
    const ids = Array.from({ length: 501 }, (_, i) => i + 1);
    let page = 0;
    const fetch = fakeFetch(url => {
        if (url.startsWith('https://id.twitch.tv')) return { body: { access_token: 'tok', expires_in: 3600 } };
        page++;
        if (page === 1) return { body: ids.slice(0, 500).map(game_id => ({ game_id, popularity_type: 1, value: .4 })) };
        if (page === 2) return { body: [{ game_id: 1, popularity_type: 2, value: .8 }] };
        return { body: [] };
    });
    const client = new IgdbClient({ clientId: 'cid', clientSecret: 'secret', fetch, sleep: async () => {} });
    const scores = await client.popularityByIds(ids);
    assert.equal(page, 3);
    assert.deepEqual(scores[0], { id: 1, visits: .4, wantToPlay: .8 });
    assert.deepEqual(scores.at(-1), { id: 501, visits: 0, wantToPlay: 0 });
    const requests = fetch.calls.filter(c => c.url.endsWith('popularity_primitives'));
    assert.match(requests[0].options.body, /popularity_type = \(1,2\)/);
    assert.match(requests[1].options.body, /offset 500/);
    assert.match(requests[2].options.body, /game_id = \(501\)/);
});

test('popularity rejects malformed values and aborts without another API request', async () => {
    const fetch = fakeFetch(url => url.startsWith('https://id.twitch.tv')
        ? { body: { access_token: 'tok', expires_in: 3600 } }
        : { body: [{ game_id: 1, popularity_type: 2, value: 'bad' }] });
    const client = new IgdbClient({ clientId: 'cid', clientSecret: 'secret', fetch, sleep: async () => {} });
    await assert.rejects(client.popularityByIds([1]), /Invalid IGDB popularity primitive/);
    const controller = new AbortController();
    controller.abort();
    const before = fetch.calls.length;
    await assert.rejects(client.popularityByIds([1], controller.signal), { name: 'AbortError' });
    assert.equal(fetch.calls.length, before);
});

test('overlapping IGDB requests share rate-limit admission and canceled waits do not poison it', async () => {
    const times = [];
    const fetch = fakeFetch(url => {
        if (url.startsWith('https://id.twitch.tv')) return { body: { access_token: 'tok', expires_in: 3600 } };
        times.push(Date.now());
        return { body: [] };
    });
    const client = new IgdbClient({ clientId: 'cid', clientSecret: 'secret', fetch });
    await client.accessToken();
    await Promise.all([client.query('games', ''), client.query('popularity_primitives', ''), client.query('games', '')]);
    assert.ok(times[1] - times[0] >= 290);
    assert.ok(times[2] - times[1] >= 290);
    const controller = new AbortController();
    const canceled = client.query('games', '', false, controller.signal);
    controller.abort();
    await assert.rejects(canceled, { name: 'AbortError' });
    await client.query('games', '');
    assert.equal(times.length, 4);
});

test('tentative dates anchor to the last day of their period', () => {
    const at = (human, extra = {}) => releaseDay({ human, date: NOV20, ...extra });
    assert.deepEqual(at('Nov 2026', { date_format: 1 }), { day: '2026-11-30', precision: 'month' });
    assert.deepEqual(at('Feb 2028'), { day: '2028-02-29', precision: 'month' });
    assert.deepEqual(at('Q1 2027', { category: 3 }), { day: '2027-03-31', precision: 'quarter' });
    assert.deepEqual(at('Q2 2027'), { day: '2027-06-30', precision: 'quarter' });
    assert.deepEqual(at('Q3 2027'), { day: '2027-09-30', precision: 'quarter' });
    assert.deepEqual(at('Q4 2026', { date_format: 6 }), { day: '2026-12-31', precision: 'quarter' });
    assert.deepEqual(at('2027', { date_format: 2 }), { day: '2027-12-31', precision: 'year' });
    assert.deepEqual(at('Nov 14, 2026', { date: NOV14 }), { day: '2026-11-14', precision: 'day' });
    // Numeric fallback when the human text is missing
    assert.deepEqual(releaseDay({ date_format: 1, y: 2027, m: 3, date: NOV20 }), { day: '2027-03-31', precision: 'month' });
    assert.deepEqual(releaseDay({ date_format: 5, y: 2027 }), { day: '2027-09-30', precision: 'quarter' });
    assert.deepEqual(releaseDay({ date_format: 2, date: NOV20 }), { day: '2026-12-31', precision: 'year' });
    // TBD and contradictory or unknown values are skipped
    assert.equal(at('TBD', { date_format: 7 }), null);
    assert.equal(at('TBD'), null);
    assert.equal(releaseDay({ date_format: 0 }), null);
    assert.equal(at('Foo 2026'), null);
});
