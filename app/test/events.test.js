import test from 'node:test';
import assert from 'node:assert/strict';
import { EventSync, eventState, isShowcase, nameTokens, orderEventGames } from '../src/events.js';
import { mapEvent } from '../src/igdb.js';
import { seededStore } from './helpers.js';

const quiet = { info() {}, warn() {}, error() {} };

test('names compare without case, punctuation or roman numerals', () => {
    assert.deepEqual(nameTokens('The Witcher IV'), nameTokens('the witcher 4'));
    assert.deepEqual(nameTokens('Sword & Fairy: The Twin Blades'), nameTokens('Sword and Fairy - The Twin Blades'));
    assert.deepEqual(nameTokens("Lufona: Lior's Nocturne"), ['lufona', 'liors', 'nocturne']);
});

test('without a curated order, games follow the order their trailers were added', () => {
    const order = orderEventGames({
        eventName: 'Some Direct',
        gameIds: [30, 10, 20, 40],
        videos: [{ id: 902, gameId: 10, videoId: 'b' }, { id: 901, gameId: 20, videoId: 'a' }, { id: 903, gameId: 20, videoId: 'c' }],
        names: new Map(),
        curated: null,
    });
    assert.deepEqual(order, [{ gameId: 20, videoId: 'a' }, { gameId: 10, videoId: 'b' }, { gameId: 30, videoId: null }, { gameId: 40, videoId: null }]);
});

test('a curated order wins; exact names before prefixes, unknown games last', () => {
    const names = new Map([[1, 'BioShock'], [2, 'BioShock: Memento Mori'], [3, 'The Witcher 4'], [4, 'Surprise Reveal'], [5, 'Humankind 2'], [6, 'The Cube: Deluxe']]);
    const order = orderEventGames({
        eventName: 'Show',
        gameIds: [1, 2, 3, 4, 5, 6],
        videos: [],
        names,
        curated: ['Humankind II', 'BioShock: Memento Mori', { name: 'BioShock', aliases: ['BioShock Remake'] }, 'The Witcher IV', 'The Cube', 'Not On IGDB'],
    });
    assert.deepEqual(order.map(entry => entry.gameId), [5, 2, 1, 3, 6, 4]);
});

test('event state needs both start and end to be live', () => {
    assert.equal(eventState({ start_time: 100, end_time: 200 }, 150), 'live');
    assert.equal(eventState({ start_time: 100, end_time: 200 }, 50), 'upcoming');
    assert.equal(eventState({ start_time: 100, end_time: 200 }, 250), 'past');
    assert.equal(eventState({ start_time: 100, end_time: null }, 150), 'past');
    assert.equal(eventState({ start_time: null }, 150), 'unscheduled');
});

function fakeIgdb(events) {
    const calls = [];
    const games = new Map([
        [101, { id: 101, name: 'Opening Indie', releases: [] }],
        [102, { id: 102, name: 'Big Sequel', releases: [{ day: '2027-03-01', platform: 'PC' }] }],
        [103, { id: 103, name: 'One More Thing', releases: [] }],
    ]);
    return {
        calls,
        configured: true,
        events: async since => { calls.push(['events', since]); return events.map(mapEvent); },
        eventById: async id => { calls.push(['eventById', id]); return mapEvent(events.find(e => e.id === id)); },
        gameVideos: async ids => { calls.push(['gameVideos', ids]); return ids.map(id => ({ id, gameId: id - 800, videoId: `yt${id}` })); },
        gamesByIds: async ids => { calls.push(['gamesByIds', ids]); return ids.map(id => games.get(id)).filter(Boolean); },
    };
}

test('event sync stores events with ordered games and skips unchanged ones', async () => {
    const { store, alice } = seededStore();
    const now = new Date('2026-12-11T12:00:00Z');
    const start = Math.floor(Date.parse('2026-12-11T01:30:00Z') / 1000);
    const event = { id: 7, name: 'The Game Awards 2026', slug: 'the-game-awards-2026', start_time: start, end_time: start + 4 * 3600,
        games: [102, 101], videos: [901, 902], updated_at: 1, event_logo: { image_id: 'logo1' } };
    const igdb = fakeIgdb([event]);
    const sync = new EventSync({ store, igdb, log: quiet, clock: () => now });

    assert.equal(await sync.run(), 1);
    const saved = store.getEvent('the-game-awards-2026');
    assert.equal(saved.logo_image_id, 'logo1');
    const games = store.eventGames(saved.id, alice.id, '2026-12-11');
    assert.deepEqual(games.map(g => [g.id, g.position, g.video_id]), [[101, 1, 'yt901'], [102, 2, 'yt902']]);
    assert.equal(games[1].day, '2027-03-01');

    igdb.calls.length = 0;
    assert.equal(await sync.run(), 0, 'unchanged updated_at is skipped');
    assert.deepEqual(igdb.calls.map(c => c[0]), ['events']);

});

