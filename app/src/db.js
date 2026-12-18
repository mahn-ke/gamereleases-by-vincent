import { mkdirSync } from 'node:fs';
import path from 'node:path';
import { randomBytes } from 'node:crypto';
import { DatabaseSync } from 'node:sqlite';
import { COMMON_PLATFORMS, enabledByDefault, orderPlatforms } from './platforms.js';
import { HOTNESS_ORDER_SQL, POPULARITY_SQL } from './ranking.js';

const SCHEMA = `
create table if not exists users (
    id integer primary key,
    sub text not null unique,
    username text not null unique,
    email text,
    name text,
    ics_token text not null,
    email_notifications integer not null default 1,
    -- when the email was last taken from an SSO ID token
    email_synced_at integer,
    created_at integer not null
);
create table if not exists sessions (
    id text primary key,
    user_id integer not null references users(id) on delete cascade,
    id_token text,
    expires_at integer not null
);
create table if not exists login_states (
    state text primary key,
    verifier text not null,
    return_to text,
    silent integer not null default 0,
    created_at integer not null
);
create table if not exists games (
    id integer primary key,
    name text not null,
    slug text,
    url text,
    cover_image_id text,
    art_image_id text,
    video_id text,
    hypes integer not null default 0,
    updated_at integer not null
);
create table if not exists releases (
    game_id integer not null references games(id) on delete cascade,
    -- exact release day, or the last day of the period for tentative dates
    day text not null,
    platform text not null,
    precision text not null default 'day' check (precision in ('day', 'month', 'quarter', 'year')),
    primary key (game_id, day, platform, precision)
);
create index if not exists releases_day on releases(day);
create table if not exists reminders (
    user_id integer not null references users(id) on delete cascade,
    game_id integer not null references games(id) on delete cascade,
    created_at integer not null,
    primary key (user_id, game_id)
);
-- reminder counts per game (every card); the primary key starts with user_id
create index if not exists reminders_game on reminders(game_id);
create table if not exists notifications (
    user_id integer not null references users(id) on delete cascade,
    game_id integer not null,
    day text not null,
    sent_at integer not null,
    primary key (user_id, game_id, day)
);
create table if not exists meta (
    key text primary key,
    value text
);
create table if not exists user_platform_preferences (
    user_id integer not null references users(id) on delete cascade,
    platform text not null,
    enabled integer not null check(enabled in (0, 1)),
    primary key(user_id, platform)
);
create table if not exists follows (
    follower_id integer not null references users(id) on delete cascade,
    followee_id integer not null references users(id) on delete cascade,
    created_at integer not null,
    primary key (follower_id, followee_id),
    check (follower_id != followee_id)
);
-- Configured default follows (DEFAULT_FOLLOWS) are applied once per pair, so an unfollow sticks
create table if not exists default_follows_applied (
    follower text not null,
    followee text not null,
    applied_at integer not null,
    primary key (follower, followee)
);
-- Showcase events from IGDB (The Game Awards, Summer Game Fest, Directs, ...)
create table if not exists events (
    id integer primary key,
    name text not null,
    slug text not null,
    description text,
    logo_image_id text,
    start_time integer,
    end_time integer,
    time_zone text,
    live_stream_url text,
    igdb_updated_at integer,
    refreshed_at integer not null
);
create unique index if not exists events_slug on events(slug);
-- Games shown at an event, in airing order, with the trailer shown there
create table if not exists event_games (
    event_id integer not null references events(id) on delete cascade,
    game_id integer not null references games(id) on delete cascade,
    position integer not null,
    video_id text,
    primary key (event_id, game_id)
);
-- Summary and media shown in the game modal, fetched from IGDB on first view
create table if not exists game_details (
    game_id integer primary key references games(id) on delete cascade,
    details text not null,
    fetched_at integer not null
);
create table if not exists game_popularity (
    game_id integer primary key references games(id) on delete cascade,
    visits real not null,
    want_to_play real not null,
    refreshed_at text not null
);
`;

export function newToken() {
    return randomBytes(24).toString('base64url');
}

const now = () => Math.floor(Date.now() / 1000);

