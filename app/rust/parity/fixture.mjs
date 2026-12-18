// Builds the shared fixture data directory with the ORIGINAL openDatabase()/Store of the JS app.
import { openDatabase } from '../../src/db.js';
import { mapGame } from '../../src/igdb.js';
import { FIXTURE_GAMES, NOW } from './catalog.mjs';

const FAR = NOW + 3 * 365 * 86400;

// Fixed session ids (alias -> [username, expires_at, admin_until])
export const SESSIONS = {
    alice: ['alice', FAR, 0],
    bob: ['bob', FAR, 0],
    carol: ['carol', FAR, 0],
    dave: ['dave', FAR, 0],
    user001: ['user001', FAR, 0],
    admin: ['admin', FAR, FAR],
    aliceAdmin: ['alice', FAR, NOW + 3600],
    bobAdmin: ['bob', FAR, NOW + 3600],
    aliceExpiredAdmin: ['alice', FAR, NOW - 1],
    expired: ['alice', NOW - 60, 0],
};
export const sessionId = alias => `sess-${alias}`;

export function buildFixture(dir) {
    const store = openDatabase(dir);
    const db = store.db;
    store.upsertGames(FIXTURE_GAMES.map(mapGame));
    const users = {};
    const add = (username, email, extra = {}) => {
        users[username] = store.upsertUser({ sub: extra.sub ?? `sub-${username}`, username, email, name: extra.name ?? null, locale: extra.locale ?? null });
    };
    add('alice', 'alice@example.test', { name: 'Alice Example' });
    add('bob', 'bob@example.test', { name: 'Bob Example' });
    add('carol', 'carol@example.test', { locale: 'de' });
    add('dave', 'dave@example.test', { locale: 'en' });
    add('admin', 'admin@example.test');
    add('noemail', null);
    add('muted', 'muted@example.test');
    for (let i = 1; i <= 5; i++) add(`user00${i}`, `user00${i}@example.test`);
    store.setEmailNotifications(users.muted.id, false);
    // Deterministic creation times (upsertUser uses the real clock)
    db.prepare('update users set created_at = ?, email_synced_at = ?').run(NOW - 86400, NOW - 86400);

    for (const [alias, [username, expires, adminUntil]] of Object.entries(SESSIONS)) {
        db.prepare('insert into sessions (id, user_id, id_token, expires_at, admin_until) values (?, ?, null, ?, ?)')
            .run(sessionId(alias), users[username].id, expires, adminUntil);
    }
    const remind = (username, ...ids) => { for (const id of ids) store.setReminder(users[username].id, id, true); };
    remind('bob', 2);
    remind('alice', 1, 200);
    remind('carol', 200, 201, 5);
    remind('dave', 200, 60, 6, 4);
    remind('noemail', 200);
    remind('muted', 200);
    remind('user001', 201, 2);
    remind('user003', 1, 2, 5);
    store.setFollow(users.user003.id, users.alice.id, true);
    store.setFollow(users.user004.id, users.alice.id, true);
    store.setFollow(users.dave.id, users.bob.id, true);
    store.setFollow(users.dave.id, users.user003.id, true);
    db.prepare('update reminders set created_at = ?').run(NOW - 3600);
    db.prepare('update follows set created_at = ?').run(NOW - 3600);

    store.saveGameDetails(2, { summary: 'Cached summary', videos: [], images: ['sc2'], websites: ['https://www.gog.com/game/x'] });
    store.saveGameDetails(6, { summary: 'Stale summary', videos: [], images: [], websites: [] });
    db.prepare('update game_details set fetched_at = ? where game_id = 2').run(NOW - 60);
    db.prepare('update game_details set fetched_at = ? where game_id = 6').run(NOW - 2 * 86400);
    store.savePopularity([{ id: 301, visits: 100, wantToPlay: 0 }, { id: 302, visits: 40, wantToPlay: 0 }], '2026-11-01T07:00:00.000Z');
    db.prepare('update games set updated_at = ?').run(NOW - 86400);

    // An older showcase IGDB no longer lists, with its games
    store.upsertEvent({ id: 9001, name: 'PC Gaming Show 2026', slug: 'pc-gaming-show-2026', description: null, logoImageId: 'pcgslogo',
        startTime: NOW - 200 * 86400, endTime: NOW - 200 * 86400 + 7200, timeZone: 'Europe/Berlin', liveStreamUrl: null, updatedAt: 5 });
    store.setEventGames(9001, [{ gameId: 2, videoId: 'pcgs2' }, { gameId: 1 }]);
    db.prepare('update events set refreshed_at = ?').run(NOW - 86400);

    store.setMeta('last_sync', new Date((NOW - 86400) * 1000).toISOString());
    store.unsubscribeSalt();
    const tokens = Object.fromEntries(Object.values(users).map(u => [u.username, store.getUserByUsername(u.username).ics_token]));
    const salt = store.getMeta('unsubscribe_salt');
    store.close();
    return { tokens, salt };
}
