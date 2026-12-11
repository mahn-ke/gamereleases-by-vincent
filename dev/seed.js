// Offline fixture data for local development without IGDB credentials:
// a few games, The Game Awards 2026 (games stored in scrambled order to show the curated
// airing order), a showcase that is live right now and an upcoming one, plus the two test
// users with reminders. Fixture IDs are fake, so this uses its own data directory.
import { openDatabase } from '../app/src/db.js';
import { addDays, dayInZone } from '../app/src/time.js';
import { orderEventGames } from '../app/src/events.js';

const dataDir = process.argv[2];
if (!dataDir) throw new Error('usage: node seed.js <data dir>');
const store = openDatabase(dataDir);
const today = dayInZone(new Date(), 'Europe/Berlin');
const now = Math.floor(Date.now() / 1000);

if (store.getMeta('fixtures_seeded')) {
    // Keep the live showcase live on every start
    store.upsertEvent({ id: 9000002, name: 'Xbox Games Showcase (fixture, live now)', slug: 'xbox-games-showcase-fixture', startTime: now - 600, endTime: now + 7200, updatedAt: now });
    console.log(`Fixtures already in ${dataDir}`);
    process.exit(0);
}

const day = offset => addDays(today, offset);
const tga = [
    ['Ace Attorney: Next Chapter', []],
    ['Sundown', [[day(140), 'PC', 'day']]],
    ['The Witcher IV', [[day(400), 'PC', 'year'], [day(400), 'PlayStation 5', 'year']]],
    ['C2135', []],
    ['Veera', [[day(90), 'PC', 'quarter'], [day(90), 'Switch 2', 'quarter']]],
    ['BioShock: Memento Mori', []],
    ['BioShock', [[day(700), 'PC', 'year']]],
    ['It Takes Another Two', [[day(1), 'PC', 'day'], [day(1), 'PlayStation 5', 'day'], [day(1), 'Xbox Series X', 'day']]],
    ['Besiege Together', [[day(30), 'PC', 'day']]],
    ['Injustice 3', [[day(200), 'PlayStation 5', 'month']]],
    ['Kingdom Hearts IV', []],
    ['Project Sanguis', []],
    ['Star Wars: Knights of the Old Republic Remake', []],
    ['Warrants: A Ready or Not Story', []],
];
const extra = [
    ['Fixture Racer', [[day(1), 'PC', 'day'], [day(1), 'Switch', 'day']]],
    ['Fixture Farm Story', [[day(3), 'Switch', 'day']]],
    ['Fixture Space Tactics', [[day(10), 'PC', 'day']]],
];
let id = 9000100;
const games = [...tga, ...extra].map(([name, releases]) => ({
    id: id++, name, hypes: 10, url: null,
    releases: releases.map(([d, platform, precision]) => ({ day: d, platform, precision })),
}));
store.upsertGames(games);
const idOf = name => games.find(g => g.name === name).id;
const names = new Map(games.map(g => [g.id, g.name]));

const tgaStart = Math.floor(Date.parse('2026-12-11T00:30:00Z') / 1000);
store.upsertEvent({ id: 9000001, name: 'The Game Awards 2026', slug: 'the-game-awards-2026', startTime: tgaStart, endTime: tgaStart + 4 * 3600, updatedAt: now });
store.setEventGames(9000001, orderEventGames({ eventName: 'The Game Awards 2026', gameIds: tga.map(([name]) => idOf(name)), videos: [], names }));

store.upsertEvent({ id: 9000002, name: 'Xbox Games Showcase (fixture, live now)', slug: 'xbox-games-showcase-fixture', startTime: now - 600, endTime: now + 7200, updatedAt: now });
store.setEventGames(9000002, ['Fixture Space Tactics', 'Fixture Racer'].map(name => ({ gameId: idOf(name) })));

store.upsertEvent({ id: 9000003, name: 'Nintendo Direct (fixture)', slug: 'nintendo-direct-fixture', startTime: now + 60 * 86400, endTime: now + 60 * 86400 + 3600, updatedAt: now });

// Not a showcase: filtered out of the events list
store.upsertEvent({ id: 9000004, name: 'Tokyo Game Show (fixture)', slug: 'tokyo-game-show-fixture', startTime: now + 90 * 86400, updatedAt: now });

// Test users; `sub` matches what the local mock SSO issues, so signing in reuses them
const alice = store.upsertUser({ sub: 'alice', username: 'alice', email: 'alice@example.test', name: 'Alice Example', locale: 'en' });
const bob = store.upsertUser({ sub: 'bob', username: 'bob', email: 'bob@example.test', name: 'Bob Example' });
for (const name of ['It Takes Another Two', 'Veera', 'Fixture Racer', 'The Witcher IV']) store.setReminder(alice.id, idOf(name), true);
for (const name of ['It Takes Another Two', 'Sundown', 'Fixture Farm Story', 'Kingdom Hearts IV', 'Injustice 3', 'BioShock: Memento Mori']) store.setReminder(bob.id, idOf(name), true);
store.setMeta('last_sync', new Date().toISOString());
store.setMeta('last_event_sync', new Date().toISOString());
store.setMeta('fixtures_seeded', '1');
store.close();
console.log(`Seeded fixtures into ${dataDir}`);