export function openDatabase(dataDir) {
    let file = ':memory:';
    if (dataDir !== ':memory:') {
        mkdirSync(dataDir, { recursive: true });
        file = path.join(dataDir, 'gamereleases.sqlite');
    }
    const db = new DatabaseSync(file);
    db.exec('pragma journal_mode = wal; pragma foreign_keys = on; pragma busy_timeout = 5000;');
    // Releases are a re-syncable cache: rebuild tables that predate tentative dates
    const releaseColumns = db.prepare('pragma table_info(releases)').all().map(column => column.name);
    if (releaseColumns.length && !releaseColumns.includes('precision')) db.exec('drop table releases');
    db.exec(SCHEMA);
    // Columns added after the first release; existing rows keep their data
    const addColumn = (table, column, definition) => {
        const columns = db.prepare(`pragma table_info(${table})`).all().map(c => c.name);
        if (!columns.includes(column)) db.exec(`alter table ${table} add column ${column} ${definition}`);
    };
    addColumn('users', 'email_notifications', 'integer not null default 1');
    addColumn('users', 'email_synced_at', 'integer');
    addColumn('login_states', 'silent', 'integer not null default 0');
    addColumn('sessions', 'admin_until', 'integer not null default 0');
    // en or de from the SSO account; null means the configured default
    addColumn('users', 'locale', 'text');
    // 'grid' (cards) or 'month' (calendar months), separately for profiles and discovery pages
    addColumn('users', 'view_profile', 'text');
    addColumn('users', 'view_discovery', 'text');
    return new Store(db);
}

function transaction(db, fn) {
    db.exec('begin');
    try {
        const result = fn();
        db.exec('commit');
        return result;
    } catch (error) {
        db.exec('rollback');
        throw error;
    }
}

// Order of releases sharing a day: exact first, then month, quarter and year estimates
const PRECISION_RANK = "case r.precision when 'day' then 0 when 'month' then 1 when 'quarter' then 2 else 3 end";

function withPlatforms(rows) {
    return rows.map(row => ({ ...row, platforms: row.platforms ? row.platforms.split('\u001f') : [] }));
}

export class Store {
    constructor(db) {
        this.db = db;
    }

    close() {
        this.db.close();
    }

    // Row counts for the admin page
    systemCounts() {
        const count = table => this.db.prepare(`select count(*) as n from ${table}`).get().n;
        const now = Math.floor(Date.now() / 1000);
        return {
            games: count('games'), releases: count('releases'), events: count('events'),
            users: count('users'), reminders: count('reminders'), follows: count('follows'),
            sessions: this.db.prepare('select count(*) as n from sessions where expires_at > ?').get(now).n,
            popularity: count('game_popularity'), details: count('game_details'),
        };
    }

    getMeta(key) {
        return this.db.prepare('select value from meta where key = ?').get(key)?.value ?? null;
    }

    setMeta(key, value) {
        this.db.prepare('insert into meta (key, value) values (?, ?) on conflict(key) do update set value = excluded.value').run(key, String(value));
    }

    // Salt for unsubscribe tokens, created once per installation (kept in the backed-up database)
    unsubscribeSalt() {
        let salt = this.getMeta('unsubscribe_salt');
        if (!salt) {
            this.db.prepare('insert or ignore into meta (key, value) values (?, ?)').run('unsubscribe_salt', newToken());
            salt = this.getMeta('unsubscribe_salt');
        }
        return salt;
    }

    // Users -----------------------------------------------------------------

    upsertUser({ sub, username, email, name, locale = null }) {
        const existing = this.db.prepare('select * from users where sub = ?').get(sub);
        if (existing) {
            this.db.prepare('update users set email = ?, name = ?, locale = ?, email_synced_at = ? where id = ?').run(email ?? null, name ?? null, locale, now(), existing.id);
            return this.db.prepare('select * from users where id = ?').get(existing.id);
        }
        // Usernames appear in calendar URLs, so they stay stable once assigned
        let candidate = username;
        for (let i = 2; this.db.prepare('select 1 from users where username = ?').get(candidate); i++) {
            candidate = `${username}-${i}`;
        }
        const result = this.db.prepare('insert into users (sub, username, email, name, locale, ics_token, email_synced_at, created_at) values (?, ?, ?, ?, ?, ?, ?, ?)')
            .run(sub, candidate, email ?? null, name ?? null, locale, newToken(), now(), now());
        return this.db.prepare('select * from users where id = ?').get(result.lastInsertRowid);
    }

    getUserByUsername(username) {
        return this.db.prepare('select * from users where username = ?').get(username) ?? null;
    }

