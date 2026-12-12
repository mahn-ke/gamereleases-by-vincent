import test from 'node:test';
import assert from 'node:assert/strict';
import { once } from 'node:events';
import { createApp } from '../src/server.js';
import { safeReturnPath, usernameFromClaims, adminUntilFromAccessToken } from '../src/auth.js';
import { PopScore } from '../src/popscore.js';
import { seededStore, testConfig } from './helpers.js';

const quiet = { info() {}, warn() {}, error() {} };
const ORIGIN = 'https://gamereleases.example.test';

async function startServer({ igdb = { configured: false }, auth = { configured: false }, withPopscore = false } = {}) {
    const { store, alice, bob } = seededStore();
    store.setMeta('last_sync', new Date().toISOString());
    const popscore = withPopscore ? new PopScore({ store, igdb, log: quiet, batchSize: 2 }) : null;
    // The fixtures' releases are in November 2026; pin "today" so the tests don't age
    const app = createApp({ config: testConfig(), store, igdb, auth, popscore, log: quiet, clock: () => new Date('2026-11-10T12:00:00Z') });
    const server = app.listen(0);
    await once(server, 'listening');
    const base = `http://127.0.0.1:${server.address().port}`;
    const session = (user, adminUntil = 0) => `gr_session=${store.createSession(user.id, null, 3600, adminUntil)}`;
    const request = (path, { cookie, origin, method = 'GET', json, form } = {}) => fetch(base + path, {
        method,
        redirect: 'manual',
        headers: {
            ...(cookie ? { cookie } : {}),
            ...(origin ? { origin } : {}),
            ...(json ? { 'content-type': 'application/json' } : {}),
            ...(form ? { 'content-type': 'application/x-www-form-urlencoded' } : {}),
        },
        body: json ? JSON.stringify(json) : form,
    });
    return { store, alice, bob, server, request, session, popscore };
}

test('calendar lists releases from the requested day with escaped names', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    const page = await (await ctx.request('/?from=2026-11-14')).text();
    assert.match(page, /Ova Magica/);
    assert.match(page, /PlayStation 5 \/ Xbox Series X/);
    assert.match(page, /https:\/\/images\.igdb\.com\/igdb\/image\/upload\/t_cover_big\/co2\.jpg/);
    assert.match(page, /class="cover art[^"]*"[^>]*>\s*<img src="https:\/\/images\.igdb\.com\/igdb\/image\/upload\/t_screenshot_big\/sc1\.jpg"/); // featured: artwork only
    assert.match(page, /<div class="feature-media"><a class="cover art heat-2"[^>]*>(?:(?!<\/a>).)*sc1\.jpg(?:(?!<\/a>).)*Anticipated(?:(?!<\/div>).)*<a class="cover"[^>]*>\s*<img src="[^"]*t_cover_big\/co1\.jpg"/s); // artwork with badge, cover beside it
    assert.match(page, /youtube\.com\/watch\?v=vid1/);
    assert.match(page, /class="card wide"/); // anticipated with artwork
    assert.match(page, /<span class="badge heat heat-2" title="30 hypes on IGDB">.*?<span class="heat-bars" aria-hidden="true"><i class="on"><\/i><i class="on"><\/i><i><\/i><i><\/i><i><\/i><\/span>Anticipated<\/span>/s); // 15–39 hypes: level 2, two of five bars
    assert.match(page, /<span class="badge heat heat-2" title="20 hypes on IGDB">/);
    assert.doesNotMatch(page, /heat-\d[^>]*>(?:(?!<\/a>).)*Remastered/s, 'no badge below 5 hypes');
    assert.match(page, /<div class="grid featured">(?:(?!<div class="grid">).)*Ova Magica(?:(?!<div class="grid featured">).)*<div class="grid">(?:(?!<\/section>).)*Warhammer Survivors/s, 'featured row first, normal covers below');
    assert.match(page, /&lt;script&gt;alert\(1\)&lt;\/script&gt; Remastered/);
    assert.doesNotMatch(page, /<script>alert/);
    assert.match(page, /href="\/login\?return=/); // logged-out bells link to login

    const filtered = await (await ctx.request('/?from=2026-11-14&platform=Switch')).text();
    assert.doesNotMatch(filtered, /Ova Magica/);
    assert.match(filtered, /Warhammer Survivors/);

    const headers = (await ctx.request('/')).headers;
    assert.match(headers.get('content-security-policy'), /script-src 'self'/);
});

