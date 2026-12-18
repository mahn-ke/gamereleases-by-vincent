// The HTTP scenarios, replayed in this order against every implementation. They follow the request
// sequences of app/test/{server,people,details,preferences,events}.test.js (state the tests set up
// through the store is in the fixture or is created here over HTTP) plus every other route.
import { unsubscribeToken } from '../../src/unsubscribe.js';

const json = { 'content-type': 'application/json' };

// Logs in through the fake provider: /login (or /auth/refresh) -> authorize -> /auth/callback
async function login(h, name, user, { returnTo = '/', start = '/login', silentError = null, deny = false, as = null } = {}) {
    Object.assign(h.fakes.state, { nextUser: user, silentError, deny });
    const begin = await h.req(`${name}: ${start}`, { path: `${start}?return=${encodeURIComponent(returnTo)}`, as });
    if (!begin.location?.startsWith(h.fakes.base)) return null;
    const authorize = await fetch(begin.location, { redirect: 'manual' });
    const callback = new URL(authorize.headers.get('location'));
    const done = await h.req(`${name}: /auth/callback`, { path: callback.pathname + callback.search, as });
    Object.assign(h.fakes.state, { silentError: null, deny: false });
    return done;
}

export async function scenarios(h) {
    const S = (name, opts) => h.req(name, opts);
    const alice = h.tokens.alice;

    // Basics, static files, unknown routes ---------------------------------------------------
    await S('healthz', { path: '/healthz' });
    for (const file of ['app.css', 'app.js', 'icon.svg', 'icon-64.png']) await S(`static ${file}`, { path: `/static/${file}` });
    await S('static HEAD app.css', { path: '/static/app.css', method: 'HEAD' });
    await S('static missing file -> 404 page', { path: '/static/missing.css' });
    await S('unknown page 404', { path: '/nope' });
    await S('unknown page 404 signed in', { path: '/nope/deeper', as: 'alice' });
    await S('trailing slash /hot/', { path: '/hot/' });
    await S('case-insensitive /HOT', { path: '/HOT' });
    await S('OPTIONS /', { path: '/', method: 'OPTIONS' });
    await S('HEAD /', { path: '/', method: 'HEAD' });
    await S('POST unknown with origin -> 404', { path: '/nope', method: 'POST', origin: true });
    await S('PUT / with origin -> 404', { path: '/', method: 'PUT', origin: true });
    await S('DELETE without origin -> 403', { path: '/', method: 'DELETE' });

    // server.test.js: calendar ---------------------------------------------------------------
    await S('calendar from 2026-11-14', { path: '/?from=2026-11-14' });
    await S('calendar filtered Switch', { path: '/?from=2026-11-14&platform=Switch' });
    await S('calendar default', { path: '/' });

    // reminders require a session and a same-origin request
    await S('reminder 401 without session', { path: '/api/reminders/1', origin: true, json: { enabled: true } });
    await S('reminder 403 without origin', { path: '/api/reminders/1', as: 'alice', json: { enabled: true } });
    await S('reminder 403 evil origin', { path: '/api/reminders/1', as: 'alice', origin: 'https://evil.test', json: { enabled: true } });
    await S('reminder 404 unknown game', { path: '/api/reminders/999', as: 'alice', origin: true, json: { enabled: true } });
    await S('reminder 404 non-numeric', { path: '/api/reminders/abc', as: 'alice', origin: true, json: { enabled: true } });
    await S('reminder on game 2', { path: '/api/reminders/2', as: 'alice', origin: true, json: { enabled: true } });
    await S('reminder bob on game 1', { path: '/api/reminders/1', as: 'bob', origin: true, json: { enabled: true } });
    await S('reminder non-boolean counts as off', { path: '/api/reminders/3', as: 'alice', origin: true, json: { enabled: 'yes' } });
    await S('reminder form body counts as off', { path: '/api/reminders/3', as: 'alice', origin: true, form: 'enabled=true' });
    await S('calendar with bells', { path: '/?from=2026-11-14', as: 'alice' });
    await S('/reminders -> profile', { path: '/reminders', as: 'alice' });
    await S('own profile', { path: '/u/alice', as: 'alice' });
    await S('reminder off game 2', { path: '/api/reminders/2', as: 'alice', origin: true, json: { enabled: false } });
    await S('/reminders signed out -> login', { path: '/reminders' });
    await S('/reminders signed out, Accept html', { path: '/reminders', accept: 'text/html' });
    await S('/reminders signed out, Accept json', { path: '/reminders', accept: 'application/json' });
    await S('/reminders expired session', { path: '/reminders', as: 'expired' });

    // ICS feed
    await S('ics feed', { path: `/alice/${alice}.ics` });
    await S('ics HEAD', { path: `/alice/${alice}.ics`, method: 'HEAD' });
    const ics = await S('ics again for etag', { path: `/alice/${alice}.ics` });
    await S('ics If-None-Match -> 304', { path: `/alice/${alice}.ics`, headers: { 'if-none-match': ics.headers.get('etag') } });
    await S('ics upper-case extension', { path: `/alice/${alice}.ICS` });
    await S('ics wrong token', { path: `/alice/${alice}x.ics` });
    await S('ics other user', { path: `/bob/${alice}.ics` });
    await S('ics unknown user', { path: `/nobody/${alice}.ics` });
    await S('ics empty feed (user001)', { path: `/user001/${h.tokens.user001}.ics` });
    await S('ics rotate without origin', { path: '/reminders/ics/regenerate', method: 'POST', as: 'alice' });
    await S('ics rotate signed out', { path: '/reminders/ics/regenerate', method: 'POST', origin: true });
    await S('ics rotate', { path: '/reminders/ics/regenerate', method: 'POST', as: 'alice', origin: true });
    await S('ics old token gone', { path: `/alice/${alice}.ics` });
    const rotated = await S('profile ?calendar=new', { path: '/u/alice?calendar=new', as: 'alice' });
    const fresh = /\/alice\/([A-Za-z0-9_-]{32})\.ics/.exec(rotated.text)?.[1] ?? 'missing';
    await S('ics new token', { path: `/alice/${fresh}.ics` });
    await S('profile without notice', { path: '/u/alice', as: 'alice' });
    await S('other profile ?calendar=new', { path: '/u/bob?calendar=new', as: 'alice' });

    // login
    await S('login unsafe return', { path: '/login?return=//evil.test' });
    await S('login return array', { path: '/login?return=/a&return=/b' });
    const aliceLogin = await login(h, 'login alice', 'alice', { returnTo: '/hot' });
    h.sessions.set('aliceLogin', aliceLogin.session);
    await S('logged-in /reminders', { path: '/reminders', as: 'aliceLogin' });
    await S('logged-in profile', { path: '/u/alice', as: 'aliceLogin' });
    await S('logout', { path: '/logout', method: 'POST', as: 'aliceLogin', origin: true });
    await S('after logout -> login', { path: '/reminders?x=1', as: 'aliceLogin' });
    await S('logout without session', { path: '/logout', method: 'POST', origin: true });
    await S('logout without origin', { path: '/logout', method: 'POST', as: 'bob' });
    const newbie = await login(h, 'login new user', 'newbie', { returnTo: '/u/newbie-user' });
    h.sessions.set('newbie', newbie.session);
    await S('new user profile', { path: '/u/newbie-user', as: 'newbie' });
    await S('new user follows alice by default', { path: '/u/alice', as: 'newbie' });
    const clash = await login(h, 'login username clash', 'clash', { returnTo: '/u/alice-2' });
    h.sessions.set('clash', clash.session);
    await S('clash profile (de)', { path: '/u/alice-2', as: 'clash' });
    const admin = await login(h, 'login admin', 'admin', { returnTo: '/admin' });
    h.sessions.set('adminLogin', admin.session);
    await S('admin via SSO role', { path: '/admin', as: 'adminLogin' });
    await S('callback unknown state', { path: '/auth/callback?code=x&state=bogus' });
    await S('callback without state', { path: '/auth/callback?error=login_required' });
    await login(h, 'login denied', 'alice', { deny: true });
    await S('login replays old state', { path: '/auth/callback?code=code-1&state=bogus2' });

    // search
    await S('search IGDB', { path: '/search?q=hope' });
    await S('search IGDB failure falls back', { path: '/search?q=broken' });
    await S('search empty', { path: '/search' });
    await S('search signed in', { path: '/search?q=Thing', as: 'alice' });
    await S('search quotes', { path: '/search?q=%22quoted%22%20%5C%20game' });
    await S('search repeated q', { path: '/search?q=a&q=b' });
    await S('search no results', { path: '/search?q=zzzzzz' });
    await S('healthz after search', { path: '/healthz' });

    // tentative releases
    await S('tentative calendar', { path: '/?from=2026-11-25&days=40' });
    await S('hot page', { path: '/hot' });
    await S('remind tentative', { path: '/api/reminders/5', as: 'alice', origin: true, json: { enabled: true } });
    await S('profile with tentative', { path: '/u/alice', as: 'alice' });
    await S('ics without tentative', { path: `/alice/${fresh}.ics` });
    for (const id of [4, 60, 61]) await S(`remind ${id}`, { path: `/api/reminders/${id}`, as: 'alice', origin: true, json: { enabled: true } });
    await S('profile upcoming and released', { path: '/u/alice', as: 'alice' });

    // release mails switched off, SSO account linked
    await S('mail panel with account link', { path: '/u/alice', as: 'alice' });
    await S('notifications without origin', { path: '/u/alice/notifications', method: 'POST', as: 'alice' });
    await S('notifications off (empty form)', { path: '/u/alice/notifications', as: 'alice', origin: true, form: '' });
    await S('profile mails off', { path: '/u/alice', as: 'alice' });
    await S('notifications on', { path: '/u/alice/notifications', as: 'alice', origin: true, form: 'enabled=1' });
    await S('notifications unknown user', { path: '/u/nobody/notifications', as: 'alice', origin: true, form: 'enabled=1' });
    await S('notifications signed out', { path: '/u/alice/notifications', origin: true, form: 'enabled=1' });
    await S('notifications unsafe return', { path: '/u/alice/notifications', as: 'alice', origin: true, form: 'enabled=1&return=%2F%2Fevil.test' });

    // silent refresh
    await login(h, 'silent refresh needs login', 'alice', { start: '/auth/refresh', returnTo: '/reminders', silentError: 'login_required' });
    await S('refresh unsafe return', { path: '/auth/refresh?return=%2F%2Fevil.test' });
    const silent = await login(h, 'silent refresh succeeds', 'alice', { start: '/auth/refresh', returnTo: '/u/alice', as: 'alice' });
    h.sessions.set('aliceSilent', silent.session);
    await S('old session replaced by refresh', { path: '/u/alice', as: 'alice' });
    await S('refreshed session works', { path: '/u/alice', as: 'aliceSilent' });
    h.sessions.set('alice', silent.session);

    // filters
    await S('filters default page', { path: '/?from=2026-11-14', as: 'alice' });
    const saved = await S('filters save Switch', { path: '/filters', as: 'alice', origin: true, form: { destination: '/', from: '2026-11-14', platform: 'Switch' } });
    await S('filters restored', { path: saved.location ?? '/', as: 'alice' });
    await S('filters URL override', { path: '/?from=2026-11-14&platform=PlayStation+5', as: 'alice' });
    await S('filters save none', { path: '/filters', as: 'alice', origin: true, form: { destination: '/', from: '2026-11-14' } });
    await S('filters none selected page', { path: '/?from=2026-11-14', as: 'alice' });
    await S('filters empty override', { path: '/?from=2026-11-14&filtered=1', as: 'alice' });
    await S('filters save all', { path: '/filters', as: 'alice', origin: true, form: { destination: '/', all: '1' } });
    await S('filters hot destination', { path: '/filters', as: 'alice', origin: true, form: 'destination=%2Fhot&platform=PC&platform=Switch&option=PC&option=Switch' });
    await S('filters anonymous', { path: '/filters', origin: true, form: { destination: '/' } });
    await S('filters anonymous with platforms', { path: '/filters', origin: true, form: 'destination=%2Fhot&from=2026-11-20&platform=PC&platform=Switch+2' });
    await S('filters without origin', { path: '/filters', as: 'alice', form: { destination: '/' } });
    await S('filters bad destination', { path: '/filters', as: 'alice', origin: true, form: { destination: '//evil.test' } });
    await S('filters unknown platform', { path: '/filters', as: 'alice', origin: true, form: { destination: '/', platform: 'Invalid' } });
    await S('filters bad from', { path: '/filters', as: 'alice', origin: true, form: { destination: '/', from: '2026-02-30' } });
    await S('filters selection outside options', { path: '/filters', as: 'alice', origin: true, form: 'destination=%2F&option=Switch&platform=PC' });
    await S('filters JSON body', { path: '/filters', as: 'alice', origin: true, json: { destination: '/hot', platform: ['PC'] } });
    await S('filters JSON bad platform type', { path: '/filters', as: 'alice', origin: true, json: { destination: '/', platform: [1] } });
    const many = new URLSearchParams({ destination: '/', from: '2026-11-14' });
    for (let i = 0; i < 30; i++) many.append('platform', `Console ${i}`);
    const consoles = await S('filters 30 platforms', { path: '/filters', origin: true, form: many.toString() });
    await S('filters 30 platforms page', { path: consoles.location ?? '/' });
    await S('platform too long', { path: `/?platform=${'x'.repeat(101)}` });
    await S('platform empty', { path: '/?platform=' });

    // admin widget and APIs
    await h.settle();
    for (const as of ['bob', 'aliceExpiredAdmin']) await S(`admin page refused for ${as}`, { path: '/admin', as });
    await S('profile as admin has no widget', { path: '/u/alice', as: 'aliceAdmin' });
    await S('admin page', { path: '/admin', as: 'aliceAdmin' });
    for (const [p, method] of [['/api/popscore', 'GET'], ['/api/popscore/start', 'POST'], ['/api/popscore/cancel', 'POST']]) {
        await S(`${p} signed out`, { path: p, method, origin: true });
        await S(`${p} normal user`, { path: p, method, origin: true, as: 'bob' });
        await S(`${p} expired admin`, { path: p, method, origin: true, as: 'aliceExpiredAdmin' });
    }
    await S('popscore start without origin', { path: '/api/popscore/start', method: 'POST', as: 'aliceAdmin' });
    await S('popscore idle status', { path: '/api/popscore', as: 'aliceAdmin' });
    h.fakes.state.hold = true;
    await S('popscore start', { path: '/api/popscore/start', method: 'POST', as: 'aliceAdmin', origin: true });
    await h.sleep(800);
    await S('popscore running status', { path: '/api/popscore', as: 'aliceAdmin' });
    await S('popscore start while running', { path: '/api/popscore/start', method: 'POST', as: 'aliceAdmin', origin: true });
    await S('admin status while popscore runs', { path: '/api/admin/status', as: 'aliceAdmin' });
    await S('popscore cancel', { path: '/api/popscore/cancel', method: 'POST', as: 'aliceAdmin', origin: true });
    for (let i = 0; i < 100; i++) {
        const status = await (await fetch(`${h.base}/api/popscore`, { headers: { cookie: 'gr_session=sess-admin' } })).json();
        if (!status.running) break;
        await h.sleep(100);
    }
    h.fakes.state.hold = false;
    h.fakes.release();
    await S('popscore canceled status', { path: '/api/popscore', as: 'aliceAdmin' });
    await S('popscore cancel when idle', { path: '/api/popscore/cancel', method: 'POST', as: 'aliceAdmin', origin: true });

    // admin page
    await S('admin signed out -> login', { path: '/admin' });
    await S('admin normal user', { path: '/admin', as: 'bob' });
    await S('calendar for normal user', { path: '/', as: 'bob' });
    await S('calendar for admin', { path: '/', as: 'aliceAdmin' });
    await S('admin page for admin', { path: '/admin', as: 'admin' });
    for (const p of ['/api/admin/status', '/api/admin/status.html']) {
        await S(`${p} signed out`, { path: p });
        await S(`${p} normal`, { path: p, as: 'bob' });
        await S(`${p} admin`, { path: p, as: 'admin' });
    }
    await S('POST /api/admin/status as admin', { path: '/api/admin/status', method: 'POST', as: 'admin', origin: true });
    await S('/api/admin/unknown as admin', { path: '/api/admin/unknown', as: 'admin' });
    await S('/api/admin/unknown signed out', { path: '/api/admin/unknown' });

    // people.test.js: profiles and follows -----------------------------------------------------
    await S('public profile signed out', { path: '/u/bob' });
    await S('people signed out -> login', { path: '/people' });
    await S('bob as alice', { path: '/u/bob', as: 'alice' });
    await S('follow bob', { path: '/u/bob/follow', as: 'alice', origin: true, form: 'enabled=1&return=%2Fpeople' });
    await S('bob followed', { path: '/u/bob', as: 'alice' });
    await S('people page', { path: '/people', as: 'alice' });
    await S('people page as bob', { path: '/people', as: 'bob' });
    await S('follow yourself', { path: '/u/alice/follow', as: 'alice', origin: true, form: 'enabled=1' });
    await S('follow unknown', { path: '/u/nobody/follow', as: 'alice', origin: true, form: 'enabled=1' });
    await S('follow signed out', { path: '/u/bob/follow', origin: true, form: 'enabled=1' });
    await S('follow without return', { path: '/u/user005/follow', as: 'alice', origin: true, form: 'enabled=1' });
    await S('unfollow', { path: '/u/user005/follow', as: 'alice', origin: true, form: 'enabled=0' });
    await S('unknown profile', { path: '/u/nobody', as: 'alice' });
    await S('own profile, friends', { path: '/u/alice', as: 'alice' });
    await S('remind game 2 again', { path: '/api/reminders/2', as: 'alice', origin: true, json: { enabled: true } });
    await S('own profile, shared', { path: '/u/alice', as: 'alice' });
    await S('bob, followed by you and bob', { path: '/u/bob', as: 'alice' });
    await S('bob own', { path: '/u/bob', as: 'bob' });
    await S('alice as bob', { path: '/u/alice', as: 'bob' });
    await S('profile trailing slash, upper case', { path: '/U/alice/', as: 'alice' });
    await S('profile encoded username', { path: '/u/%61lice' });
    await S('profile bad encoding', { path: '/u/%E0%A4%A' });

    // events
    await S('events list', { path: '/events' });
    await S('events older', { path: '/events?older=1' });
    await S('events signed in (de default)', { path: '/events', as: 'alice' });
    for (const slug of ['the-game-awards-2026', 'xbox-live', 'nintendo-direct-nov', 'sgf-2027', 'state-of-play-oct', 'pc-gaming-show-2026', 'tgs-2026', 'nope']) {
        await S(`event ${slug}`, { path: `/events/${slug}` });
    }
    await S('event signed in', { path: '/events/the-game-awards-2026', as: 'dave' });
    await S('event month view', { path: '/events/the-game-awards-2026?layout=month' });
    await S('event HEAD', { path: '/events/xbox-live', method: 'HEAD' });
    const events = await S('events for etag', { path: '/events' });
    await S('events If-None-Match -> 304', { path: '/events', headers: { 'if-none-match': events.headers.get('etag') } });
    await S('events If-None-Match other', { path: '/events', headers: { 'if-none-match': 'W/"nope"' } });

    // languages
    await S('hot as carol (de)', { path: '/hot', as: 'carol' });
    await S('hot as alice (default de)', { path: '/hot', as: 'alice' });
    await S('hot as dave (en)', { path: '/hot', as: 'dave' });
    await S('hot signed out', { path: '/hot' });

    // unsubscribe
    const token = email => unsubscribeToken(h.salt, email);
    const unsub = `/unsubscribe/alice/${token('alice@example.test')}`;
    await S('unsubscribe page', { path: unsub });
    await S('unsubscribe page HEAD', { path: unsub, method: 'HEAD' });
    await S('unsubscribe wrong token', { path: '/unsubscribe/alice/wrong' });
    await S('unsubscribe other user', { path: `/unsubscribe/bob/${token('alice@example.test')}` });
    await S('unsubscribe user without email', { path: `/unsubscribe/noemail/${token('')}` });
    await S('unsubscribe de user page', { path: `/unsubscribe/carol/${token('carol@example.test')}` });
    await S('unsubscribe one-click POST', { path: unsub, form: 'List-Unsubscribe=One-Click' });
    await S('unsubscribe page when off', { path: unsub });
    await S('unsubscribe POST wrong token', { path: '/unsubscribe/alice/wrong', form: 'List-Unsubscribe=One-Click' });
    await S('unsubscribe POST signed in other user', { path: `/unsubscribe/dave/${token('dave@example.test')}`, as: 'alice', origin: 'https://mail.example.test', form: '' });

    // mail settings and admins
    await S('notifications back on', { path: '/u/alice/notifications', as: 'alice', origin: true, form: 'enabled=1' });
    await S('own mail settings', { path: '/u/alice', as: 'alice' });
    await S('no mail settings on others', { path: '/u/bob', as: 'alice' });
    await S('notifications for others refused', { path: '/u/bob/notifications', as: 'alice', origin: true, form: 'enabled=0' });
    await S('admin sees mail settings', { path: '/u/alice', as: 'bobAdmin' });
    await S('admin sees user without email', { path: '/u/noemail', as: 'bobAdmin' });
    await S('admin turns mails off', { path: '/u/alice/notifications', as: 'bobAdmin', origin: true, form: 'enabled=0&return=%2Fu%2Falice' });
    await S('owner turns mails on', { path: '/u/alice/notifications', as: 'alice', origin: true, form: 'enabled=1' });

    // mail toggle API
    const api = (name, user, body, opts = {}) => S(name, { path: `/api/users/${user}/notifications`, method: 'POST', origin: true, headers: json, body: typeof body === 'string' ? body : JSON.stringify(body), ...opts });
    await api('api signed out', 'alice', { enabled: false });
    await api('api without origin', 'alice', { enabled: false }, { as: 'alice', origin: false });
    await api('api non-boolean', 'alice', { enabled: 'no' }, { as: 'alice' });
    await api('api other user', 'bob', { enabled: false }, { as: 'alice' });
    await api('api unknown user', 'nobody', { enabled: false }, { as: 'alice' });
    await api('api off', 'alice', { enabled: false }, { as: 'alice' });
    await api('api admin on', 'alice', { enabled: true }, { as: 'bobAdmin' });
    await api('api form body', 'alice', 'enabled=true', { as: 'alice', headers: { 'content-type': 'application/x-www-form-urlencoded' } });
    await api('api malformed JSON', 'alice', '{"enabled":', { as: 'alice', compareBody: false });
    await api('api JSON array', 'alice', '[true]', { as: 'alice' });
    await api('api too large', 'alice', JSON.stringify({ enabled: true, pad: 'x'.repeat(5000) }), { as: 'alice' });
    await S('mail API page attributes', { path: '/u/alice', as: 'alice' });

    // followers and friends
    await S('followers modal own', { path: '/u/bob', as: 'bob' });
    await S('followers count for others', { path: '/u/bob', as: 'alice' });
    await S('followers for admins', { path: '/u/bob', as: 'aliceAdmin' });
    for (const friend of ['carol', 'dave']) {
        await S(`follow ${friend}`, { path: `/u/${friend}/follow`, as: 'alice', origin: true, form: 'enabled=1' });
        await S(`${friend} reminds game 1`, { path: '/api/reminders/1', as: friend, origin: true, json: { enabled: true } });
    }
    await S('several friends on a game', { path: '/hot', as: 'alice' });
    await S('several friends on the calendar', { path: '/?from=2026-11-14', as: 'alice' });
    await S('alice reminds old hit', { path: '/api/reminders/70', as: 'alice', origin: true, json: { enabled: true } });
    await S('bob reminds old hit', { path: '/api/reminders/70', as: 'bob', origin: true, json: { enabled: true } });
    await S('tracked by friends only upcoming', { path: '/u/alice', as: 'alice' });

    // views
    const view = (name, scope, v, as, back = '/u/alice') => S(name, { path: '/view', as, origin: true, form: `scope=${scope}&view=${v}&return=${encodeURIComponent(back)}` });
    await view('view unknown', 'profile', 'sideways', 'alice');
    await view('view profile month', 'profile', 'month', 'alice');
    await S('profile month view', { path: '/u/alice', as: 'alice' });
    await S('calendar still cards', { path: '/?from=2026-11-14', as: 'alice' });
    await view('view discovery month', 'discovery', 'month', 'alice', '/?from=2026-11-14&layout=grid&x=1');
    await S('calendar month view', { path: '/?from=2026-11-14', as: 'alice' });
    await S('calendar one-off grid', { path: '/?from=2026-11-14&layout=grid', as: 'alice' });
    await S('hot month view', { path: '/hot', as: 'alice' });
    await S('hot month page 2027-03', { path: '/hot?m_hot=2027-03', as: 'alice' });
    await view('view signed out cookie', 'discovery', 'month', null, '/hot');
    await view('view unsafe return', 'discovery', 'grid', null, '//evil.test');
    await view('view return only layout', 'discovery', 'grid', null, '/?layout=month');
    await S('hot with view cookie', { path: '/hot', cookie: 'gr_view_discovery=month; gr_view_profile=month' });
    await S('profile with view cookie', { path: '/u/bob', cookie: 'gr_view_profile=month' });
    await S('bad view cookie', { path: '/hot', cookie: 'gr_view_discovery=sideways' });
    await S('malformed cookie encoding', { path: '/hot', cookie: 'gr_view_discovery=%E0%A4%A' });

    // month paging
    await S('remind January Thing', { path: '/api/reminders/80', as: 'alice', origin: true, json: { enabled: true } });
    for (const month of ['', '?m_tracked=2026-12', '?m_tracked=2027-01', '?m_tracked=2027-05', '?m_tracked=2026-11&x=1']) {
        await S(`profile months ${month || 'current'}`, { path: `/u/alice${month}`, as: 'alice' });
    }
    for (const from of ['2026-02-01', '2026-08-01', '2026-11-01', '2027-02-10']) await S(`month grid ${from}`, { path: `/?from=${from}`, as: 'alice' });
    for (const id of [300, 301, 302]) await S(`remind ${id}`, { path: `/api/reminders/${id}`, as: 'alice', origin: true, json: { enabled: true } });
    await S('calendar month fits days', { path: '/?from=2026-11-14', as: 'alice' });
    await S('profile month fixed days', { path: '/u/alice?m_tracked=2026-11', as: 'alice' });
    await view('view profile grid again', 'profile', 'grid', 'alice');
    await view('view discovery grid again', 'discovery', 'grid', 'alice', '/');

    // card calendar paging and query edge cases
    for (const path of ['/?from=2026-11-10', '/?from=2026-12-20', '/?from=2026-11-14', '/?from=2026-11-20', '/?from=2027-05-01', '/?from=2026-10-01',
        '/?days=abc', '/?days=0', '/?days=100', '/?days=7&from=2027-01-04', '/?days=3x', '/?days=-5', '/?from=2026-13-45', '/?from=2026-11-14&from=2026-11-15',
        '/?from=2026-12-31&days=1&all=1', '/?from=2026-12-31&all=1', '/?layout=month', '/?layout=month&from=2027-02-10&platform=Xbox+Series+X',
        '/?layout=sideways', '/?layout=month&layout=grid', '/hot?layout=month&m_hot=2027-03', '/hot?platform=PC&platform=Switch', '/hot?filtered=1',
        '/?filtered=1&platform=PC&platform=Switch%202', '/?filtered=2', '/?from=2026-11-14&q=%ZZ', '/hot?m_hot=1999-01&layout=month']) {
        await S(`calendar ${path}`, { path });
    }

    // details.test.js: game modal and video previews
    await S('detail from IGDB', { path: '/games/1/detail' });
    await S('detail cached', { path: '/games/1/detail' });
    await S('detail cached in fixture', { path: '/games/2/detail' });
    await S('detail stale refetched', { path: '/games/6/detail' });
    await S('detail IGDB failure', { path: '/games/7/detail' });
    await S('detail IGDB empty', { path: '/games/8/detail' });
    await S('detail unknown', { path: '/games/999/detail' });
    await S('detail non-numeric', { path: '/games/abc/detail' });
    await S('detail fractional', { path: '/games/1.5/detail' });
    await S('detail signed in', { path: '/games/1/detail', as: 'alice' });
    await S('detail tentative (de user)', { path: '/games/5/detail', as: 'carol' });
    await S('detail search result', { path: '/games/50/detail' });
    await S('hot page CSP and dialog', { path: '/hot' });
    await S('video preview', { path: '/yt/abcDEF12345.jpg' });
    await S('video preview cached', { path: '/yt/abcDEF12345.jpg' });
    await S('video preview HEAD', { path: '/yt/abcDEF12345.jpg', method: 'HEAD' });
    await S('video preview traversal', { path: '/yt/..%2F..%2Fetc.jpg' });
    await S('video preview upstream 404', { path: '/yt/missing12345.jpg' });
    await S('video preview too short', { path: '/yt/short.jpg' });
    await S('video preview wrong extension', { path: '/yt/abcDEF12345.png' });

    // final state
    await S('healthz at the end', { path: '/healthz' });
    await S('admin status at the end', { path: '/api/admin/status', as: 'admin' });
    await S('people at the end', { path: '/people', as: 'newbie' });
}