    setViewPreference(userId, scope, view) {
        const column = { profile: 'view_profile', discovery: 'view_discovery' }[scope];
        if (!column || !['grid', 'month'].includes(view)) throw new Error('Unknown view preference');
        this.db.prepare(`update users set ${column} = ? where id = ?`).run(view, userId);
    }

    setEmailNotifications(userId, enabled) {
        this.db.prepare('update users set email_notifications = ? where id = ?').run(enabled ? 1 : 0, userId);
    }

    regenerateIcsToken(userId) {
        const token = newToken();
        this.db.prepare('update users set ics_token = ? where id = ?').run(token, userId);
        return token;
    }

    // Sessions --------------------------------------------------------------

    createSession(userId, idToken, ttlSeconds, adminUntil = 0) {
        const id = newToken();
        this.db.prepare('insert into sessions (id, user_id, id_token, expires_at, admin_until) values (?, ?, ?, ?, ?)').run(id, userId, idToken ?? null, now() + ttlSeconds, adminUntil);
        return id;
    }

    getSessionUser(sessionId) {
        if (!sessionId) return null;
        return this.db.prepare(`select users.*, sessions.admin_until from sessions join users on users.id = sessions.user_id
            where sessions.id = ? and sessions.expires_at > ?`).get(sessionId, now()) ?? null;
    }

    deleteSession(sessionId) {
        this.db.prepare('delete from sessions where id = ?').run(sessionId);
    }

    saveLoginState(state, verifier, returnTo, silent = false) {
        this.db.prepare('delete from login_states where created_at < ?').run(now() - 600);
        this.db.prepare('insert into login_states (state, verifier, return_to, silent, created_at) values (?, ?, ?, ?, ?)')
            .run(state, verifier, returnTo ?? null, silent ? 1 : 0, now());
    }

    takeLoginState(state) {
        const row = this.db.prepare('select * from login_states where state = ? and created_at >= ?').get(state, now() - 600);
        this.db.prepare('delete from login_states where state = ?').run(state);
        return row ?? null;
    }

    pruneSessions() {
        this.db.prepare('delete from sessions where expires_at <= ?').run(now());
    }

    // Games -----------------------------------------------------------------

    allPlatforms() {
        const platforms = this.db.prepare('select distinct platform from releases').all().map(row => row.platform);
        return orderPlatforms(platforms.length ? platforms : COMMON_PLATFORMS);
    }

    platformPreferences(userId, platforms) {
        if (userId == null) return platforms.filter(enabledByDefault);
        const insert = this.db.prepare('insert or ignore into user_platform_preferences values (?, ?, ?)');
        transaction(this.db, () => {
            for (const platform of platforms) insert.run(userId, platform, Number(enabledByDefault(platform)));
        });
        const enabled = new Set(this.db.prepare('select platform from user_platform_preferences where user_id = ? and enabled = 1').all(userId).map(row => row.platform));
        return platforms.filter(p => enabled.has(p));
    }

    savePlatformPreferences(userId, platforms, selected) {
        const enabled = new Set(selected);
        const save = this.db.prepare(`insert into user_platform_preferences values (?, ?, ?)
            on conflict(user_id, platform) do update set enabled = excluded.enabled`);
        transaction(this.db, () => {
            for (const platform of platforms) save.run(userId, platform, Number(enabled.has(platform)));
        });
    }

    popularityGameIds(coldOnly = false) {
        return this.db.prepare(`select g.id from games g ${coldOnly ? 'left join game_popularity p on p.game_id = g.id where p.game_id is null' : ''} order by g.id`)
            .all().map(row => row.id);
    }

    savePopularity(scores, timestamp) {
        const save = this.db.prepare(`insert into game_popularity values (?, ?, ?, ?)
            on conflict(game_id) do update set visits = excluded.visits, want_to_play = excluded.want_to_play, refreshed_at = excluded.refreshed_at`);
        transaction(this.db, () => {
            for (const score of scores) save.run(score.id, score.visits, score.wantToPlay, timestamp);
        });
    }

