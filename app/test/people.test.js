import test from 'node:test';
import assert from 'node:assert/strict';
import { once } from 'node:events';
import { createApp, googleCalendarUrl } from '../src/server.js';
import { parseDefaultFollows } from '../src/config.js';
import { seededStore, testConfig } from './helpers.js';

const quiet = { info() {}, warn() {}, error() {} };
const ORIGIN = 'https://gamereleases.example.test';

test('DEFAULT_FOLLOWS parses follower:followee pairs', () => {
    assert.deepEqual(parseDefaultFollows(' Daniel:vimaster , a:b'), [['daniel', 'vimaster'], ['a', 'b']]);
    assert.deepEqual(parseDefaultFollows(''), []);
    assert.throws(() => parseDefaultFollows('daniel'), /follower:followee/);
});

test('default follows apply once both users exist, in either login order, and only once', () => {
    const { store } = seededStore();
    const pairs = [['daniel', 'vimaster']];
    assert.equal(store.applyDefaultFollows(pairs), 0, 'neither exists');

    // The followee signs in first: still nothing to do
    const target = store.upsertUser({ sub: 'sub-v', username: 'vimaster' });
    assert.equal(store.applyDefaultFollows(pairs), 0);

    // The follower's first login applies it
    const follower = store.upsertUser({ sub: 'sub-d', username: 'daniel' });
    assert.equal(store.applyDefaultFollows(pairs), 1);
    assert.deepEqual(store.following(follower.id).map(u => u.username), ['vimaster']);

    // An unfollow sticks across later logins and restarts
    store.setFollow(follower.id, target.id, false);
    assert.equal(store.applyDefaultFollows(pairs), 0);
    assert.deepEqual(store.following(follower.id), []);
});

test('default follows also apply when the follower signed in before the followee', () => {
    const { store } = seededStore();
    const pairs = [['daniel', 'vimaster']];
    const follower = store.upsertUser({ sub: 'sub-d', username: 'daniel' });
    assert.equal(store.applyDefaultFollows(pairs), 0);
    store.upsertUser({ sub: 'sub-v', username: 'vimaster' });
    assert.equal(store.applyDefaultFollows(pairs), 1);
    assert.deepEqual(store.following(follower.id).map(u => u.username), ['vimaster']);
});

test('Google Calendar subscribes to the webcal form of the feed', () => {
    assert.equal(googleCalendarUrl('https://x.test/alice/tok.ics'), 'https://calendar.google.com/calendar/r?cid=webcal%3A%2F%2Fx.test%2Falice%2Ftok.ics');
});

async function startServer() {
    const { store, alice, bob } = seededStore();
    store.setMeta('last_sync', new Date().toISOString());
    const app = createApp({ config: testConfig(), store, igdb: { configured: false }, auth: { configured: false }, log: quiet });
    const server = app.listen(0);
    await once(server, 'listening');
    const base = `http://127.0.0.1:${server.address().port}`;
    const session = user => `gr_session=${store.createSession(user.id, null, 3600)}`;
    const request = (path, { cookie, method = 'GET', form } = {}) => fetch(base + path, {
        method, redirect: 'manual',
        headers: { ...(cookie ? { cookie } : {}), ...(form ? { origin: ORIGIN, 'content-type': 'application/x-www-form-urlencoded' } : {}) },
        body: form,
    });
    return { store, alice, bob, server, request, session };
}

test('profiles: followed games, follow buttons, own calendar links, login required', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    ctx.store.setReminder(ctx.bob.id, 2, true);
    ctx.store.setReminder(ctx.alice.id, 1, true);
    const alice = ctx.session(ctx.alice);

    assert.equal((await ctx.request('/u/bob')).status, 401);
    assert.equal((await ctx.request('/people')).status, 401);

    const bobPage = await (await ctx.request('/u/bob', { cookie: alice })).text();
    assert.match(bobPage, /<h1>Bob Example<\/h1>/);
    assert.match(bobPage, /class="avatar hue-\d large"[^>]*>BE</);
    assert.match(bobPage, /<h2>Followed by Bob Example<small class="count">1 game/);
    assert.doesNotMatch(bobPage, /Followed by you and/, 'nothing shared yet');
    assert.match(bobPage, /Warhammer Survivors/);
    assert.doesNotMatch(bobPage, /Ova Magica/, "only bob's games");
    assert.match(bobPage, /class="bell" data-game="2"/, "bells show the viewer's own state");
    assert.match(bobPage, />Follow<\/button>/);
    assert.doesNotMatch(bobPage, /calendar\.google\.com/, 'no calendar links on other profiles');

    const follow = await ctx.request('/u/bob/follow', { cookie: alice, method: 'POST', form: 'enabled=1&return=%2Fpeople' });
    assert.equal(follow.status, 303);
    assert.equal(follow.headers.get('location'), '/people');
    assert.match(await (await ctx.request('/u/bob', { cookie: alice })).text(), /Following<\/button>/);
    // Cards show people alice follows who track the same game, next to her own bell
    const hot = await (await ctx.request('/u/bob', { cookie: alice })).text();
    assert.match(hot, /<span class="friends" title="Also tracked by Bob Example"[^>]*>\s*<a href="\/u\/bob"[^>]*><span class="avatar hue-\d small"[^>]*>BE<\/span><\/a>/);
    const people = await (await ctx.request('/people', { cookie: alice })).text();
    assert.match(people, /Bob Example/);
    assert.match(people, /class="you">You/);

    assert.equal((await ctx.request('/u/alice/follow', { cookie: alice, method: 'POST', form: 'enabled=1' })).status, 400);
    assert.equal((await ctx.request('/u/nobody', { cookie: alice })).status, 404);

    let own = await (await ctx.request('/u/alice', { cookie: alice })).text();
    assert.match(own, /Followed by friends<\/h2>\s*<p class="empty">None of the people you follow/);
    ctx.store.setReminder(ctx.alice.id, 2, true);
    own = await (await ctx.request('/u/alice', { cookie: alice })).text();
    assert.match(own, /Followed by friends<\/h2>.*<h3><a class="person-heading" href="\/u\/bob">.*Bob Example.*Warhammer Survivors.*<h2>Followed by you<small class="count">2 games/s);
    assert.match(own, />Subscribe using Google Calendar</);
    assert.match(own, />Copy calendar URL</);
    assert.doesNotMatch(own, /Other calendar app|webcal:\/\/gamereleases/);
    assert.match(await (await ctx.request('/u/bob', { cookie: alice })).text(), /Followed by you and Bob Example<\/h2>.*Warhammer Survivors/s);
    const token = ctx.store.getUserByUsername('alice').ics_token;
    assert.match(own, new RegExp(`calendar\\.google\\.com/calendar/r\\?cid=webcal%3A%2F%2Fgamereleases\\.example\\.test%2Falice%2F${token}\\.ics`));
    assert.match(own, new RegExp(`data-copy-value="https://gamereleases\\.example\\.test/alice/${token}\\.ics"`));
    assert.match(own, /Following<\/h2>.*Bob Example/s);
    assert.match(own, /Ova Magica/);
});

