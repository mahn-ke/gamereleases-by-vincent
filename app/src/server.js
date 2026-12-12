import path from 'node:path';
import { timingSafeEqual } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import express from 'express';
import { safeReturnPath } from './auth.js';
import { buildCalendar } from './ics.js';
import { unsubscribeToken } from './unsubscribe.js';
import { translator } from './i18n.js';
import { isShowcase } from './events.js';
import { addDays, dayInZone, estimateStart, isDay, timestampInZone } from './time.js';
import { adminPage, adminStatusFragment, calendarPage, eventPage, eventsPage, hotPage, messagePage, peoplePage, profilePage, searchPage, unsubscribePage, gameDetailFragment } from './views.js';

const PUBLIC_DIR = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'public');
const SESSION_COOKIE = 'gr_session';
const SESSION_TTL_SECONDS = 30 * 24 * 60 * 60;
const CALENDAR_DAYS = 14;
const EVENT_LOOKBACK_DAYS = 400;
const RECENT_EVENT_DAYS = 7;
const VIEWS = new Set(['grid', 'month']);
const DETAILS_MAX_AGE_SECONDS = 24 * 60 * 60;
const THUMBNAIL_CACHE_SIZE = 300;
const VIEW_COOKIE_SECONDS = 365 * 24 * 60 * 60;

// Google Calendar subscribes to public feeds via ?cid=; it takes the webcal:// form of the URL
export function googleCalendarUrl(icsUrl) {
    return `https://calendar.google.com/calendar/r?cid=${encodeURIComponent(icsUrl.replace(/^https?:/, 'webcal:'))}`;
}

function parseCookies(header = '') {
    const cookies = {};
    for (const part of header.split(';')) {
        const index = part.indexOf('=');
        if (index > 0) cookies[part.slice(0, index).trim()] = decodeURIComponent(part.slice(index + 1).trim());
    }
    return cookies;
}

function sameToken(a, b) {
    const left = Buffer.from(String(a));
    const right = Buffer.from(String(b));
    return left.length === right.length && timingSafeEqual(left, right);
}

function platformsFrom(queryValue) {
    const values = [].concat(queryValue ?? []);
    if (values.length > 1000 || values.some(p => typeof p !== 'string' || !p.length || p.length > 100)) {
        const error = new Error('Invalid platform selection');
        error.status = 400;
        throw error;
    }
    return [...new Set(values)];
}