    upsertGames(games) {
        const upsert = this.db.prepare(`insert into games (id, name, slug, url, cover_image_id, art_image_id, video_id, hypes, updated_at)
            values (?, ?, ?, ?, ?, ?, ?, ?, ?)
            on conflict(id) do update set name = excluded.name, slug = excluded.slug, url = excluded.url,
                cover_image_id = excluded.cover_image_id, art_image_id = excluded.art_image_id,
                video_id = excluded.video_id, hypes = excluded.hypes, updated_at = excluded.updated_at`);
        const clear = this.db.prepare('delete from releases where game_id = ?');
        const insert = this.db.prepare('insert or ignore into releases (game_id, day, platform, precision) values (?, ?, ?, ?)');
        transaction(this.db, () => {
            for (const game of games) {
                upsert.run(game.id, game.name, game.slug ?? null, game.url ?? null, game.coverImageId ?? null,
                    game.artImageId ?? null, game.videoId ?? null, game.hypes ?? 0, now());
                clear.run(game.id);
                for (const release of game.releases) insert.run(game.id, release.day, release.platform, release.precision ?? 'day');
            }
        });
    }

    trackedGameIds() {
        return this.db.prepare('select distinct game_id from reminders').all().map(row => row.game_id);
    }

    // Release cards for a day range, one per game and day, with the viewer's reminder state
    releasesBetween(fromDay, toDay, { userId = null, platforms = null } = {}) {
        if (platforms?.length === 0) return [];
        // Per row via the primary key (game_id, day, ...): an `r.game_id in (select ... where p.day = r.day)`
        // re-read every release of that day for every row, quadratic on days with many estimates
        const platformFilter = platforms ? `and exists(select 1 from releases p where p.game_id = r.game_id and p.day = r.day and p.precision = r.precision and p.platform in (${platforms.map(() => '?').join(',')}))` : '';
        const rows = this.db.prepare(`select r.day, r.precision, g.*, group_concat(r.platform, char(31)) as platforms,
                ${POPULARITY_SQL} as popularity,
                (select count(*) from reminders m where m.game_id = g.id) as reminder_count,
                exists(select 1 from reminders m where m.game_id = g.id and m.user_id = ?) as reminded
            from releases r join games g on g.id = r.game_id left join game_popularity pop on pop.game_id = g.id
            where r.day >= ? and r.day <= ? ${platformFilter}
            group by r.day, r.precision, g.id
            order by r.day asc, ${PRECISION_RANK}, ${HOTNESS_ORDER_SQL}`)
            .all(userId, fromDay, toDay, ...(platforms ?? []));
        return withPlatforms(rows);
    }

    // The furthest release day stored, so endless calendars know where to stop
    lastReleaseDay() {
        return this.db.prepare('select max(day) as day from releases').get().day ?? null;
    }

    // The earliest release day stored, so the calendar knows how far back it can scroll
    firstReleaseDay() {
        return this.db.prepare('select min(day) as day from releases').get().day ?? null;
    }

    // Most anticipated upcoming games (each listed once, on its next release day)
    hotReleases(fromDay, toDay, { userId = null, platforms = null, limit = 60 } = {}) {
        if (platforms?.length === 0) return [];
        const platformFilter = platforms ? `and r.platform in (${platforms.map(() => '?').join(',')})` : '';
        const rows = this.db.prepare(`with next as (
                select r.game_id, min(r.day) as day from releases r where r.day >= ? and r.day <= ? ${platformFilter} group by r.game_id
            )
            select next.day, g.*,
                (select r.precision from releases r where r.game_id = g.id and r.day = next.day order by ${PRECISION_RANK} limit 1) as precision,
                (select group_concat(platform, char(31)) from releases r where r.game_id = g.id and r.day = next.day
                    and r.precision = (select r.precision from releases r where r.game_id = g.id and r.day = next.day order by ${PRECISION_RANK} limit 1)) as platforms,
                ${POPULARITY_SQL} as popularity,
                (select count(*) from reminders m where m.game_id = g.id) as reminder_count,
                exists(select 1 from reminders m where m.game_id = g.id and m.user_id = ?) as reminded
            from next join games g on g.id = next.game_id left join game_popularity pop on pop.game_id = g.id
            order by ${HOTNESS_ORDER_SQL} limit ?`)
            .all(fromDay, toDay, ...(platforms ?? []), userId, limit);
        return withPlatforms(rows);
    }