test('reminders require a session and a same-origin request', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    const cookie = ctx.session(ctx.alice);

    assert.equal((await ctx.request('/api/reminders/1', { method: 'POST', origin: ORIGIN, json: { enabled: true } })).status, 401);
    assert.equal((await ctx.request('/api/reminders/1', { method: 'POST', cookie, json: { enabled: true } })).status, 403);
    assert.equal((await ctx.request('/api/reminders/1', { method: 'POST', cookie, origin: 'https://evil.test', json: { enabled: true } })).status, 403);
    assert.equal((await ctx.request('/api/reminders/999', { method: 'POST', cookie, origin: ORIGIN, json: { enabled: true } })).status, 404);

    const on = await ctx.request('/api/reminders/1', { method: 'POST', cookie, origin: ORIGIN, json: { enabled: true } });
    assert.deepEqual(await on.json(), { gameId: 1, reminded: true, count: 1 });
    await ctx.request('/api/reminders/1', { method: 'POST', cookie: ctx.session(ctx.bob), origin: ORIGIN, json: { enabled: true } });

    const page = await (await ctx.request('/?from=2026-11-14', { cookie })).text();
    assert.match(page, /class="bell on" data-game="1"/);
    assert.doesNotMatch(page, /class="friends"/, 'alice follows nobody');

    // The old reminders page now lands on the profile
    const old = await ctx.request('/reminders', { cookie });
    assert.equal(old.status, 302);
    assert.equal(old.headers.get('location'), '/u/alice');
    const reminders = await (await ctx.request('/u/alice', { cookie })).text();
    assert.match(reminders, /Ova Magica/);
    assert.match(reminders, /alice@example\.test/);

    const off = await ctx.request('/api/reminders/1', { method: 'POST', cookie, origin: ORIGIN, json: { enabled: false } });
    assert.deepEqual(await off.json(), { gameId: 1, reminded: false, count: 1 });
    assert.equal((await ctx.request('/reminders')).status, 401);
});

test('ICS feed is public with the secret, refreshes, and can be rotated', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    ctx.store.setReminder(ctx.alice.id, 1, true);
    ctx.store.setReminder(ctx.alice.id, 2, true);
    ctx.store.setReminder(ctx.bob.id, 3, true);
    const token = ctx.store.getUserByUsername('alice').ics_token;

    const response = await ctx.request(`/alice/${token}.ics`);
    assert.equal(response.status, 200);
    assert.match(response.headers.get('content-type'), /^text\/calendar/);
    const body = await response.text();
    assert.match(body, /BEGIN:VCALENDAR/);
    assert.match(body, /REFRESH-INTERVAL;VALUE=DURATION:PT6H/);
    assert.match(body, /DTSTART;VALUE=DATE:20261114/);
    assert.match(body, /DTSTART;VALUE=DATE:20261201/);
    assert.match(body, /SUMMARY:Ova Magica \(PlayStation 5 \/ Xbox Series X\)/);
    assert.match(body, /UID:1-2026-11-14@gamereleases\.example\.test/);
    assert.doesNotMatch(body, /Remastered/); // Bob's reminder

    assert.equal((await ctx.request(`/alice/${token}x.ics`)).status, 404);
    assert.equal((await ctx.request(`/bob/${token}.ics`)).status, 404);
    assert.equal((await ctx.request(`/nobody/${token}.ics`)).status, 404);

    const cookie = ctx.session(ctx.alice);
    assert.equal((await ctx.request('/reminders/ics/regenerate', { method: 'POST', cookie })).status, 403);
    const rotated = await ctx.request('/reminders/ics/regenerate', { method: 'POST', cookie, origin: ORIGIN });
    assert.equal(rotated.status, 303);
    assert.equal((await ctx.request(`/alice/${token}.ics`)).status, 404);
    const newToken = ctx.store.getUserByUsername('alice').ics_token;
    assert.notEqual(newToken, token);
    assert.equal((await ctx.request(`/alice/${newToken}.ics`)).status, 200);
    assert.equal(rotated.headers.get('location'), '/u/alice?calendar=new');
    const profile = await (await ctx.request('/u/alice?calendar=new', { cookie })).text();
    assert.match(profile, new RegExp(`class="callout success".*New calendar URL generated successfully! <a href="https://gamereleases\\.example\\.test/alice/${newToken}\\.ics" data-copy-value=[^>]*>Copy new URL\\.</a>`, 's'));
    assert.doesNotMatch(await (await ctx.request('/u/alice', { cookie })).text(), /callout success/);
    assert.doesNotMatch(await (await ctx.request('/u/bob?calendar=new', { cookie })).text(), /callout success/, 'only on your own profile');
    assert.ok(profile.includes(`https://gamereleases.example.test/alice/${newToken}.ics`));
    assert.match(profile, /data-open-dialog="regen-dialog"[^>]*>.*Generate new calendar URL/s);
    assert.match(profile, /<dialog id="regen-dialog".*only needed if you shared your URL.*action="\/reminders\/ics\/regenerate"/s);
    assert.match(profile, /you have to <strong>update every calendar that subscribed to the old URL to the new URL to see new games<\/strong>\./);
});

