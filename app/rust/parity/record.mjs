// Writes the goldens of app/rust/tests/golden.rs from one recorded run of the JS app (run.mjs --record)
import { copyFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { gzipSync } from 'node:zlib';
import path from 'node:path';
import { ALL_GAMES, GAME_VIDEOS, IGDB_EVENTS, NOW, NOW_MS, OIDC_USERS, gameDetailsRaw, popularityOf } from './catalog.mjs';
import { CLIENT } from './fakes.mjs';
import { SESSIONS } from './fixture.mjs';

export function writeGolden(dir, { result, fixtureDir, tokens, salt, known }) {
    mkdirSync(dir, { recursive: true });
    copyFileSync(path.join(fixtureDir, 'gamereleases.sqlite'), path.join(dir, 'fixture.sqlite'));
    const ids = [...ALL_GAMES.keys(), 999].sort((a, b) => a - b);
    const catalog = {
        nowMs: NOW_MS, now: NOW, client: CLIENT, oidcUsers: OIDC_USERS, sessions: SESSIONS, tokens, salt, known: [...known],
        games: [...ALL_GAMES.values()].sort((a, b) => a.id - b.id),
        events: IGDB_EVENTS,
        videos: [...GAME_VIDEOS.values()],
        details: Object.fromEntries(ids.map(id => [id, gameDetailsRaw(id)])),
        popularity: Object.fromEntries(ids.map(id => [id, popularityOf(id)])),
    };
    const write = (name, value) => writeFileSync(path.join(dir, name), `${JSON.stringify(value, null, 1)}\n`);
    write('catalog.json', catalog);
    write('steps.json', result.steps);
    // About 10 MB of page bodies, 0.5 MB compressed
    writeFileSync(path.join(dir, 'expected.json.gz'), gzipSync(JSON.stringify({ records: result.records, db: result.db, upstream: result.upstream, mails: result.mails }), { level: 9 }));
    console.log(`golden: ${result.steps.filter(s => s.kind === 'req').length} requests, ${result.steps.length} steps -> ${dir}`);
}