    // The viewer's reminders, each on its next release day (or without one when unannounced)
    userReminders(userId, today) {
        const rows = this.db.prepare(`select g.*,
                (select min(day) from releases r where r.game_id = g.id and r.day >= ?) as day,
                (select max(day) from releases r where r.game_id = g.id and r.day < ? and r.precision = 'day') as past_day,
                ${POPULARITY_SQL} as popularity,
                (select count(*) from reminders m where m.game_id = g.id) as reminder_count,
                1 as reminded
            from reminders m join games g on g.id = m.game_id left join game_popularity pop on pop.game_id = g.id
            where m.user_id = ?
            order by day is null, day asc, past_day desc, ${HOTNESS_ORDER_SQL}`).all(today, today, userId);
        // `day` stays the next upcoming release; released games keep it null and show `past_day`
        return rows.map(row => ({ ...this.withNextRelease(row, row.day ?? row.past_day), day: row.day, past_day: row.past_day }));
    }

    // Adds the precision and platforms of a game's release on `day` (exact before estimates)
    withNextRelease(row, day) {
        if (!day) return { ...row, precision: null, platforms: [] };
        const releases = this.db.prepare(`select r.platform, r.precision from releases r where r.game_id = ? and r.day = ?
            order by ${PRECISION_RANK}, r.platform`).all(row.id, day);
        const precision = releases[0]?.precision ?? null;
        return { ...row, day, precision, platforms: releases.filter(r => r.precision === precision).map(r => r.platform) };
    }

    // Search results, hottest first, each shown with its next release (or its latest one when all are past)
    gamesByIds(ids, userId = null, today = '0000-00-00') {
        if (!ids.length) return [];
        const rows = this.db.prepare(`select g.*,
                coalesce((select min(day) from releases r where r.game_id = g.id and r.day >= ?),
                         (select max(day) from releases r where r.game_id = g.id)) as next_day,
                ${POPULARITY_SQL} as popularity,
                (select count(*) from reminders m where m.game_id = g.id) as reminder_count,
                exists(select 1 from reminders m where m.game_id = g.id and m.user_id = ?) as reminded
            from games g left join game_popularity pop on pop.game_id = g.id
            where g.id in (${ids.map(() => '?').join(',')})
            order by ${HOTNESS_ORDER_SQL}`).all(today, userId, ...ids);
        return rows.map(row => this.withNextRelease(row, row.next_day));
    }

    platformsInUse(fromDay) {
        return this.db.prepare('select platform, count(distinct game_id) as games from releases where day >= ? group by platform order by games desc')
            .all(fromDay).map(row => row.platform);
    }

    searchLocal(text, limit = 40) {
        const pattern = `%${text.replace(/[\\%_]/g, char => `\\${char}`)}%`;
        return this.db.prepare(`select g.id, ${POPULARITY_SQL} as popularity,
                (select count(*) from reminders m where m.game_id = g.id) as reminder_count
            from games g left join game_popularity pop on pop.game_id = g.id
            where g.name like ? escape '\\' order by ${HOTNESS_ORDER_SQL} limit ?`)
            .all(pattern, limit).map(row => row.id);
    }

    gameExists(gameId) {
        return !!this.db.prepare('select 1 from games where id = ?').get(gameId);
    }

    // Reminders -------------------------------------------------------------

    setReminder(userId, gameId, enabled) {
        if (enabled) {
            this.db.prepare('insert or ignore into reminders (user_id, game_id, created_at) values (?, ?, ?)').run(userId, gameId, now());
        } else {
            this.db.prepare('delete from reminders where user_id = ? and game_id = ?').run(userId, gameId);
        }
        return this.db.prepare('select count(*) as count from reminders where game_id = ?').get(gameId).count;
    }

    // Calendar entries for a user's ICS feed
    userReleaseDays(userId) {
        return withPlatforms(this.db.prepare(`select r.day, g.id, g.name, g.url, group_concat(r.platform, char(31)) as platforms
            from reminders m join releases r on r.game_id = m.game_id and r.precision = 'day' join games g on g.id = m.game_id
            where m.user_id = ? group by r.day, g.id order by r.day`).all(userId));
    }

