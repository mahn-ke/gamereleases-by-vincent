import test from 'node:test';
import assert from 'node:assert/strict';
import { once } from 'node:events';
import { createApp, googleCalendarUrl } from '../src/server.js';
import { parseDefaultFollows } from '../src/config.js';
import { seededStore, testConfig } from './helpers.js';

const quiet = { info() {}, warn() {}, error() {} };
const ORIGIN = 'https://gamereleases.example.test';
// The fixtures' releases are in November and December 2026; pin "today" so the tests don't age
const NOW = new Date('2026-11-10T12:00:00Z');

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
    const app = createApp({ config: testConfig(), store, igdb: { configured: false }, auth: { configured: false }, log: quiet, clock: () => NOW });
    const server = app.listen(0);
    await once(server, 'listening');
    const base = `http://127.0.0.1:${server.address().port}`;
    const session = (user, adminUntil = 0) => `gr_session=${store.createSession(user.id, null, 3600, adminUntil)}`;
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

    // Public profile: games and a Follow button that starts with the login; no private parts
    const anonymous = await (await ctx.request('/u/bob')).text();
    assert.match(anonymous, /<h1>bob<\/h1>/);
    assert.match(anonymous, /Warhammer Survivors/);
    assert.match(anonymous, /<a class="button follow-form" href="\/login\?return=%2Fu%2Fbob">Follow<\/a>/);
    assert.doesNotMatch(anonymous, /bob@example\.test|calendar\.google\.com|followers-dialog|data-popscore/);
    assert.equal((await ctx.request('/people')).status, 401);

    const bobPage = await (await ctx.request('/u/bob', { cookie: alice })).text();
    assert.match(bobPage, /<h1>bob<\/h1>/);
    assert.match(bobPage, /class="avatar hue-\d large"[^>]*>B</);
    assert.match(bobPage, /<h2>Followed by bob<form method="post" action="\/view" class="view-toggle">.*?<\/form><small class="count">1 game/s);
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
    assert.match(hot, /<details class="friends">\s*<summary title="Also tracked by bob"[^>]*><span class="avatar hue-\d small"[^>]*>B<\/span><\/summary>\s*<span class="friends-list"><a class="friends-person" href="\/u\/bob">/);
    const people = await (await ctx.request('/people', { cookie: alice })).text();
    assert.match(people, /<strong>bob<\/strong>/);
    assert.doesNotMatch(people, /Example/, 'no full names anywhere');
    assert.match(people, /class="you">You/);

    assert.equal((await ctx.request('/u/alice/follow', { cookie: alice, method: 'POST', form: 'enabled=1' })).status, 400);
    assert.equal((await ctx.request('/u/nobody', { cookie: alice })).status, 404);

    let own = await (await ctx.request('/u/alice', { cookie: alice })).text();
    assert.match(own, /Tracked by friends<form.*?<\/form><\/h2>\s*<p class="empty">No games in common with anyone you follow yet\./s);
    ctx.store.setReminder(ctx.alice.id, 2, true);
    own = await (await ctx.request('/u/alice', { cookie: alice })).text();
    assert.match(own, /Tracked by friends<form.*?<\/form><\/h2>.*<h3><a class="person-heading" href="\/u\/bob">.*bob.*Warhammer Survivors.*<h2>Tracked games<form.*?<\/form><small class="count">2 games/s);
    assert.match(own, />Subscribe using Google Calendar</);
    assert.match(own, />Copy calendar URL</);
    assert.doesNotMatch(own, /Other calendar app|webcal:\/\/gamereleases/);
    assert.match(await (await ctx.request('/u/bob', { cookie: alice })).text(), /Followed by you and bob<form.*?<\/form><\/h2>.*Warhammer Survivors/s);
    const token = ctx.store.getUserByUsername('alice').ics_token;
    assert.match(own, new RegExp(`calendar\\.google\\.com/calendar/r\\?cid=webcal%3A%2F%2Fgamereleases\\.example\\.test%2Falice%2F${token}\\.ics`));
    assert.match(own, new RegExp(`data-copy-value="https://gamereleases\\.example\\.test/alice/${token}\\.ics"`));
    assert.match(own, /You follow<\/h2>.*<span>bob<\/span>/s);
    // Bob follows nobody: no "Tracked by friends" section; alice's list is "Follows" from his side
    const bobOwn = await (await ctx.request('/u/bob', { cookie: ctx.session(ctx.bob) })).text();
    assert.doesNotMatch(bobOwn, /Tracked by friends/);
    assert.match(await (await ctx.request('/u/alice', { cookie: ctx.session(ctx.bob) })).text(), /<h2>Follows<\/h2>/);
    assert.match(own, /Ova Magica/);
});