test('login redirects to the provider and the callback creates a session', async (t) => {
    let completedWith = null;
    const auth = {
        configured: true,
        async loginUrl(returnTo) { return `https://sso.example.test/auth?return=${encodeURIComponent(returnTo)}`; },
        accountUrl() { return 'https://sso.example.test/account/'; },
        async complete(url) {
            completedWith = url;
            return { user: ctx.alice, idToken: 'id', returnTo: '/hot' };
        },
    };
    const ctx = await startServer({ auth });
    t.after(() => ctx.server.close());

    const login = await ctx.request('/login?return=//evil.test');
    assert.equal(login.status, 302);
    assert.equal(login.headers.get('location'), 'https://sso.example.test/auth?return=%2F');

    const callback = await ctx.request('/auth/callback?code=abc&state=xyz');
    assert.equal(callback.status, 302);
    assert.equal(callback.headers.get('location'), '/hot');
    assert.equal(completedWith.href, 'https://gamereleases.example.test/auth/callback?code=abc&state=xyz');
    const cookie = callback.headers.get('set-cookie');
    assert.match(cookie, /gr_session=[\w-]+;.*HttpOnly.*Secure.*SameSite=Lax/i);
    const own = await ctx.request('/reminders', { cookie: cookie.split(';')[0] });
    assert.equal(own.status, 302);
    const page = await (await ctx.request(own.headers.get('location'), { cookie: cookie.split(';')[0] })).text();
    assert.match(page, /Subscribe using Google Calendar/);

    const logout = await ctx.request('/logout', { method: 'POST', cookie: cookie.split(';')[0], origin: ORIGIN });
    assert.equal(logout.status, 303);
    // Signed out, pages go straight to the SSO login and return afterwards
    const signedOut = await ctx.request('/reminders?x=1', { cookie: cookie.split(';')[0] });
    assert.equal(signedOut.status, 302);
    assert.equal(signedOut.headers.get('location'), '/login?return=%2Freminders%3Fx%3D1');
});

test('search uses IGDB and falls back to known games', async (t) => {
    const igdb = {
        configured: true,
        async search(q) {
            if (q === 'broken') throw new Error('IGDB down');
            return [{ id: 50, name: 'Hope in the City', hypes: 1, releases: [{ day: '2027-01-05', platform: 'PC' }] }];
        },
    };
    const ctx = await startServer({ igdb });
    t.after(() => ctx.server.close());
    const found = await (await ctx.request('/search?q=hope')).text();
    assert.match(found, /Hope in the City/);
    assert.ok(ctx.store.gameExists(50));
    const fallback = await (await ctx.request('/search?q=broken')).text();
    assert.match(fallback, /Searching IGDB failed/);
    const health = await (await ctx.request('/healthz')).json();
    assert.equal(health.ok, true);
    assert.equal(health.igdb, true);
});