export function createApp({ config, store, igdb, auth, popscore = null, sync = null, events = null, log = console, clock = () => new Date(), fetch: fetchImpl = globalThis.fetch }) {
    const app = express();
    const secureCookies = config.baseUrl.startsWith('https://');
    app.disable('x-powered-by');
    app.set('trust proxy', true);
    app.set('query parser', text => {
        const parsed = {};
        // Express passes null without a query string; Node 26 would parse that as a parameter named "null"
        for (const [key, value] of new URLSearchParams(text ?? '')) {
            if (Object.hasOwn(parsed, key)) parsed[key] = [].concat(parsed[key], value);
            else Object.defineProperty(parsed, key, { value, writable: true, enumerable: true });
        }
        return parsed;
    });

    app.use((req, res, next) => {
        res.set({
            'Content-Security-Policy': "default-src 'self'; img-src 'self' https://images.igdb.com data:; frame-src https://www.youtube-nocookie.com; style-src 'self'; script-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'",
            'X-Content-Type-Options': 'nosniff',
            'Referrer-Policy': 'same-origin',
        });
        next();
    });
    app.use('/static', express.static(PUBLIC_DIR, { maxAge: '1h' }));
    app.use(express.json({ limit: '4kb' }));
    app.use(express.urlencoded({ extended: false, limit: '128kb', parameterLimit: 4000 }));

    app.use((req, res, next) => {
        req.sessionId = parseCookies(req.headers.cookie)[SESSION_COOKIE] || null;
        req.user = store.getSessionUser(req.sessionId);
        req.isAdmin = Boolean(req.user && req.user.admin_until > Date.now() / 1000);
        if (req.user || req.path === '/reminders' || req.path === '/people') res.set('Cache-Control', 'private, no-store');
        next();
    });

    // State-changing requests must come from our own pages
    app.use((req, res, next) => {
        if (['GET', 'HEAD', 'OPTIONS'].includes(req.method)) return next();
        // Unsubscribe links are authorized by their token, and mail clients' one-click POSTs (RFC 8058) send no Origin
        if (req.path.startsWith('/unsubscribe/')) return next();
        if (req.get('origin') !== config.baseUrl) return res.status(403).type('text').send('Cross-origin request refused');
        next();
    });

    // Signed-in users see their SSO language (or the configured default), everyone else English
    const translatorFor = user => translator(user ? (user.locale || config.defaultUserLocale) : 'en');

    const context = (req, extra = {}) => {
        const today = dayInZone(clock(), config.timeZone);
        const lastSync = store.getMeta('last_sync');
        const allPlatforms = store.allPlatforms();
        const filterOverride = Object.hasOwn(req.query, 'platform') || req.query.filtered === '1';
        const platforms = filterOverride ? platformsFrom(req.query.platform) : store.platformPreferences(req.user?.id, allPlatforms);
        const cookies = parseCookies(req.headers.cookie);
        const viewOf = scope => {
            const saved = req.user ? req.user[`view_${scope}`] : cookies[`gr_view_${scope}`];
            return VIEWS.has(saved) ? saved : 'grid';
        };
        // ?layout= shows another view once without changing the saved preference
        const override = VIEWS.has(req.query.layout) ? req.query.layout : null;
        return {
            views: { profile: viewOf('profile'), discovery: override ?? viewOf('discovery') },
            t: translatorFor(req.user),
            user: req.user,
            friendsByGame: store.friendsByGame(req.user?.id ?? null),
            isAdmin: req.isAdmin,
            today,
            from: today,
            path: req.originalUrl,
            query: req.query,
            basePath: req.path,
            platforms,
            filterOverride,
            allPlatforms,
            showFilters: true,
            syncNote: lastSync ? null : translatorFor(req.user)(igdb.configured ? 'firstSyncRunning' : 'igdbNotConfigured'),
            ...extra,
        };
    };

    // Pages go straight to the SSO login and come back afterwards
    const requireUser = (req, res, messageKey = 'logInForReminders') => {
        if (req.user) return true;
        if (auth.configured && req.method === 'GET') {
            res.redirect(302, `/login?return=${encodeURIComponent(safeReturnPath(req.originalUrl))}`);
            return false;
        }
        const ctx = context(req, { view: 'reminders', showFilters: false });
        res.status(401).send(messagePage(ctx, ctx.t('logInRequired'), ctx.t(messageKey), 401));
        return false;
    };
    const message = (req, res, status, titleKey, textKey, extra = {}) => {
        const ctx = context(req, { view: null, showFilters: false, ...extra });
        return res.status(status).send(messagePage(ctx, ctx.t(titleKey), ctx.t(textKey)));
    };
    const icsUrlFor = user => `${config.baseUrl}/${encodeURIComponent(user.username)}/${user.ics_token}.ics`;

    app.get('/healthz', (req, res) => {
        res.json({ ok: true, lastSync: store.getMeta('last_sync'), lastEventSync: store.getMeta('last_event_sync'), igdb: igdb.configured, sso: auth.configured });
    });

    app.post('/filters', (req, res) => {
        const destination = req.body?.destination;
        if (!['/', '/hot'].includes(destination) || (req.body.from && !isDay(req.body.from))) return res.status(400).send('Invalid filter destination');
        const catalog = store.allPlatforms();
        const options = req.body.option == null ? catalog : platformsFrom(req.body.option);
        const selected = req.body.all === '1' ? options : platformsFrom(req.body.platform);
        if (options.some(p => !catalog.includes(p)) || selected.some(p => !options.includes(p))) return res.status(400).send('Unknown platform');
        if (req.user) store.savePlatformPreferences(req.user.id, options, selected);
        const query = new URLSearchParams();
        if (req.body.from) query.set('from', req.body.from);
        if (!req.user) {
            query.set('filtered', '1');
            for (const platform of selected) query.append('platform', platform);
        }
        res.redirect(303, `${destination}${query.size ? `?${query}` : ''}`);
    });

    app.get('/', (req, res) => {
        const ctx = context(req, { view: 'calendar' });
        if (isDay(req.query.from)) ctx.from = req.query.from;
        if (ctx.views.discovery === 'month') {
            // The whole month around the chosen day
            const first = `${ctx.from.slice(0, 7)}-01`;
            const last = addDays(`${addDays(first, 31).slice(0, 7)}-01`, -1);
            // Estimates are stored on their period's end but shown on its first day, so look up to a year ahead
            const releases = store.releasesBetween(first, addDays(first, 366), { userId: req.user?.id ?? null, platforms: ctx.platforms })
                .filter(game => (game.precision ?? 'day') === 'day' ? game.day <= last : estimateStart(game.precision, game.day).slice(0, 7) === first.slice(0, 7));
            return res.send(calendarPage(ctx, releases, { month: first }));
        }
        const days = Math.min(62, Math.max(1, Number.parseInt(req.query.days, 10) || CALENDAR_DAYS));
        const releases = store.releasesBetween(ctx.from, addDays(ctx.from, days - 1), { userId: req.user?.id ?? null, platforms: ctx.platforms });
        res.send(calendarPage(ctx, releases, { days, showAll: req.query.all === '1', firstDay: store.firstReleaseDay(), lastDay: store.lastReleaseDay() }));
    });

    // Card or month view, saved per account (or in a cookie when signed out), separately for
    // profiles and for discovery pages (Calendar, Hot, events)
    app.post('/view', (req, res) => {
        const scope = req.body?.scope;
        const view = req.body?.view;
        if (!['profile', 'discovery'].includes(scope) || !VIEWS.has(view)) return res.status(400).type('text').send('Unknown view');
        if (req.user) store.setViewPreference(req.user.id, scope, view);
        else res.cookie(`gr_view_${scope}`, view, { httpOnly: true, secure: secureCookies, sameSite: 'lax', path: '/', maxAge: VIEW_COOKIE_SECONDS * 1000 });
        const back = safeReturnPath(req.body?.return).replace(/([?&])layout=[^&]*&?/, '$1').replace(/[?&]$/, '');
        res.redirect(303, back || '/');
    });

    app.get('/hot', (req, res) => {
        const ctx = context(req, { view: 'hot' });
        ctx.title = ctx.t('hot');
        const releases = store.hotReleases(ctx.today, addDays(ctx.today, config.syncDaysAhead), { userId: req.user?.id ?? null, platforms: ctx.platforms });
        res.send(hotPage({ ...ctx, from: null }, releases));
    });

    app.get('/search', async (req, res) => {
        const q = typeof req.query.q === 'string' ? req.query.q.trim().slice(0, 100) : '';
        const ctx = context(req, { view: 'search', showFilters: false, from: null });
        ctx.title = ctx.t('search');
        let ids = [];
        let error = null;
        if (q) {
            try {
                if (igdb.configured) {
                    const games = await igdb.search(q);
                    store.upsertGames(games);
                    popscore?.requestCold();
                    ids = games.map(game => game.id);
                } else {
                    ids = store.searchLocal(q);
                }
            } catch (err) {
                log.error('Search failed:', err.message);
                error = ctx.t('searchFailed');
                ids = store.searchLocal(q);
            }
        }
        res.send(searchPage(ctx, store.gamesByIds(ids, req.user?.id ?? null, ctx.today), { q, error }));
    });

    // The reminders page moved into the profile; old links (mails, bookmarks) land there
    app.get('/reminders', (req, res) => {
        if (!requireUser(req, res)) return;
        res.redirect(302, `/u/${encodeURIComponent(req.user.username)}`);
    });

    // Profile mail toggle: your own, or anyone's for admins
    app.post('/u/:username/notifications', (req, res) => {
        if (!requireUser(req, res)) return;
        const target = store.getUserByUsername(req.params.username);
        if (!target) return res.status(404).type('text').send('Unknown user');
        if (target.id !== req.user.id && !req.isAdmin) return res.status(403).type('text').send('Only admins can change other users\' mails');
        store.setEmailNotifications(target.id, req.body?.enabled === '1');
        res.redirect(303, safeReturnPath(req.body?.return || `/u/${encodeURIComponent(target.username)}`));
    });

    // The same toggle as JSON, for saving without a page reload
    app.post('/api/users/:username/notifications', (req, res) => {
        res.set('Cache-Control', 'no-store');
        if (!req.user) return res.status(401).json({ error: 'Log in required' });
        const target = store.getUserByUsername(req.params.username);
        if (!target) return res.status(404).json({ error: 'Unknown user' });
        if (target.id !== req.user.id && !req.isAdmin) return res.status(403).json({ error: 'Only admins can change other users\' mails' });
        if (typeof req.body?.enabled !== 'boolean') return res.status(400).json({ error: 'enabled must be true or false' });
        store.setEmailNotifications(target.id, req.body.enabled);
        res.json({ username: target.username, enabled: req.body.enabled });
    });

    // Admin page: sync state and progress, row counts and the popularity refresh
    const systemStatus = () => {
        const at = value => timestampInZone(value, config.timeZone);
        const syncState = sync?.status() ?? { configured: igdb.configured, running: false, progress: null, lastSync: store.getMeta('last_sync'), lastResult: null, lastError: null, nextRun: null };
        const eventState = events?.status() ?? { configured: igdb.configured, running: false, progress: null, lastSync: store.getMeta('last_event_sync') };
        return {
            sync: { ...syncState, lastSync: at(syncState.lastSync), nextRun: at(syncState.nextRun),
                progress: syncState.progress && { ...syncState.progress, startedAt: at(syncState.progress.startedAt) },
                lastError: syncState.lastError && { ...syncState.lastError, at: at(syncState.lastError.at) } },
            events: { ...eventState, lastSync: at(eventState.lastSync) },
            counts: store.systemCounts(),
            sso: auth.configured,
            uptimeSeconds: Math.round(process.uptime()),
        };
    };
    app.get('/admin', (req, res) => {
        if (!requireUser(req, res)) return;
        if (!req.isAdmin) return message(req, res, 403, 'adminOnly', 'adminOnlyText', { view: 'admin' });
        const ctx = context(req, { view: 'admin', showFilters: false, from: null });
        ctx.title = ctx.topTitle = ctx.t('admin');
        res.send(adminPage(ctx, systemStatus(), popscore?.status() ?? null));
    });
    app.use('/api/admin', (req, res, next) => {
        res.set('Cache-Control', 'no-store');
        if (!req.user) return res.status(401).json({ error: 'Log in required' });
        if (!req.isAdmin) return res.status(403).json({ error: 'Realm administration role required; log in again if your role or token changed.' });
        next();
    });
    app.get('/api/admin/status', (req, res) => res.json(systemStatus()));
    // The status panels as HTML, polled by the admin page
    app.get('/api/admin/status.html', (req, res) => res.type('html').send(adminStatusFragment(systemStatus())));

    app.use('/api/popscore', (req, res, next) => {
        res.set('Cache-Control', 'no-store');
        if (!req.user) return res.status(401).json({ error: 'Log in required' });
        if (!req.isAdmin) return res.status(403).json({ error: 'Realm administration role required; log in again if your role or token changed.' });
        if (!popscore) return res.status(503).json({ error: 'Popularity refresh is unavailable' });
        next();
    });
    app.get('/api/popscore', (req, res) => res.json(popscore.status()));
    app.post('/api/popscore/start', (req, res) => {
        const result = popscore.refresh();
        if (result === 'unavailable') return res.status(503).json({ error: 'IGDB is not configured' });
        res.status(result === 'running' ? 409 : 202).json(popscore.status());
    });
    app.post('/api/popscore/cancel', (req, res) => {
        popscore.cancel();
        res.status(202).json(popscore.status());
    });

    app.post('/reminders/ics/regenerate', (req, res) => {
        if (!requireUser(req, res)) return;
        store.regenerateIcsToken(req.user.id);
        res.redirect(303, `/u/${encodeURIComponent(req.user.username)}?calendar=new`);
    });

    app.post('/api/reminders/:gameId', (req, res) => {
        if (!req.user) return res.status(401).json({ error: 'Log in required' });
        const gameId = Number(req.params.gameId);
        if (!Number.isInteger(gameId) || !store.gameExists(gameId)) return res.status(404).json({ error: 'Unknown game' });
        const enabled = req.body?.enabled === true;
        const count = store.setReminder(req.user.id, gameId, enabled);
        res.json({ gameId, reminded: enabled, count });
    });

    app.get('/events', (req, res) => {
        const ctx = context(req, { view: 'events', showFilters: false, from: null });
        ctx.title = ctx.t('events');
        // Current and upcoming events plus the last week; ?older=1 adds everything synced (400 days)
        const nowUnix = Math.floor(clock().getTime() / 1000);
        const showOlder = req.query.older === '1';
        const recentSince = nowUnix - RECENT_EVENT_DAYS * 86400;
        const all = store.listEvents(nowUnix - EVENT_LOOKBACK_DAYS * 86400).filter(event => isShowcase(event.name));
        const recent = event => !event.start_time || (event.end_time ?? event.start_time) >= recentSince;
        res.send(eventsPage(ctx, showOlder ? all : all.filter(recent), {
            nowUnix, showOlder, olderCount: all.filter(event => !recent(event)).length,
            configured: igdb.configured, synced: Boolean(store.getMeta('last_event_sync')),
        }));
    });

    app.get('/events/:slug', (req, res) => {
        const event = store.getEvent(req.params.slug);
        if (!event || !isShowcase(event.name)) return message(req, res, 404, 'eventNotFound', 'eventUnknown', { view: 'events' });
        const ctx = context(req, { view: 'events', title: event.name, showFilters: false, from: null });
        ctx.topTitle = ctx.t('events');
        res.send(eventPage(ctx, event, store.eventGames(event.id, req.user?.id ?? null, ctx.today), { nowUnix: Math.floor(clock().getTime() / 1000) }));
    });

    // Profiles show what someone tracks, so they are only visible to signed-in users of this server
    app.get('/people', (req, res) => {
        if (!requireUser(req, res, 'logInForPeople')) return;
        const ctx = context(req, { view: 'people', showFilters: false, from: null });
        ctx.title = ctx.t('people');
        res.send(peoplePage(ctx, store.users(req.user.id)));
    });

    // Profiles are public; following and your own settings need a login
    app.get('/u/:username', (req, res) => {
        const viewerId = req.user?.id ?? null;
        const profile = store.profile(req.params.username, viewerId);
        if (!profile) return message(req, res, 404, 'notFound', 'noSuchUser', { view: 'people' });
        const own = viewerId === profile.id;
        const ctx = context(req, { view: own ? 'profile' : 'people', title: profile.username, showFilters: false, from: null });
        ctx.topTitle = ctx.t(own ? 'myProfile' : 'people');
        const icsUrl = own ? icsUrlFor(req.user) : null;
        const games = store.profileGames(profile.id, viewerId, ctx.today);
        const following = store.following(profile.id);
        // Own profile: games shared with each person you follow; someone else's: games you both follow
        const shared = (own ? following : req.user ? [req.user] : []).map(person => {
            const theirs = new Set(store.userReminders(person.id, ctx.today).map(game => game.id));
            return { person, games: games.filter(game => theirs.has(game.id)) };
        });
        // Mail settings: your own, or anyone's for admins (who edit the address in Keycloak's admin console)
        const mailUser = own || req.isAdmin ? store.getUserByUsername(profile.username) : null;
        const profilePath = `/u/${encodeURIComponent(profile.username)}`;
        res.send(profilePage(ctx, profile, games, {
            own,
            following,
            shared,
            mailUser,
            accountUrl: own && auth.configured ? auth.accountUrl(profilePath) : null,
            adminUrl: !own && mailUser && auth.configured ? auth.adminUserUrl(mailUser.sub) : null,
            calendarRegenerated: own && req.query.calendar === 'new',
            // Who follows someone is only visible to them and to admins
            followers: own || req.isAdmin ? store.followers(profile.id) : null,
            icsUrl,
            googleCalendarUrl: icsUrl ? googleCalendarUrl(icsUrl) : null,
        }));
    });

    app.post('/u/:username/follow', (req, res) => {
        if (!requireUser(req, res, 'logInToFollow')) return;
        const target = store.getUserByUsername(req.params.username);
        if (!target) return res.status(404).type('text').send('Unknown user');
        if (target.id === req.user.id) return res.status(400).type('text').send('You cannot follow yourself');
        store.setFollow(req.user.id, target.id, req.body?.enabled === '1');
        res.redirect(303, safeReturnPath(req.body?.return || `/u/${encodeURIComponent(target.username)}`));
    });

    const unsubscribeUser = req => {
        const user = store.getUserByUsername(req.params.username);
        if (!user?.email || !sameToken(unsubscribeToken(store.unsubscribeSalt(), user.email), req.params.token)) return null;
        return user;
    };
    const unsubscribeContext = (req, user) => ({ ...context(req, { view: null, showFilters: false, from: null }), t: translatorFor(user ?? req.user), title: translatorFor(user ?? req.user)('unsubscribe') });
    const invalidLink = (req, res) => {
        const ctx = unsubscribeContext(req);
        res.status(404).send(messagePage(ctx, ctx.t('linkInvalid'), ctx.t('unsubscribeInvalid')));
    };

    // No login needed: the link from the mail carries a token that never expires
    app.get('/unsubscribe/:username/:token', (req, res) => {
        res.set({ 'Cache-Control': 'no-store', 'Referrer-Policy': 'no-referrer' });
        const user = unsubscribeUser(req);
        if (!user) return invalidLink(req, res);
        res.send(unsubscribePage(unsubscribeContext(req, user), user, { action: req.originalUrl, done: false }));
    });

    app.post('/unsubscribe/:username/:token', (req, res) => {
        res.set({ 'Cache-Control': 'no-store', 'Referrer-Policy': 'no-referrer' });
        const user = unsubscribeUser(req);
        if (!user) return invalidLink(req, res);
        store.setEmailNotifications(user.id, false);
        res.send(unsubscribePage(unsubscribeContext(req, user), user, { done: true }));
    });

    // Game modal: details are fetched from IGDB on first view and refreshed daily; stale or missing
    // details are shown when IGDB is unreachable
    app.get('/games/:id/detail', async (req, res) => {
        const id = Number(req.params.id);
        const ctx = context(req, { view: null, showFilters: false, from: null });
        const game = Number.isInteger(id) ? store.gamesByIds([id], req.user?.id ?? null, ctx.today)[0] : null;
        if (!game) return res.status(404).type('text').send('Unknown game');
        let details = store.gameDetails(id);
        if (igdb.configured && (!details || details.fetchedAt < Date.now() / 1000 - DETAILS_MAX_AGE_SECONDS)) {
            try {
                const fresh = await igdb.gameDetails(id);
                if (fresh) {
                    store.saveGameDetails(id, fresh);
                    details = fresh;
                }
            } catch (error) {
                log.warn(`Fetching details for game ${id} failed:`, error.message);
            }
        }
        res.send(gameDetailFragment(ctx, game, details));
    });

    // YouTube preview images through this server, so opening a modal doesn't contact Google;
    // the player itself only loads after clicking play
    const thumbnails = new Map();
    app.get('/yt/:id.jpg', async (req, res) => {
        const id = req.params.id;
        if (!/^[\w-]{6,20}$/.test(id)) return res.status(404).end();
        let image = thumbnails.get(id);
        if (!image) {
            try {
                const response = await fetchImpl(`https://i.ytimg.com/vi/${id}/hqdefault.jpg`);
                if (!response.ok) return res.status(404).end();
                image = Buffer.from(await response.arrayBuffer());
            } catch (error) {
                log.warn('Fetching a video preview failed:', error.message);
                return res.status(502).end();
            }
            thumbnails.set(id, image);
            if (thumbnails.size > THUMBNAIL_CACHE_SIZE) thumbnails.delete(thumbnails.keys().next().value);
        }
        res.set({ 'Content-Type': 'image/jpeg', 'Cache-Control': 'public, max-age=86400' }).send(image);
    });

    app.get('/login', async (req, res, next) => {
        if (!auth.configured) return message(req, res, 503, 'loginUnavailable', 'ssoNotConfigured');
        try {
            res.redirect(302, await auth.loginUrl(safeReturnPath(req.query.return)));
        } catch (error) {
            next(error);
        }
    });

    // Re-reads the SSO profile (e.g. a changed email) without a login screen
    app.get('/auth/refresh', async (req, res, next) => {
        const returnTo = safeReturnPath(req.query.return);
        if (!auth.configured) return res.redirect(302, returnTo);
        try {
            res.redirect(302, await auth.loginUrl(returnTo, { silent: true }));
        } catch (error) {
            next(error);
        }
    });

    app.get('/auth/callback', async (req, res) => {
        try {
            const result = await auth.complete(new URL(req.originalUrl, config.baseUrl));
            if (result.interactive) return res.redirect(302, `/login?return=${encodeURIComponent(safeReturnPath(result.returnTo))}`);
            const { user, idToken, adminUntil, returnTo } = result;
            if (req.sessionId) store.deleteSession(req.sessionId);
            const sessionId = store.createSession(user.id, idToken, SESSION_TTL_SECONDS, adminUntil);
            res.cookie(SESSION_COOKIE, sessionId, { httpOnly: true, secure: secureCookies, sameSite: 'lax', path: '/', maxAge: SESSION_TTL_SECONDS * 1000 });
            res.redirect(302, safeReturnPath(returnTo));
        } catch (error) {
            log.warn('Login failed:', error.message);
            const ctx = context(req, { view: null, showFilters: false });
            res.status(400).send(messagePage(ctx, ctx.t('loginFailed'), error.message, 401));
        }
    });

    app.post('/logout', (req, res) => {
        if (req.sessionId) store.deleteSession(req.sessionId);
        res.clearCookie(SESSION_COOKIE, { path: '/' });
        res.redirect(303, '/');
    });

    // Public, unauthenticated calendar feed: the secret token is the credential
    app.get('/:username/:token.ics', (req, res) => {
        const user = store.getUserByUsername(req.params.username);
        if (!user || !sameToken(user.ics_token, req.params.token)) return res.status(404).type('text').send('Not found');
        res.set({ 'Content-Type': 'text/calendar; charset=utf-8', 'Cache-Control': 'private, max-age=300', 'Referrer-Policy': 'no-referrer' });
        res.send(buildCalendar({ entries: store.userReleaseDays(user.id), username: user.username, baseUrl: config.baseUrl }));
    });

    app.use((req, res) => {
        message(req, res, 404, 'notFound', 'noSuchPage');
    });

    // eslint-disable-next-line no-unused-vars
    app.use((error, req, res, next) => {
        if (error.status === 400 || error.status === 413) {
            log.warn('Invalid request:', error.message);
            return res.status(error.status).type('text').send(error.message);
        }
        log.error(error);
        message(req, res, 500, 'somethingWrong', 'tryAgain');
    });

    return app;
}