test('events: list and ordered page with numbers and short times', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    const start = Math.floor(NOW.getTime() / 1000) - 3600;
    ctx.store.upsertEvent({ id: 9, name: 'The Game Awards 2026', slug: 'the-game-awards-2026', startTime: start, endTime: start + 7200 });
    ctx.store.setEventGames(9, [{ gameId: 2, videoId: 'tga2' }, { gameId: 1 }, { gameId: 999 }]);

    const list = await (await ctx.request('/events')).text();
    assert.match(list, /href="\/events\/the-game-awards-2026"/);
    assert.match(list, /2 games/);
    assert.match(list, /Live now/);
    assert.match(list, /<h2 class="event-month">[A-Z][a-z]+ \d{4}<\/h2>/);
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
    assert.match(bob, /<span>Wesen<\/span>/);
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

test('mail settings show on your own profile and, marked [ADMIN], to admins on anyone\'s', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    const alice = ctx.session(ctx.alice);
    const admin = ctx.session(ctx.bob, Math.floor(Date.now() / 1000) + 3600);

    const own = await (await ctx.request('/u/alice', { cookie: alice })).text();
    assert.match(own, /<h2>Reminders by email<\/h2>/);
    assert.match(own, /<form method="post" action="\/u\/alice\/notifications" class="mail-form"[^>]*>/);
    assert.match(own, /alice@example\.test/);
    assert.doesNotMatch(own, /\[ADMIN\]/);

    const other = await (await ctx.request('/u/bob', { cookie: alice })).text();
    assert.doesNotMatch(other, /Reminders by email|bob@example\.test/, 'not on other people\'s profiles');
    assert.equal((await ctx.request('/u/bob/notifications', { cookie: alice, method: 'POST', form: 'enabled=0' })).status, 403);

    const asAdmin = await (await ctx.request('/u/alice', { cookie: admin })).text();
    assert.match(asAdmin, /<h2>\[ADMIN\] Reminders by email<\/h2>/);
    assert.match(asAdmin, /alice@example\.test/);
    const off = await ctx.request('/u/alice/notifications', { cookie: admin, method: 'POST', form: 'enabled=0&return=%2Fu%2Falice' });
    assert.equal(off.status, 303);
    assert.equal(off.headers.get('location'), '/u/alice');
    assert.equal(ctx.store.getUserByUsername('alice').email_notifications, 0);

    assert.equal((await ctx.request('/u/alice/notifications', { cookie: alice, method: 'POST', form: 'enabled=1' })).status, 303);
    assert.equal(ctx.store.getUserByUsername('alice').email_notifications, 1);
});

test('Keycloak admin link points at the user in the realm admin console', async () => {
    const { Auth } = await import('../src/auth.js');
    const auth = new Auth({ config: { ...testConfig(), oidc: { issuer: 'https://sso.example.test/realms/my.realm', clientId: 'c', clientSecret: 's' } }, store: null });
    assert.equal(auth.adminUserUrl('abc-123'), 'https://sso.example.test/admin/my.realm/console/#/my.realm/users/abc-123/settings');
});

test('the mail toggle API saves without a reload, for yourself or as admin', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    const base = `http://127.0.0.1:${ctx.server.address().port}`;
    const post = (username, body, cookie, origin = ORIGIN) => fetch(`${base}/api/users/${username}/notifications`, {
        method: 'POST', headers: { 'content-type': 'application/json', ...(cookie ? { cookie } : {}), ...(origin ? { origin } : {}) }, body: JSON.stringify(body),
    });
    const alice = ctx.session(ctx.alice);
    assert.equal((await post('alice', { enabled: false })).status, 401);
    assert.equal((await post('alice', { enabled: false }, alice, null)).status, 403, 'same-origin only');
    assert.equal((await post('alice', { enabled: 'no' }, alice)).status, 400);
    assert.equal((await post('bob', { enabled: false }, alice)).status, 403);
    const off = await post('alice', { enabled: false }, alice);
    assert.deepEqual(await off.json(), { username: 'alice', enabled: false });
    assert.equal(ctx.store.getUserByUsername('alice').email_notifications, 0);
    const admin = ctx.session(ctx.bob, Math.floor(Date.now() / 1000) + 3600);
    assert.equal((await post('alice', { enabled: true }, admin)).status, 200);
    assert.equal(ctx.store.getUserByUsername('alice').email_notifications, 1);
    const page = await (await ctx.request('/u/alice', { cookie: alice })).text();
    assert.match(page, /class="mail-form" data-api="\/api\/users\/alice\/notifications" data-error-label="Your email setting couldn&#39;t be saved\. Please try again\."/);
});