test('events: list and ordered page with numbers and short times', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    const start = Math.floor(Date.now() / 1000) - 3600;
    ctx.store.upsertEvent({ id: 9, name: 'The Game Awards 2026', slug: 'the-game-awards-2026', startTime: start, endTime: start + 7200 });
    ctx.store.setEventGames(9, [{ gameId: 2, videoId: 'tga2' }, { gameId: 1 }, { gameId: 999 }]);

    const list = await (await ctx.request('/events')).text();
    assert.match(list, /href="\/events\/the-game-awards-2026"/);
    assert.match(list, /2 games/);
    assert.match(list, /Live now/);
    assert.doesNotMatch(list, /class="title right"/, 'no "Games" label in the top bar');

    const page = await (await ctx.request('/events/the-game-awards-2026')).text();
    assert.match(page, /data-live-refresh="60"/);
    assert.match(page, /#1<\/span>.*Warhammer Survivors.*#2<\/span>.*Ova Magica/s);
    assert.match(page, /youtube\.com\/watch\?v=tga2/, 'the trailer shown at the event');
    assert.match(page, /<span>[A-Z][a-z]{2}, [A-Z][a-z]{2} \d{1,2} \d{4}: \d{1,2}:\d{2} – \d{1,2}:\d{2}<\/span>/);
    assert.doesNotMatch(page, /remind-all|Remind me about all/);
    assert.equal((await ctx.request('/events/nope')).status, 404);
});

test('signed-in users get their SSO language, or the default; signed out is English', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    ctx.store.upsertUser({ sub: 'sub-bob', username: 'bob', email: 'bob@example.test', name: 'Bob Example', locale: 'de' });
    const bob = await (await ctx.request('/hot', { cookie: ctx.session(ctx.bob) })).text();
    assert.match(bob, /<html lang="de">/);
    assert.match(bob, /<span>Kalender<\/span>/);
    assert.match(bob, /<span>Leute<\/span>/);
    const alice = await (await ctx.request('/hot', { cookie: ctx.session(ctx.alice) })).text();
    assert.match(alice, /<html lang="en">/, 'no SSO language: the configured default (en in tests)');
    const anonymous = await (await ctx.request('/hot')).text();
    assert.match(anonymous, /<span>Calendar<\/span>/);
});

test('unsubscribe links work without login, are deterministic and need the right token', async (t) => {
    const { unsubscribeUrl, unsubscribeToken } = await import('../src/unsubscribe.js');
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    const salt = ctx.store.unsubscribeSalt();
    assert.equal(ctx.store.unsubscribeSalt(), salt, 'salt is created once');
    assert.equal(unsubscribeToken(salt, 'Alice@Example.test '), unsubscribeToken(salt, 'alice@example.test'));
    const url = unsubscribeUrl(ORIGIN, salt, ctx.alice);
    const path = new URL(url).pathname;

    const page = await ctx.request(path);
    assert.equal(page.status, 200);
    assert.equal(page.headers.get('referrer-policy'), 'no-referrer');
    const body = await page.text();
    assert.match(body, /a•••@example\.test/);
    assert.match(body, new RegExp(`<form method="post" action="${path}">`));
    assert.equal(ctx.store.getUserByUsername('alice').email_notifications, 1, 'opening the link changes nothing');

    assert.equal((await ctx.request(path.replace(/[^/]+$/, 'wrong'))).status, 404);
    assert.equal((await ctx.request(path.replace('/alice/', '/bob/'))).status, 404);

    // RFC 8058 one-click POST from a mail provider: no Origin, no session
    const done = await fetch(new URL(path, `http://127.0.0.1:${ctx.server.address().port}`), {
        method: 'POST', headers: { 'content-type': 'application/x-www-form-urlencoded' }, body: 'List-Unsubscribe=One-Click',
    });
    assert.equal(done.status, 200);
    assert.match(await done.text(), /You(&#39;|')re unsubscribed/);
    assert.equal(ctx.store.getUserByUsername('alice').email_notifications, 0);

    // A changed address invalidates old links
    ctx.store.upsertUser({ sub: 'sub-alice', username: 'alice', email: 'new@example.test' });
    assert.equal((await ctx.request(path)).status, 404);
});
