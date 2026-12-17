// The one source of truth for game/event data: the fake IGDB serves it in IGDB's raw format and the
// fixture database is filled from the same records through the ORIGINAL mapGame(), so a sync of
// unchanged games rewrites identical rows. Synthetic names only.
export const NOW_MS = Date.parse('2026-11-10T12:00:00Z'); // the JS tests' pinned clock
export const NOW = Math.floor(NOW_MS / 1000);
const DAY = 86400;
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const IGDB_PLATFORM = {
    PC: 'PC (Microsoft Windows)', 'Xbox Series X': 'Xbox Series X|S', Switch: 'Nintendo Switch', 'Switch 2': 'Nintendo Switch 2',
};
const unixOf = day => Date.parse(`${day}T00:00:00Z`) / 1000;
const lastDay = (y, m) => new Date(Date.UTC(y, m, 0)).toISOString().slice(0, 10);

function release(day, platform, precision = 'day', index = 0) {
    const [y, m, d] = day.split('-').map(Number);
    const name = IGDB_PLATFORM[platform] ?? platform;
    const base = { platform: { id: 1000 + index, name }, y, m };
    if (precision === 'day') return { ...base, date: unixOf(day), date_format: 0, human: `${MONTHS[m - 1]} ${d}, ${y}` };
    if (precision === 'month') return { ...base, date: unixOf(lastDay(y, m)), date_format: 1, human: `${MONTHS[m - 1]} ${y}` };
    if (precision === 'quarter') {
        const q = Math.ceil(m / 3);
        return { ...base, date: unixOf(lastDay(y, q * 3)), date_format: 2 + q, human: `Q${q} ${y}` };
    }
    return { ...base, date: unixOf(`${y}-12-31`), date_format: 2, human: `${y}` };
}

function game(id, name, { hypes, cover, art, video, url, releases = [] } = {}) {
    const raw = { id, name, slug: name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || `game-${id}` };
    if (url !== null) raw.url = url ?? `https://www.igdb.com/games/${raw.slug}`;
    if (hypes != null) raw.hypes = hypes;
    if (cover) raw.cover = { id: id * 10, image_id: cover };
    if (art) raw.artworks = [{ id: id * 10 + 1, image_id: art }];
    if (video) raw.videos = [{ id: id * 10 + 2, video_id: video }];
    raw.release_dates = releases.map(([day, platform, precision], i) => release(day, platform, precision, i));
    return raw;
}