test('followers are listed in a modal on your own profile and for admins only', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    ctx.store.setFollow(ctx.alice.id, ctx.bob.id, true);
    const bobOwn = await (await ctx.request('/u/bob', { cookie: ctx.session(ctx.bob) })).text();
    assert.match(bobOwn, /<button type="button" class="linkish follower-link" data-open-dialog="followers-dialog">1 follower<\/button>/);
    assert.match(bobOwn, /<dialog id="followers-dialog".*data-close-dialog.*Followers of bob.*href="\/u\/alice".*<span>alice<\/span>/s);

    const asAlice = await (await ctx.request('/u/bob', { cookie: ctx.session(ctx.alice) })).text();
    assert.match(asAlice, /<p class="muted">1 follower ·/);
    assert.doesNotMatch(asAlice, /followers-dialog/);

    const asAdmin = await (await ctx.request('/u/bob', { cookie: ctx.session(ctx.alice, Math.floor(Date.now() / 1000) + 3600) })).text();
    assert.match(asAdmin, /followers-dialog/);
});

test('several friends on a game: one avatar and a "+N", both opening the full list', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    const others = ['carol', 'dave'].map(name => ctx.store.upsertUser({ sub: `sub-${name}`, username: name, email: `${name}@example.test`, name }));
    for (const friend of [ctx.bob, ...others]) {
        ctx.store.setFollow(ctx.alice.id, friend.id, true);
        ctx.store.setReminder(friend.id, 1, true);
    }
    const page = await (await ctx.request('/hot', { cookie: ctx.session(ctx.alice) })).text();
    assert.match(page, /<details class="friends">\s*<summary[^>]*><span class="avatar[^"]*"[^>]*>\w<\/span><span class="avatar small more-friends[^"]*"[^>]*>\+2<\/span><\/summary>/);
    const list = page.slice(page.indexOf('class="friends-list"'));
    for (const name of ['bob', 'carol', 'dave']) assert.match(list, new RegExp(`href="/u/${name}"`));
});

test('"Tracked by friends" only lists games that are still to come', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    ctx.store.upsertGames([{ id: 70, name: 'Old Shared Hit', hypes: 0, releases: [{ day: '2025-05-01', platform: 'PC' }] }]);
    ctx.store.setFollow(ctx.alice.id, ctx.bob.id, true);
    for (const user of [ctx.alice, ctx.bob]) for (const id of [1, 70]) ctx.store.setReminder(user.id, id, true);
    const page = await (await ctx.request('/u/alice', { cookie: ctx.session(ctx.alice) })).text();
    const friends = page.slice(page.indexOf('<h2>Tracked by friends'), page.indexOf('<h2>Tracked games'));
    assert.match(friends, /Ova Magica/);
    assert.doesNotMatch(friends, /Old Shared Hit/);
    assert.match(page.slice(page.indexOf('<h2>Released games')), /Old Shared Hit/);
});

test('card or month view is saved separately for profiles and discovery pages', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    ctx.store.setReminder(ctx.alice.id, 1, true);
    ctx.store.setReminder(ctx.alice.id, 5, true);
    const alice = ctx.session(ctx.alice);
    const setView = (scope, view, cookie, back = '/u/alice') => ctx.request('/view', { cookie, method: 'POST', form: `scope=${scope}&view=${view}&return=${encodeURIComponent(back)}` });

    assert.equal((await setView('profile', 'sideways', alice)).status, 400);
    const saved = await setView('profile', 'month', alice);
    assert.equal(saved.status, 303);
    assert.equal(saved.headers.get('location'), '/u/alice');
    assert.equal(ctx.store.getUserByUsername('alice').view_profile, 'month');
    assert.equal(ctx.store.getUserByUsername('alice').view_discovery, null, 'discovery keeps its own setting');

    const profile = await (await ctx.request('/u/alice', { cookie: alice })).text();
    assert.match(profile, /<div class="months" id="months-tracked">.*<h3 class="month-title">November 2026<\/h3>.*class="mini-name"[^>]*>Ova Magica</s);
    assert.match(profile, /<span class="month-day">1<\/span>\s*<div class="mini-game estimate" title="Tentative release date: Est\. Nov 2026">.*?Starfall Saga/s, 'estimates sit on the first day of their period');
    assert.match(profile, /value="month" class="active" aria-pressed="true"/);
    const calendar = await (await ctx.request('/?from=2026-11-14', { cookie: alice })).text();
    assert.doesNotMatch(calendar, /class="months"/, 'the calendar still shows cards');

    await setView('discovery', 'month', alice, '/?from=2026-11-14');
    const month = await (await ctx.request('/?from=2026-11-14', { cookie: alice })).text();
    assert.match(month, /<h3 class="month-title">November 2026<\/h3>/);
    assert.match(month, /<header class="topbar">\s*<div class="title">Calendar<\/div>/, 'the month view\'s top bar has only the title too');
    assert.match(month, /<span class="month-day">14<\/span>.*Ova Magica/s);
    assert.match(month, /<div class="month-head"><h3 class="month-title">November 2026<\/h3><span class="month-legend">.*?<\/span><\/span><nav class="month-nav"><a class="month-arrow" href="\/\?from=2026-10-01"[^>]*>←<\/a><a class="month-arrow" href="\/\?from=2026-12-01"[^>]*>→<\/a><\/nav>/);
    assert.doesNotMatch(await (await ctx.request('/?from=2026-11-14&layout=grid', { cookie: alice })).text(), /class="months"/, 'one-off override');

    // Signed out: a cookie remembers it
    const anonymous = await setView('discovery', 'month', null, '/hot');
    assert.match(anonymous.headers.get('set-cookie'), /gr_view_discovery=month/);
});