test('auth helpers keep redirects local and usernames URL-safe', () => {
    assert.equal(safeReturnPath('/reminders?x=1'), '/reminders?x=1');
    assert.equal(safeReturnPath('//evil.test'), '/');
    assert.equal(safeReturnPath('https://evil.test'), '/');
    assert.equal(safeReturnPath('/\\evil.test'), '/');
    assert.equal(usernameFromClaims({ preferred_username: 'Vincent Example', sub: 'x' }), 'vincent-example');
    assert.equal(usernameFromClaims({ email: 'first.last@example.test', sub: 'x' }), 'first.last');
    assert.equal(usernameFromClaims({ preferred_username: '../..', sub: '' }), 'user');
    const { store } = seededStore();
    const clash = store.upsertUser({ sub: 'sub-other-alice', username: 'alice', email: null });
    assert.equal(clash.username, 'alice-2');
    const again = store.upsertUser({ sub: 'sub-alice', username: 'renamed', email: 'new@example.test' });
    assert.equal(again.username, 'alice');
    assert.equal(again.email, 'new@example.test');
});

test('tentative releases follow the end of their period, grouped and labelled', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    const page = await (await ctx.request('/?from=2026-11-25&days=40')).text();
    const order = ['Monday, Nov 30', 'Starfall Saga', 'Thursday, Dec 31', 'Year End Exact', 'Est. Q4', 'Harbor Lights', 'Est. 2026', 'Someday Odyssey']
        .map(text => page.indexOf(text));
    assert.ok(order.every(i => i >= 0), `missing: ${order}`);
    assert.deepEqual([...order].sort((a, b) => a - b), order, 'exact first, then quarter, then year');
    assert.match(page, /Tentative dates<\/span><span class="chip">Est\. Nov<\/span>/);
    assert.match(page, /class="when est"[^>]*>.*?<span>Est\. Nov 2026<\/span>/s);
    assert.doesNotMatch(page, /class="card wide"[^>]*>(?:(?!<\/article>).)*Starfall Saga/s, 'tentative games are never featured');

    const hot = await (await ctx.request('/hot')).text();
    assert.match(hot, /Starfall Saga/);

    // Search results are ranked like everything else (hottest first), not in the order IGDB returned them
    const search = ctx.store.gamesByIds([7, 2], null, '2026-11-20');
    assert.deepEqual(search.map(g => [g.id, g.day, g.precision]), [[2, '2026-12-01', 'day'], [7, '2026-12-31', 'year']]);
});

test('reminders, ICS and mails treat tentative dates as tentative', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    ctx.store.setReminder(ctx.alice.id, 5, true);
    ctx.store.setReminder(ctx.alice.id, 1, true);
    const cookie = ctx.session(ctx.alice);
    const reminders = await (await ctx.request('/u/alice', { cookie })).text();
    assert.match(reminders, /Est\. Nov 2026/);

    const token = ctx.store.getUserByUsername('alice').ics_token;
    const ics = await (await ctx.request(`/alice/${token}.ics`)).text();
    assert.match(ics, /Ova Magica/);
    assert.doesNotMatch(ics, /Starfall Saga/);
    assert.deepEqual(ctx.store.pendingNotifications('2026-11-30'), []);
});