    // Reminders releasing on `day` that have not been emailed yet, grouped by user
    pendingNotifications(day) {
        const rows = withPlatforms(this.db.prepare(`select u.id as user_id, u.email, u.name as user_name, u.username, u.locale,
                g.id as game_id, g.name, g.url, g.cover_image_id, group_concat(r.platform, char(31)) as platforms
            from reminders m join users u on u.id = m.user_id join releases r on r.game_id = m.game_id and r.day = ? and r.precision = 'day'
            join games g on g.id = m.game_id
            where u.email is not null and u.email != '' and u.email_notifications = 1
              and not exists (select 1 from notifications n where n.user_id = u.id and n.game_id = g.id and n.day = ?)
            group by u.id, g.id order by u.id, g.name`).all(day, day));
        const byUser = new Map();
        for (const row of rows) {
            if (!byUser.has(row.user_id)) byUser.set(row.user_id, { userId: row.user_id, email: row.email, name: row.user_name, username: row.username, locale: row.locale, games: [] });
            byUser.get(row.user_id).games.push({ id: row.game_id, name: row.name, url: row.url, coverImageId: row.cover_image_id ?? null, platforms: row.platforms });
        }
        return [...byUser.values()];
    }

    markNotified(userId, gameIds, day) {
        const insert = this.db.prepare('insert or ignore into notifications (user_id, game_id, day, sent_at) values (?, ?, ?, ?)');
        transaction(this.db, () => {
            for (const gameId of gameIds) insert.run(userId, gameId, day, now());
        });
    }

    // People and follows ----------------------------------------------------

    users(viewerId = null) {
        return this.db.prepare(`select u.id, u.username, u.name,
                (select count(*) from reminders m where m.user_id = u.id) as reminder_count,
                (select count(*) from follows f where f.followee_id = u.id) as follower_count,
                exists(select 1 from follows f where f.follower_id = ? and f.followee_id = u.id) as followed
            from users u order by followed desc, lower(coalesce(u.name, u.username)), u.id`).all(viewerId);
    }

    profile(username, viewerId = null) {
        return this.db.prepare(`select u.id, u.username, u.name,
                (select count(*) from follows f where f.followee_id = u.id) as follower_count,
                (select count(*) from follows f where f.follower_id = u.id) as following_count,
                exists(select 1 from follows f where f.follower_id = ? and f.followee_id = u.id) as followed
            from users u where u.username = ?`).get(viewerId, username) ?? null;
    }

    following(userId) {
        return this.db.prepare(`select u.id, u.username, u.name from follows f join users u on u.id = f.followee_id
            where f.follower_id = ? order by lower(coalesce(u.name, u.username))`).all(userId);
    }

    followers(userId) {
        return this.db.prepare(`select u.id, u.username, u.name from follows f join users u on u.id = f.follower_id
            where f.followee_id = ? order by lower(coalesce(u.name, u.username))`).all(userId);
    }

    setFollow(followerId, followeeId, enabled) {
        if (followerId === followeeId) return false;
        if (enabled) this.db.prepare('insert or ignore into follows (follower_id, followee_id, created_at) values (?, ?, ?)').run(followerId, followeeId, now());
        else this.db.prepare('delete from follows where follower_id = ? and followee_id = ?').run(followerId, followeeId);
        return enabled;
    }

    // Applies each configured [follower, followee] username pair once both users exist;
    // runs at startup and after every login, so the order in which they first sign in does not matter
    applyDefaultFollows(pairs) {
        let applied = 0;
        for (const [follower, followee] of pairs) {
            if (this.db.prepare('select 1 from default_follows_applied where follower = ? and followee = ?').get(follower, followee)) continue;
            const from = this.getUserByUsername(follower);
            const to = this.getUserByUsername(followee);
            if (!from || !to || from.id === to.id) continue;
            transaction(this.db, () => {
                this.setFollow(from.id, to.id, true);
                this.db.prepare('insert into default_follows_applied (follower, followee, applied_at) values (?, ?, ?)').run(follower, followee, now());
            });
            applied++;
        }
        return applied;
    }

    // A user's reminders as seen by `viewerId` (bells show the viewer's own state)
    profileGames(ownerId, viewerId, today) {
        return this.userReminders(ownerId, today).map(game => ({
            ...game,
            reminded: viewerId === ownerId ? 1 : Number(!!(viewerId != null && this.db.prepare('select 1 from reminders where user_id = ? and game_id = ?').get(viewerId, game.id))),
        }));
    }

    // Events ----------------------------------------------------------------