test('live events are refreshed every minute only between start and end', async () => {
    const { store } = seededStore();
    let now = new Date('2026-12-11T01:00:00Z');
    const start = Math.floor(Date.parse('2026-12-11T01:30:00Z') / 1000);
    const event = { id: 7, name: 'Xbox Games Showcase', slug: 'show', start_time: start, end_time: start + 3600, games: [101], videos: [901], updated_at: 1 };
    const undated = { id: 8, name: 'Nintendo Direct', slug: 'someday', start_time: null, games: [], videos: [], updated_at: 1 };
    const igdb = fakeIgdb([event, undated]);
    const sync = new EventSync({ store, igdb, log: quiet, clock: () => now });
    await sync.run();

    igdb.calls.length = 0;
    assert.equal(await sync.refreshLive(), 0);
    assert.deepEqual(igdb.calls, [], 'nothing is polled before the show starts');

    now = new Date('2026-12-11T02:00:00Z');
    event.games = [101, 103];
    event.videos = [901, 903];
    event.updated_at = 2;
    assert.equal(await sync.refreshLive(), 1);
    assert.deepEqual(igdb.calls.map(c => c[0]), ['eventById', 'gameVideos', 'gamesByIds']);
    assert.deepEqual(igdb.calls[2][1], [103], 'only new games are fetched while live');
    assert.deepEqual(store.eventGames(7).map(g => g.id), [101, 103]);

    now = new Date('2026-12-11T03:00:00Z');
    igdb.calls.length = 0;
    assert.equal(await sync.refreshLive(), 0);
    assert.deepEqual(igdb.calls, [], 'nothing is polled after the show ends');
});

test('only the big showcases are shown', () => {
    for (const name of ['Summer Game Fest 2026', 'The Game Awards 2026', 'Nintendo Direct', 'Nintendo Direct Mini: Partner Showcase',
        'Xbox Games Showcase 2026', 'Xbox Developer Direct', 'PlayStation Showcase', 'State of Play', 'PC Gaming Show 2026',
        'gamescom Opening Night Live 2026', 'Gamescom ONL: Opening Night Live']) assert.ok(isShowcase(name), name);
    for (const name of ['Pikmin Day Direct 11.1.2026', 'The Legend of Zelda 40th Anniversary Direct', 'ID@Xbox October 2026 Showcase',
        'XBOX Tokyo Game Show 2026', 'PC Gaming Show Tokyo Direct 2026', 'State of Play: 2026-9-3', 'Nintendo Direct: Partner Showcase 2.5.2026', 'Xbox @ Gamescom 2026']) assert.ok(isShowcase(name), name);
    for (const name of ['Ubisoft Forward', 'Tokyo Game Show 2026', 'EVO 2026', 'Gamescom 2026', 'Wholesome Direction', 'GDC 2026',
        'Harvest of Terror 2026: A Horror Game Awards Showcase', 'Day of the Devs: Summer Game Fest Digital Showcase 2026', 'Women-Led Games Showcase: Summer Game Fest 2026 Edition', 'Super Smash Bros. Ultimate Modding Direct 3.14.2026', 'New Super Mario Bros. Modding Direct 2026', 'Monster Taming Direct 09.12.2026', 'Game Devs of Color Expo Direct 2026'])
        assert.ok(!isShowcase(name), name);
});

test('event sync skips everything but showcases', async () => {
    const { store } = seededStore();
    const igdb = fakeIgdb([
        { id: 1, name: 'Tokyo Game Show 2026', slug: 'tgs', start_time: 1, games: [101], videos: [], updated_at: 1 },
        { id: 2, name: 'Nintendo Direct', slug: 'nd', start_time: 1, games: [102], videos: [], updated_at: 1 },
    ]);
    await new EventSync({ store, igdb, log: quiet }).run();
    assert.equal(store.getEvent('tgs'), null);
    assert.ok(store.getEvent('nd'));
});

test('upcoming events count down in Berlin days', async () => {
    const { eventsPage } = await import('../src/views.js');
    const { translator } = await import('../src/i18n.js');
    const now = Math.floor(Date.parse('2026-12-11T12:00:00Z') / 1000);
    const event = (id, start) => ({ id, slug: `e${id}`, name: `Xbox ${id}`, start_time: start, end_time: start + 3600, game_count: 0 });
    const events = [event(1, now + 3 * 3600), event(2, now + 86400), event(3, now + 5 * 86400), event(4, Math.floor(Date.parse('2027-01-05T18:00:00Z') / 1000))];
    const ctx = { t: translator('en'), user: null, view: 'events', platforms: [], allPlatforms: [], path: '/events', basePath: '/events', today: '2026-12-11', showFilters: false };
    const page = eventsPage(ctx, events, { nowUnix: now, configured: true, synced: true });
    for (const text of ['>Today<', '>Tomorrow<', '>In 5 days<', '>December 2026<', '>January 2027<']) assert.ok(page.includes(text), text);
    const de = eventsPage({ ...ctx, t: translator('de') }, events, { nowUnix: now, configured: true, synced: true });
    for (const text of ['>Heute<', '>Morgen<', '>In 5 Tagen<', '>Dezember 2026<', '>Januar 2027<']) assert.ok(de.includes(text), text);
});