test('an old releases cache without precision is rebuilt', async () => {
    const { mkdtempSync, rmSync } = await import('node:fs');
    const { tmpdir } = await import('node:os');
    const path = await import('node:path');
    const { DatabaseSync } = await import('node:sqlite');
    const { openDatabase } = await import('../src/db.js');
    const dir = mkdtempSync(path.join(tmpdir(), 'gamereleases-'));
    try {
        const old = new DatabaseSync(path.join(dir, 'gamereleases.sqlite'));
        old.exec('create table releases (game_id integer not null, day text not null, platform text not null, primary key (game_id, day, platform));');
        old.exec("insert into releases values (1, '2026-11-14', 'PC')");
        old.close();
        const store = openDatabase(dir);
        store.upsertGames([{ id: 1, name: 'Rebuilt', releases: [{ day: '2026-11-30', platform: 'PC', precision: 'month' }] }]);
        assert.deepEqual(store.releasesBetween('2026-11-01', '2026-12-01').map(r => [r.name, r.precision]), [['Rebuilt', 'month']]);
        store.close();
    } finally {
        rmSync(dir, { recursive: true, force: true });
    }
});

test('profile lists upcoming games soonest first, then released games newest first', async (t) => {
    t.mock.timers.enable({ apis: ['Date'], now: new Date('2026-11-10T12:00:00Z') });
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    ctx.store.upsertGames([{ id: 60, name: 'Long Released', hypes: 0, releases: [{ day: '2020-01-10', platform: 'PC' }] }]);
    for (const id of [1, 4, 60]) ctx.store.setReminder(ctx.alice.id, id, true);
    const page = await (await ctx.request('/u/alice', { cookie: ctx.session(ctx.alice) })).text();
    ctx.store.upsertGames([{ id: 61, name: 'Recently Released', hypes: 0, releases: [{ day: '2026-10-01', platform: 'PC' }] }]);
    ctx.store.setReminder(ctx.alice.id, 61, true);
    const fresh = await (await ctx.request('/u/alice', { cookie: ctx.session(ctx.alice) })).text();
    const tracked = fresh.slice(fresh.indexOf('<h2>Tracked games'), fresh.indexOf('<h2>Released games'));
    const released = fresh.slice(fresh.indexOf('<h2>Released games'));
    assert.ok(tracked.indexOf('Ova Magica') > 0 && tracked.indexOf('Ova Magica') < tracked.indexOf('Unannounced Sequel'), 'upcoming soonest first, undated last');
    assert.doesNotMatch(tracked, /Long Released|Recently Released/);
    assert.ok(released.indexOf('Recently Released') > 0 && released.indexOf('Recently Released') < released.indexOf('Long Released'), 'released newest first');
    assert.match(released, /Long Released.*?Friday, Jan 10/s);
});

test('release mails can be switched off and the SSO account is linked', async (t) => {
    const ctx = await startServer({ auth: { configured: true, accountUrl: () => 'https://sso.example.test/account/?referrer=gr' } });
    t.after(() => ctx.server.close());
    const cookie = ctx.session(ctx.alice);
    let page = await (await ctx.request('/u/alice', { cookie })).text();
    assert.match(page, /name="enabled" value="1" checked/);
    assert.match(page, /Email <strong>alice@example\.test<\/strong> when a tracked game comes out/);
    assert.match(page, /href="https:\/\/sso\.example\.test\/account\/\?referrer=gr">Change email/);
    assert.match(page, /Still seeing an old address\? <a href="\/auth\/refresh\?return=%2Fu%2Falice">Click here<\/a> to update it\./);

    const form = body => fetch(`http://127.0.0.1:${ctx.server.address().port}/u/alice/notifications`, {
        method: 'POST', redirect: 'manual', body, headers: { cookie, origin: ORIGIN, 'content-type': 'application/x-www-form-urlencoded' } });
    assert.equal((await ctx.request('/u/alice/notifications', { method: 'POST', cookie })).status, 403);
    assert.equal((await form('')).status, 303);
    page = await (await ctx.request('/u/alice', { cookie })).text();
    assert.doesNotMatch(page, /name="enabled" value="1" checked/);
    assert.equal(ctx.store.getUserByUsername('alice').email_notifications, 0);
    await form('enabled=1');
    assert.equal(ctx.store.getUserByUsername('alice').email_notifications, 1);
});