test('month view pages from the current month through every month up to the last one with games', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    ctx.store.upsertGames([{ id: 80, name: 'January Thing', hypes: 0, releases: [{ day: '2027-01-20', platform: 'PC' }] }]);
    for (const id of [1, 80]) ctx.store.setReminder(ctx.alice.id, id, true);
    ctx.store.setViewPreference(ctx.alice.id, 'profile', 'month');
    const cookie = ctx.session(ctx.alice);
    const tracked = page => page.slice(page.indexOf('<h2>Tracked games'));
    // The month grid pages; the phone agenda after it lists every month
    const grid = page => page.slice(0, page.indexOf('<div class="agenda">'));
    const first = tracked(await (await ctx.request('/u/alice', { cookie })).text());
    assert.match(first, /November 2026/);
    assert.doesNotMatch(grid(first), /January Thing/, 'one month at a time');
    assert.match(first, /<div class="agenda"><h3 class="agenda-month">November 2026<\/h3>.*<h3 class="agenda-month">January 2027<\/h3>.*January Thing/s, 'the agenda lists all months');
    assert.match(grid(first), /<div class="month-cell today[^"]*">\s*<span class="month-day">10<\/span>/, 'today is highlighted');
    assert.match(first, /<span class="month-arrow inactive" aria-hidden="true">←<\/span><a class="month-arrow" href="\/u\/alice\?m_tracked=2026-12#months-tracked"[^>]*>→<\/a>/);
    assert.doesNotMatch(first, /<h3 class="agenda-month">December 2026<\/h3>/, 'the agenda skips empty months');
    const empty = tracked(await (await ctx.request('/u/alice?m_tracked=2026-12', { cookie })).text());
    assert.match(grid(empty), /<h3 class="month-title">December 2026<\/h3>/, 'empty months in between can be paged through');
    assert.match(empty, /<a class="month-arrow" href="\/u\/alice\?m_tracked=2026-11#months-tracked"[^>]*>←<\/a><a class="month-arrow" href="\/u\/alice\?m_tracked=2027-01#months-tracked"[^>]*>→<\/a>/);
    const last = tracked(await (await ctx.request('/u/alice?m_tracked=2027-01', { cookie })).text());
    assert.match(last, /January Thing/);
    assert.match(last, /<a class="month-arrow" href="\/u\/alice\?m_tracked=2026-12#months-tracked"[^>]*>←<\/a><span class="month-arrow inactive" aria-hidden="true">→<\/span>/, 'no paging past the last month with games');
    const beyond = tracked(await (await ctx.request('/u/alice?m_tracked=2027-05', { cookie })).text());
    assert.match(grid(beyond), /<h3 class="month-title">November 2026<\/h3>/, 'an out-of-range month falls back to the current one');

    // Games only further out still open on the current month
    ctx.store.setReminder(ctx.alice.id, 1, false);
    const later = tracked(await (await ctx.request('/u/alice', { cookie })).text());
    assert.match(grid(later), /<h3 class="month-title">November 2026<\/h3>/);
    assert.doesNotMatch(grid(later), /January Thing/);
});

test('month grids always have six weeks', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    const cookie = ctx.session(ctx.alice);
    ctx.store.setViewPreference(ctx.alice.id, 'discovery', 'month');
    for (const from of ['2026-02-01', '2026-08-01', '2026-11-01']) {
        const page = await (await ctx.request(`/?from=${from}`, { cookie })).text();
        assert.equal(page.match(/class="month-cell[ "]/g).length, 42, from);
    }
});