function mulberry32(seed) {
    let a = seed >>> 0;
    return () => {
        a = (a + 0x6D2B79F5) >>> 0;
        let t = a;
        t = Math.imul(t ^ (t >>> 15), t | 1);
        t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
}

// Games of test/helpers.js seededStore() and the extra games the HTTP tests add
export const FIXTURE_GAMES = [
    game(1, 'Ova Magica', { url: 'https://www.igdb.com/games/ova-magica', hypes: 30, cover: 'co1', art: 'sc1', video: 'vid1', releases: [['2026-11-14', 'PlayStation 5'], ['2026-11-14', 'Xbox Series X']] }),
    game(2, 'Warhammer Survivors', { url: 'https://www.igdb.com/games/warhammer-survivors', hypes: 20, cover: 'co2', releases: [['2026-11-14', 'Switch'], ['2026-12-01', 'PC']] }),
    game(3, '<script>alert(1)</script> Remastered', { url: null, hypes: 0, releases: [['2026-11-15', 'Switch']] }),
    game(4, 'Unannounced Sequel', { url: null, hypes: 2 }),
    game(5, 'Starfall Saga', { url: null, hypes: 50, cover: 'co5', art: 'sc5', releases: [['2026-11-30', 'PC', 'month'], ['2026-11-30', 'PlayStation 5', 'month']] }),
    game(6, 'Harbor Lights', { url: null, hypes: 1, releases: [['2026-12-31', 'Switch', 'quarter']] }),
    game(7, 'Someday Odyssey', { url: null, hypes: 9, releases: [['2026-12-31', 'PC', 'year']] }),
    game(8, 'Year End Exact', { url: null, hypes: 0, releases: [['2026-12-31', 'PC']] }),
    game(60, 'Long Released', { hypes: 0, releases: [['2020-01-10', 'PC']] }),
    game(61, 'Recently Released', { hypes: 0, releases: [['2026-10-01', 'PC']] }),
    game(70, 'Old Shared Hit', { hypes: 0, releases: [['2025-05-01', 'PC']] }),
    game(80, 'January Thing', { hypes: 0, releases: [['2027-01-20', 'PC']] }),
    game(90, 'Mobile exclusive', { releases: [['2026-11-14', 'iOS']] }),
    ...Array.from({ length: 30 }, (_, i) => game(100 + i, `Game for Console ${i}`, { releases: [['2026-11-14', `Console ${i}`]] })),
    game(200, 'Tomorrow Launch', { hypes: 7, cover: 'co200', releases: [['2026-11-11', 'PC'], ['2026-11-11', 'Switch']] }),
    game(201, 'Tomorrow & "No Cover"', { hypes: 3, releases: [['2026-11-11', 'PlayStation 5']] }),
    game(300, 'Quiet Thing', { hypes: 50, releases: [['2026-11-20', 'PC']] }),
    game(301, 'Popular Thing', { hypes: 0, releases: [['2026-11-20', 'PC']] }),
    game(302, 'Middle Thing', { hypes: 0, releases: [['2026-11-20', 'PC']] }),
    ...Array.from({ length: 12 }, (_, i) => game(400 + i, `Vague ${i}`, { hypes: 0, releases: [['2026-11-30', 'PC', 'month']] })),
];

// Only known through IGDB (search, event sync)
export const IGDB_ONLY_GAMES = [
    game(50, 'Hope in the City', { hypes: 1, releases: [['2027-08-05', 'PC']] }),
    game(501, 'BioShock: Memento Mori', { hypes: 120, cover: 'co501', art: 'ar501', releases: [['2027-09-30', 'PC', 'quarter']] }),
    game(502, 'BioShock Remake', { hypes: 80, cover: 'co502', releases: [] }),
    game(503, 'The Witcher 4', { hypes: 400, cover: 'co503', art: 'ar503', video: 'w4trailer', releases: [['2027-12-31', 'PC', 'year']] }),
    game(504, 'Metro 2039', { hypes: 60, releases: [['2027-03-15', 'PC'], ['2027-03-15', 'PlayStation 5']] }),
    game(505, 'Indie Opener', { hypes: 4, releases: [['2026-11-25', 'Switch 2']] }),
    game(506, 'Showcase Surprise', { hypes: 15, cover: 'co506', releases: [['2026-11-12', 'Xbox Series X']] }),
];

// More than one IGDB page (500) inside the sync window 2026-10-27 .. 2027-05-10
export const SYNTHETIC_GAMES = (() => {
    const rng = mulberry32(42);
    const adj = ['Crimson', 'Silent', 'Eternal', 'Hollow', 'Neon', 'Broken', 'Last', 'Iron', 'Wild', 'Lost', 'Golden', 'Shadow'];
    const noun = ['Kingdom', 'Odyssey', 'Protocol', 'Legends', 'Frontier', 'Horizon', 'Tactics', 'Saga', 'Arena', 'Drift'];
    const platforms = ['PC', 'PlayStation 5', 'Xbox Series X', 'Switch', 'Switch 2', 'PlayStation 4', 'iOS', 'Android', 'Mac', 'Meta Quest 3', 'Stadia Classic'];
    const games = [];
    for (let id = 1000; id < 1620; id++) {
        const day = new Date((unixOf('2026-10-28') + Math.floor(rng() * 190) * DAY) * 1000).toISOString().slice(0, 10);
        const roll = rng();
        const precision = roll < 0.1 ? 'month' : roll < 0.15 ? 'quarter' : roll < 0.18 ? 'year' : 'day';
        const count = 1 + Math.floor(rng() * 3);
        const chosen = [...new Set(Array.from({ length: count }, () => platforms[Math.floor(rng() * platforms.length)]))];
        const name = `${adj[Math.floor(rng() * adj.length)]} ${noun[Math.floor(rng() * noun.length)]} ${id}`;
        games.push(game(id, name, {
            hypes: rng() < 0.1 ? undefined : Math.floor(rng() ** 3 * 300),
            cover: rng() < 0.8 ? `co${id.toString(36)}` : null,
            art: rng() < 0.3 ? `ar${id.toString(36)}` : null,
            video: rng() < 0.4 ? `v${id}trl` : null,
            releases: chosen.map(p => [day, p, precision]),
        }));
    }
    return games;
})();

export const ALL_GAMES = new Map([...FIXTURE_GAMES, ...IGDB_ONLY_GAMES, ...SYNTHETIC_GAMES].map(g => [g.id, g]));

// IGDB events (raw); event sync keeps the showcases only
export const IGDB_EVENTS = [
    { id: 9101, name: 'The Game Awards 2026', slug: 'the-game-awards-2026', description: 'Awards', start_time: NOW + 30 * DAY, end_time: NOW + 30 * DAY + 4 * 3600,
        time_zone: 'America/Los_Angeles', live_stream_url: 'https://www.twitch.tv/thegameawards', games: [505, 503, 501, 502, 504], videos: [9901, 9902, 9903, 9904, 9905], event_logo: { id: 1, image_id: 'logotga' }, updated_at: 1 },
    { id: 9102, name: 'Xbox Games Showcase Live', slug: 'xbox-live', start_time: NOW - 3600, end_time: NOW + 3600, games: [506, 1], videos: [9906],
        live_stream_url: 'https://www.youtube.com/xbox', updated_at: 1 },
    { id: 9103, name: 'Nintendo Direct', slug: 'nintendo-direct-nov', start_time: NOW + 5 * DAY + 3 * 3600, end_time: NOW + 5 * DAY + 4 * 3600, games: [], videos: [], updated_at: 1 },
    { id: 9104, name: 'PlayStation State of Play', slug: 'state-of-play-oct', start_time: NOW - 30 * DAY, end_time: NOW - 30 * DAY + 3600, games: [2, 3], videos: [], updated_at: 1 },
    { id: 9105, name: 'Summer Game Fest 2027', slug: 'sgf-2027', start_time: null, games: [], videos: [], updated_at: 1 },
    { id: 9106, name: 'Tokyo Game Show 2026', slug: 'tgs-2026', start_time: NOW + 10 * DAY, end_time: NOW + 11 * DAY, games: [1], videos: [], updated_at: 1 },
];

export const GAME_VIDEOS = new Map([
    [9901, { id: 9901, game: 505, video_id: 'opener01', name: 'Reveal' }],
    [9902, { id: 9902, game: { id: 503 }, video_id: 'witcher04', name: 'Trailer' }],
    [9903, { id: 9903, game: 501, video_id: 'bioshock1', name: 'Teaser' }],
    [9904, { id: 9904, game: 502, video_id: 'bioshock2', name: 'Teaser' }],
    [9905, { id: 9905, game: 504, video_id: 'metro2039', name: 'Gameplay' }],
    [9906, { id: 9906, game: 506, video_id: 'surprise6', name: 'World premiere' }],
]);

// Modal details per game id ('fail' answers HTTP 500, 'none' an empty list)
export function gameDetailsRaw(id) {
    if (id === 7) return 'fail';
    if (id === 8) return 'none';
    if (id === 1) return { id, summary: 'A <b>mech</b> survival game.', videos: [{ id: 1, video_id: 'abcDEF12345', name: 'Release Date Trailer' }, { id: 2, video_id: 'bad id!' }],
        screenshots: [{ id: 3, image_id: 'sc9' }], artworks: [{ id: 4, image_id: 'ar9' }],
        websites: [{ id: 5, url: 'https://store.steampowered.com/app/1' }, { id: 6, url: 'https://discord.gg/x' }, { id: 7, url: 'https://en.wikipedia.org/wiki/X' },
            { id: 8, url: 'https://ova.example.test/presskit' }, { id: 9, url: 'https://ova.example.test/' }, { id: 10, url: 'javascript:alert(1)' }] };
    return { id, summary: `Summary of game ${id} — “quoted” & <tagged>`, videos: id % 2 ? [{ id: 1, video_id: `trl${id}x`, name: null }] : [], screenshots: [{ id: 2, image_id: `ss${id}` }] };
}

// IGDB popularity primitives (1 visits, 2 want to play); ids ending in 3 have none (a valid zero snapshot)
export function popularityOf(id) {
    if (id === 301) return [100, 0];
    if (id === 302) return [40, 0];
    if (id % 10 === 3) return null;
    return [((id * 37) % 101) / 7, ((id * 13) % 53) / 3];
}

export const OIDC_USERS = {
    alice: { sub: 'sub-alice', preferred_username: 'alice', email: 'alice@example.test' },
    newbie: { sub: 'sub-newbie', preferred_username: 'Newbie User', email: 'newbie@example.test', locale: 'en-US' },
    clash: { sub: 'sub-other-alice', preferred_username: 'alice', email: 'other.alice@example.test', locale: 'de' },
    admin: { sub: 'sub-admin', preferred_username: 'admin', email: 'admin@example.test', admin: true },
};