test('refresh starts a silent SSO request and falls back to a regular login', async (t) => {
    const calls = [];
    const auth = {
        configured: true,
        accountUrl: () => 'https://sso.example.test/account/',
        async loginUrl(returnTo, options = {}) { calls.push([returnTo, options.silent === true]); return 'https://sso.example.test/auth'; },
        async complete() { return { interactive: true, returnTo: '/reminders' }; },
    };
    const ctx = await startServer({ auth });
    t.after(() => ctx.server.close());
    const refresh = await ctx.request('/auth/refresh?return=%2Freminders');
    assert.equal(refresh.status, 302);
    assert.deepEqual(calls, [['/reminders', true]]);
    assert.equal((await ctx.request('/auth/refresh?return=%2F%2Fevil.test')).status, 302);
    assert.deepEqual(calls[1], ['/', true]);
    const callback = await ctx.request('/auth/callback?error=login_required&state=x');
    assert.equal(callback.status, 302);
    assert.equal(callback.headers.get('location'), '/login?return=%2Freminders');
});

test('filter submissions save account choices but explicit URLs do not, and none differs from All', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    const cookie = ctx.session(ctx.alice);
    ctx.store.upsertGames([{ id: 90, name: 'Mobile exclusive', releases: [{ day: '2026-11-14', platform: 'iOS' }] }]);
    const defaultPage = await (await ctx.request('/?from=2026-11-14', { cookie })).text();
    assert.doesNotMatch(defaultPage, /Mobile exclusive/);
    assert.match(defaultPage, /value="PC" checked/);
    assert.doesNotMatch(defaultPage, /value="iOS" checked/);
    const submit = form => ctx.request('/filters', { method: 'POST', origin: ORIGIN, cookie, form: new URLSearchParams(form) });
    const saved = await submit({ destination: '/', from: '2026-11-14', platform: 'Switch' });
    assert.equal(saved.status, 303);
    const restored = await (await ctx.request(saved.headers.get('location'), { cookie: ctx.session(ctx.alice) })).text();
    assert.match(restored, /Warhammer Survivors/);
    assert.doesNotMatch(restored, /Ova Magica/);
    const override = await (await ctx.request('/?from=2026-11-14&platform=PlayStation+5', { cookie })).text();
    assert.match(override, /Ova Magica/);
    assert.deepEqual(ctx.store.platformPreferences(ctx.alice.id, ctx.store.allPlatforms()), ['Switch']);
    assert.ok(ctx.store.platformPreferences(ctx.bob.id, ctx.store.allPlatforms()).includes('PC'));
    await submit({ destination: '/', from: '2026-11-14' });
    const none = await (await ctx.request('/?from=2026-11-14', { cookie })).text();
    assert.doesNotMatch(none, /class="card/);
    const emptyOverride = await (await ctx.request('/?from=2026-11-14&filtered=1', { cookie })).text();
    assert.match(emptyOverride, /href="\/hot\?filtered=1"/);
    assert.match(emptyOverride, /<a href="\/\?from=2026-11-28[^"]*filtered=1[^"]*" data-later>/, 'endless scrolling keeps the override');
    assert.doesNotMatch(emptyOverride, /class="datepick"/, 'no date in the calendar\'s top bar');
    assert.match(emptyOverride, /<header class="topbar">\s*<div class="title">Calendar<\/div>/, 'only its title');
    await submit({ destination: '/', all: '1' });
    assert.ok(ctx.store.platformPreferences(ctx.alice.id, ctx.store.allPlatforms()).includes('iOS'));
    const anonymous = await ctx.request('/filters', { method: 'POST', origin: ORIGIN, form: new URLSearchParams({ destination: '/' }) });
    assert.equal(anonymous.headers.get('location'), '/?filtered=1');
    assert.equal((await ctx.request('/filters', { method: 'POST', cookie, form: new URLSearchParams({ destination: '/' }) })).status, 403);
    assert.equal((await submit({ destination: '//evil.test' })).status, 400);
    assert.equal((await submit({ destination: '/', platform: 'Invalid' })).status, 400);
});