    upsertEvent(event) {
        this.db.prepare(`insert into events (id, name, slug, description, logo_image_id, start_time, end_time, time_zone, live_stream_url, igdb_updated_at, refreshed_at)
            values (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            on conflict(id) do update set name = excluded.name, slug = excluded.slug, description = excluded.description,
                logo_image_id = excluded.logo_image_id, start_time = excluded.start_time, end_time = excluded.end_time,
                time_zone = excluded.time_zone, live_stream_url = excluded.live_stream_url,
                igdb_updated_at = excluded.igdb_updated_at, refreshed_at = excluded.refreshed_at`)
            .run(event.id, event.name, event.slug, event.description ?? null, event.logoImageId ?? null, event.startTime ?? null,
                event.endTime ?? null, event.timeZone ?? null, event.liveStreamUrl ?? null, event.updatedAt ?? null, now());
    }

    // `entries` are [{ gameId, videoId }] in airing order; games must already be cached
    setEventGames(eventId, entries) {
        const insert = this.db.prepare('insert or ignore into event_games (event_id, game_id, position, video_id) values (?, ?, ?, ?)');
        transaction(this.db, () => {
            this.db.prepare('delete from event_games where event_id = ?').run(eventId);
            entries.forEach((entry, index) => {
                if (this.gameExists(entry.gameId)) insert.run(eventId, entry.gameId, index + 1, entry.videoId ?? null);
            });
        });
    }

    getEvent(slug) {
        return this.db.prepare('select * from events where slug = ?').get(slug) ?? null;
    }

    eventIgdbUpdatedAt(eventId) {
        return this.db.prepare('select igdb_updated_at from events where id = ?').get(eventId)?.igdb_updated_at ?? null;
    }

    // Oldest first, events without a start time last. An event counts as recent until it ended
    // (or started, without an end time) before `sinceUnix`
    listEvents(sinceUnix) {
        return this.db.prepare(`select e.*, (select count(*) from event_games eg where eg.event_id = e.id) as game_count
            from events e where coalesce(e.end_time, e.start_time) >= ? or e.start_time is null
            order by e.start_time is null, e.start_time asc, e.name`).all(sinceUnix);
    }

    liveEvents(nowUnix) {
        return this.db.prepare('select * from events where start_time is not null and end_time is not null and start_time <= ? and end_time >= ?').all(nowUnix, nowUnix);
    }

    // Cards for an event in airing order, each with its next release (or latest past one)
    eventGames(eventId, userId = null, today = '0000-00-00') {
        const rows = this.db.prepare(`select g.*, eg.position, coalesce(eg.video_id, g.video_id) as video_id,
                coalesce((select min(day) from releases r where r.game_id = g.id and r.day >= ?),
                         (select max(day) from releases r where r.game_id = g.id)) as next_day,
                ${POPULARITY_SQL} as popularity,
                (select count(*) from reminders m where m.game_id = g.id) as reminder_count,
                exists(select 1 from reminders m where m.game_id = g.id and m.user_id = ?) as reminded
            from event_games eg join games g on g.id = eg.game_id left join game_popularity pop on pop.game_id = g.id
            where eg.event_id = ? order by eg.position`).all(today, userId, eventId);
        return rows.map(row => this.withNextRelease(row, row.next_day));
    }

    // For each game, the people `userId` follows who have a reminder for it: Map(gameId -> [user])
    friendsByGame(userId) {
        const map = new Map();
        if (userId == null) return map;
        const rows = this.db.prepare(`select m.game_id, u.id, u.username, u.name from follows f
            join reminders m on m.user_id = f.followee_id join users u on u.id = f.followee_id
            where f.follower_id = ? order by lower(coalesce(u.name, u.username))`).all(userId);
        for (const row of rows) {
            if (!map.has(row.game_id)) map.set(row.game_id, []);
            map.get(row.game_id).push({ id: row.id, username: row.username, name: row.name });
        }
        return map;
    }

    gameDetails(gameId) {
        const row = this.db.prepare('select details, fetched_at from game_details where game_id = ?').get(gameId);
        return row ? { ...JSON.parse(row.details), fetchedAt: row.fetched_at } : null;
    }

    saveGameDetails(gameId, details) {
        this.db.prepare(`insert into game_details (game_id, details, fetched_at) values (?, ?, ?)
            on conflict(game_id) do update set details = excluded.details, fetched_at = excluded.fetched_at`).run(gameId, JSON.stringify(details), now());
    }
}