test('card calendar offers the next days for endless scrolling only while releases are left', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    const page = await (await ctx.request('/?from=2026-11-10')).text();
    assert.match(page, /<div class="calendar-days"><section class="day">/);
    assert.match(page, /<nav class="pager" data-endless>.*<a href="\/\?from=2026-11-24" data-later>/s);
    const last = await (await ctx.request('/?from=2026-12-20')).text();
    assert.match(last, /Year End Exact/);
    assert.doesNotMatch(last, /data-later/, 'nothing is stored after December 31st');
    assert.match(last, /<a href="\/\?from=2026-12-06" data-earlier>← /, 'earlier days stay reachable without JavaScript');
});

test('card calendar offers earlier days for scrolling up only while older releases exist', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    // The first stored release is on November 14th
    const first = await (await ctx.request('/?from=2026-11-14')).text();
    assert.match(first, /<a href="\/\?from=2026-10-31">← /, 'the link stays for browsers without JavaScript');
    assert.doesNotMatch(first, /data-earlier/);
    const later = await (await ctx.request('/?from=2026-11-20')).text();
    assert.match(later, /<a href="\/\?from=2026-11-06" data-earlier>← /);
});

test('the Calendar month view fits every day, hottest first; other month calendars keep fixed days', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    const cookie = ctx.session(ctx.alice);
    ctx.store.upsertGames([
        { id: 300, name: 'Quiet Thing', hypes: 50, releases: [{ day: '2026-11-20', platform: 'PC' }] },
        { id: 301, name: 'Popular Thing', hypes: 0, releases: [{ day: '2026-11-20', platform: 'PC' }] },
        { id: 302, name: 'Middle Thing', hypes: 0, releases: [{ day: '2026-11-20', platform: 'PC' }] },
        // With Starfall Saga, thirteen games announced for November 2026
        ...Array.from({ length: 12 }, (_, i) => ({ id: 400 + i, name: `Vague ${i}`, hypes: 0, releases: [{ day: '2026-11-30', platform: 'PC', precision: 'month' }] })),
    ]);
    ctx.store.savePopularity([{ id: 301, visits: 100, wantToPlay: 0 }, { id: 302, visits: 40, wantToPlay: 0 }], 1);
    ctx.store.setViewPreference(ctx.alice.id, 'discovery', 'month');
    const page = await (await ctx.request('/?from=2026-11-14', { cookie })).text();
    assert.match(page, /<div class="months keep-nav fit">/);
    const grid = page.slice(0, page.indexOf('<div class="agenda">'));
    const cell = day => grid.split('<div class="month-cell').find(part => part.includes(`<span class="month-day">${day}</span>`)) ?? '';
    assert.match(cell(20), /Quiet Thing.*Popular Thing.*Middle Thing/s, 'hypes first, then popularity');
    assert.equal(cell(1).match(/class="mini-game/g).length, 10, 'only the ten hottest estimates of a period');
    assert.match(cell(1), /<a class="month-more" href="[^"]*from=2026-11-30[^"]*all=1[^"]*">\+3 more<\/a>/);

    // Profiles: every tracked game of a day is there, cut off by the fixed height and shown on hover
    for (const id of [300, 301, 302, 1]) ctx.store.setReminder(ctx.alice.id, id, true);
    ctx.store.setViewPreference(ctx.alice.id, 'profile', 'month');
    const profile = await (await ctx.request('/u/alice?m_tracked=2026-11', { cookie })).text();
    assert.match(profile, /<div class="months" id="months-tracked">/);
    for (const name of ['Quiet Thing', 'Popular Thing', 'Middle Thing']) assert.match(profile, new RegExp(`class="mini-name"[^>]*>${name}<`), `${name} is in the day`);
    assert.doesNotMatch(profile.slice(0, profile.indexOf('<div class="agenda">')), /month-more/);
    // Hotness as colour and bars, right before the bell (after any friends)
    assert.match(profile, /Ova Magica<\/a>\s*<span class="heat-chip heat-2" role="img" title="Anticipated · 30 hypes on IGDB" aria-label="[^"]*"><span class="heat-bars" aria-hidden="true"><i class="on"><\/i><i class="on"><\/i><i><\/i><i><\/i><i><\/i><\/span><\/span><button type="button" class="bell mini/);
    assert.match(profile, /Quiet Thing<\/a>\s*<span class="heat-chip heat-3"/);
    assert.match(profile, /Popular Thing<\/a>\s*<button type="button" class="bell mini/, 'no chip below 5 hypes');
});