test('all platforms can be selected beyond the former 20-platform limit', async (t) => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    const platforms = Array.from({ length: 30 }, (_, i) => `Console ${i}`);
    ctx.store.upsertGames(platforms.map((platform, i) => ({ id: 100 + i, name: `Game for ${platform}`, releases: [{ day: '2026-11-14', platform }] })));
    const form = new URLSearchParams({ destination: '/', from: '2026-11-14' });
    for (const platform of platforms) form.append('platform', platform);
    const response = await ctx.request('/filters', { method: 'POST', origin: ORIGIN, form });
    const page = await (await ctx.request(response.headers.get('location'))).text();
    assert.match(page, /Game for Console 29/);
    assert.match(page, /value="Console 29" checked/);
    assert.equal((await ctx.request(`/?platform=${'x'.repeat(101)}`)).status, 400);
});

test('only the access token client role produces an admin grant bounded by access token expiry', () => {
    const exp = Math.floor(Date.now() / 1000) + 60;
    const identity = { iss: 'https://sso.example.test', sub: 'user-1', exp: exp + 300 };
    const token = claims => `header.${Buffer.from(JSON.stringify({ ...identity, exp, ...claims })).toString('base64url')}.signature`;
    assert.equal(adminUntilFromAccessToken(token({ resource_access: { 'realm-management': { roles: ['manage-realm'] } } }), identity), exp);
    for (const claims of [
        {}, { preferred_username: 'vimaster' },
        { realm_access: { roles: ['manage-realm'] } },
        { resource_access: { other: { roles: ['manage-realm'] } } },
        { resource_access: { 'realm-management': { roles: 'manage-realm' } } },
        { resource_access: { 'realm-management': { roles: ['view-realm'] } } },
    ]) assert.equal(adminUntilFromAccessToken(token(claims), identity), 0);
    const adminIdentity = { ...identity, resource_access: { 'realm-management': { roles: ['manage-realm'] } } };
    assert.equal(adminUntilFromAccessToken(token({}), adminIdentity), 0, 'ID token roles must not grant admin access');
    for (const invalid of ['bad', 'header.@@.signature', 'header.bnVsbA.signature', token({ sub: 'other' }),
        token({ iss: 'https://other.example.test' }), token({ exp: 0 }), token({ exp: 'invalid' })]) {
        assert.throws(() => adminUntilFromAccessToken(invalid, identity), /access token/);
    }
});

test('admin-only widget and APIs expose asynchronous progress and cancellation, not to ordinary sessions', async (t) => {
    let activeSignal;
    const igdb = {
        configured: true,
        async popularityByIds(ids, signal) {
            activeSignal = signal;
            return new Promise((resolve, reject) => signal.addEventListener('abort', () => reject(signal.reason), { once: true }));
        },
    };
    const ctx = await startServer({ igdb, withPopscore: true });
    t.after(async () => { await ctx.popscore.stop(); ctx.server.close(); });
    const admin = ctx.session(ctx.alice, Math.floor(Date.now() / 1000) + 3600);
    const normal = ctx.session(ctx.bob);
    const expired = ctx.session(ctx.alice, Math.floor(Date.now() / 1000) - 1);
    for (const cookie of [normal, expired]) {
        const response = await ctx.request('/admin', { cookie });
        assert.equal(response.status, 403);
        assert.doesNotMatch(await response.text(), /data-popscore|href="\/admin"/);
    }
    assert.doesNotMatch(await (await ctx.request('/u/alice', { cookie: admin })).text(), /data-popscore/, 'moved from the profile to the admin page');
    const page = await (await ctx.request('/admin', { cookie: admin })).text();
    assert.match(page, /data-popscore/);
    assert.match(page, /Next refresh: .*07:00:00 Europe\/Berlin/);
    for (const [path, method] of [['/api/popscore', 'GET'], ['/api/popscore/start', 'POST'], ['/api/popscore/cancel', 'POST']]) {
        assert.equal((await ctx.request(path, { method, origin: ORIGIN })).status, 401);
        assert.equal((await ctx.request(path, { method, origin: ORIGIN, cookie: normal })).status, 403);
        assert.equal((await ctx.request(path, { method, origin: ORIGIN, cookie: expired })).status, 403);
    }
    assert.equal((await ctx.request('/api/popscore/start', { method: 'POST', cookie: admin })).status, 403);
    const started = await ctx.request('/api/popscore/start', { method: 'POST', cookie: admin, origin: ORIGIN });
    assert.equal(started.status, 202);
    assert.equal((await ctx.request('/healthz')).status, 200);
    const status = await (await ctx.request('/api/popscore', { cookie: admin })).json();
    assert.equal(status.running, true);
    assert.equal(status.job.total, 8);
    assert.equal((await ctx.request('/api/popscore/start', { method: 'POST', cookie: admin, origin: ORIGIN })).status, 409);
    assert.equal((await ctx.request('/api/popscore/cancel', { method: 'POST', cookie: admin, origin: ORIGIN })).status, 202);
    assert.equal(activeSignal.aborted, true);
    if (ctx.popscore.running) await ctx.popscore.running;
    assert.equal(ctx.popscore.status().job.state, 'canceled');
});

test('Admin page: linked in the account menu for admins only, with sync status and counts', async t => {
    const ctx = await startServer();
    t.after(() => ctx.server.close());
    const admin = ctx.session(ctx.alice, Math.floor(Date.now() / 1000) + 3600);
    const normal = ctx.session(ctx.bob);
    assert.equal((await ctx.request('/admin')).status, 401, 'signed out without SSO');
    const normalPage = await ctx.request('/admin', { cookie: normal });
    assert.equal(normalPage.status, 403);
    assert.doesNotMatch(await (await ctx.request('/', { cookie: normal })).text(), /href="\/admin"/);
    const home = await (await ctx.request('/', { cookie: admin })).text();
    assert.match(home, /href="\/u\/alice"(?:(?!<\/div>).)*href="\/admin"(?:(?!<\/div>).)*action="\/logout"/s, 'between username and logout');
    const page = await (await ctx.request('/admin', { cookie: admin })).text();
    assert.match(page, /data-admin-status/);
    assert.match(page, /IGDB is not configured/);
    assert.match(page, /<dt>Games<\/dt><dd>\d+<\/dd>/);
    for (const path of ['/api/admin/status', '/api/admin/status.html']) {
        assert.equal((await ctx.request(path)).status, 401);
        assert.equal((await ctx.request(path, { cookie: normal })).status, 403);
        assert.equal((await ctx.request(path, { cookie: admin })).status, 200);
    }
    const status = await (await ctx.request('/api/admin/status', { cookie: admin })).json();
    assert.equal(status.sync.running, false);
    assert.equal(typeof status.counts.games, 'number');
    assert.match(await (await ctx.request('/api/admin/status.html', { cookie: admin })).text(), /IGDB release sync/);
});

test('Admin page shows a running sync with its progress', async t => {
    const { Sync } = await import('../src/sync.js');
    let release;
    const igdb = {
        configured: true,
        gamesReleasingBetween: async (from, to, onProgress) => {
            onProgress({ fetched: 500, total: 1234 });
            await new Promise(resolve => { release = resolve; });
            return [];
        },
        gamesByIds: async () => [],
    };
    const { store, alice } = seededStore();
    const sync = new Sync({ store, igdb, config: testConfig(), log: quiet });
    const app = createApp({ config: testConfig(), store, igdb, auth: { configured: false }, sync, log: quiet });
    const server = app.listen(0);
    await once(server, 'listening');
    t.after(() => server.close());
    const running = sync.run();
    const cookie = `gr_session=${store.createSession(alice.id, null, 3600, Math.floor(Date.now() / 1000) + 3600)}`;
    const html = await (await fetch(`http://127.0.0.1:${server.address().port}/api/admin/status.html`, { headers: { cookie } })).text();
    assert.match(html, /data-running="1"/);
    assert.match(html, /500 of 1,234 games/);
    assert.match(html, /<progress max="1234" value="500"/);
    release();
    await running;
    assert.equal(sync.status().running, false);
    assert.deepEqual(sync.status().lastResult, { games: 0, tracked: 0 });
});
