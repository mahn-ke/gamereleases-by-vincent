import { EVENT_ORDERS } from './event-orders.js';

// Only the big showcases are shown: Summer Game Fest, The Game Awards, Nintendo's own Directs,
// Xbox and PlayStation showcases (incl. State of Play), PC Gaming Show and gamescom ONL.
// "Direct" alone is not enough: indie showcases borrow the name ("Monster Taming Direct").
const NINTENDO = /\bnintendo\b|\bpikmin\b|\bzelda\b|\bmario\b|\bpok[eé]mon\b|\bmetroid\b|\bkirby\b|\bsplatoon\b|\banimal crossing\b|\bfire emblem\b|\bxenoblade\b|\bsmash bros\b|\bdonkey kong\b/i;
const SHOWCASES = [
    // The main show only, not the partner showcases "…: Summer Game Fest 2026 Edition"
    /^summer game fest\b/i,
    /^the game awards\b/i,
    name => /\bdirect\b/i.test(name) && NINTENDO.test(name) && !/\bmodding\b|\bfan\b/i.test(name),
    /\bxbox\b/i,
    /\bplaystation\b|\bstate of play\b/i,
    /\bpc gaming show\b/i,
    /\bopening night live\b/i,
];

export function isShowcase(name) {
    return SHOWCASES.some(rule => typeof rule === 'function' ? rule(String(name)) : rule.test(String(name)));
}

const ROMAN = new Map([['ii', '2'], ['iii', '3'], ['iv', '4'], ['vi', '6'], ['vii', '7'], ['viii', '8'], ['ix', '9']]);

// Comparable word list: case, accents, punctuation, "&" and roman numerals don't matter
export function nameTokens(name) {
    return String(name).normalize('NFKD').replace(/[̀-ͯ]/g, '').toLowerCase()
        .replace(/&/g, ' and ').replace(/['’]/g, '').split(/[^a-z0-9]+/).filter(Boolean)
        .map(word => ROMAN.get(word) ?? word);
}

const isPrefix = (short, long) => short.length < long.length && short.every((word, i) => long[i] === word);

// Airing order for an event's games: the curated list first (if any), then games in the
// order IGDB editors attached their trailers (video IDs ascend as they are added, which
// during a live show follows the broadcast), then games listed without a trailer.
// `names` maps game ID to name. Returns [{ gameId, videoId }].
export function orderEventGames({ eventName, gameIds, videos, names, curated = EVENT_ORDERS.get(eventName) }) {
    const trailer = new Map();
    const base = [];
    const add = id => { if (Number.isInteger(id) && !base.includes(id)) base.push(id); };
    for (const video of [...videos].sort((a, b) => a.id - b.id)) {
        if (!Number.isInteger(video.gameId)) continue;
        if (!trailer.has(video.gameId)) trailer.set(video.gameId, video.videoId);
        add(video.gameId);
    }
    for (const id of gameIds) add(id);

    const ordered = [];
    if (curated?.length) {
        const candidates = base.filter(id => names.has(id)).map(id => ({ id, tokens: nameTokens(names.get(id)) }));
        const entries = curated.map(entry => typeof entry === 'string' ? [entry] : [entry.name, ...(entry.aliases ?? [])])
            .map(list => list.map(nameTokens));
        const slots = new Array(entries.length).fill(null);
        const taken = new Set();
        const same = (a, b) => a.length === b.length && a.every((word, i) => word === b[i]);
        // Exact names first, so "BioShock" never steals "BioShock: Memento Mori"
        entries.forEach((spellings, index) => {
            const hit = candidates.find(c => !taken.has(c.id) && spellings.some(s => same(s, c.tokens)));
            if (hit) { slots[index] = hit.id; taken.add(hit.id); }
        });
        // Then the shortest unclaimed name that extends a curated one or vice versa ("The Cube" ~ "The Cube: Remastered")
        entries.forEach((spellings, index) => {
            if (slots[index] != null) return;
            const hits = candidates.filter(c => !taken.has(c.id) && spellings.some(s => isPrefix(s, c.tokens) || isPrefix(c.tokens, s)))
                .sort((a, b) => a.tokens.length - b.tokens.length);
            if (hits[0]) { slots[index] = hits[0].id; taken.add(hits[0].id); }
        });
        ordered.push(...slots.filter(id => id != null));
    }
    for (const id of base) if (!ordered.includes(id)) ordered.push(id);
    return ordered.map(gameId => ({ gameId, videoId: trailer.get(gameId) ?? null }));
}

export function eventState(event, nowUnix) {
    if (!event.start_time) return 'unscheduled';
    if (nowUnix < event.start_time) return 'upcoming';
    if (event.end_time && nowUnix <= event.end_time) return 'live';
    return 'past';
}

// Keeps events in sync with IGDB: all recent and upcoming events every sync interval, and
// each event that is live right now (between its IGDB start and end time) every minute.
// Events without a start or end time are never polled live.
export class EventSync {
    constructor({ store, igdb, popscore = null, log = console, clock = () => new Date(),
        lookbackDays = 400, intervalMs = 6 * 60 * 60 * 1000, liveIntervalMs = 60 * 1000 }) {
        Object.assign(this, { store, igdb, popscore, log, clock, lookbackDays, intervalMs, liveIntervalMs });
        this.running = null;
    }

    nowUnix() {
        return Math.floor(this.clock().getTime() / 1000);
    }

    get since() {
        return this.nowUnix() - this.lookbackDays * 86400;
    }

    // Saves one IGDB event with its games. Unchanged events are skipped unless forced;
    // `allGames` refetches every game (release dates may have moved), otherwise only new ones.
    async save(event, { force = false, allGames = true } = {}) {
        if (!force && event.updatedAt != null && this.store.eventIgdbUpdatedAt(event.id) === event.updatedAt) return false;
        const videos = await this.igdb.gameVideos(event.videoIds);
        const ids = [...new Set([...event.gameIds, ...videos.map(v => v.gameId).filter(Number.isInteger)])];
        const fetch = allGames ? ids : ids.filter(id => !this.store.gameExists(id));
        if (fetch.length) this.store.upsertGames(await this.igdb.gamesByIds(fetch));
        const names = new Map(this.store.gamesByIds(ids).map(game => [game.id, game.name]));
        this.store.upsertEvent(event);
        this.store.setEventGames(event.id, orderEventGames({ eventName: event.name, gameIds: event.gameIds, videos, names }));
        if (fetch.length) this.popscore?.requestCold();
        return true;
    }

    async run() {
        if (this.running) return this.running;
        this.running = (async () => {
            if (!this.igdb.configured) return 0;
            const events = (await this.igdb.events(this.since)).filter(event => isShowcase(event.name));
            let changed = 0;
            this.progress = { done: 0, total: events.length };
            for (const event of events) {
                try {
                    if (await this.save(event)) changed++;
                } catch (error) {
                    this.log.error(`Syncing event ${event.name} failed:`, error.message);
                }
                this.progress = { done: this.progress.done + 1, total: events.length };
            }
            this.store.setMeta('last_event_sync', this.clock().toISOString());
            this.log.info(`IGDB events: ${events.length} recent or upcoming, ${changed} updated`);
            return changed;
        })().finally(() => { this.running = null; this.progress = null; });
        return this.running;
    }

    // For the admin page
    status() {
        return { configured: this.igdb.configured, running: Boolean(this.running), progress: this.progress ?? null, lastSync: this.store.getMeta('last_event_sync') };
    }

    // One request for the event plus at most one for trailers and one for new games per
    // live event and minute: far below IGDB's limit of 4 requests per second
    async refreshLive() {
        if (!this.igdb.configured || this.running || this.refreshingLive) return 0;
        this.refreshingLive = true;
        let refreshed = 0;
        try {
            for (const stored of this.store.liveEvents(this.nowUnix())) {
                try {
                    const event = await this.igdb.eventById(stored.id);
                    if (event && await this.save(event, { allGames: false })) refreshed++;
                } catch (error) {
                    this.log.error(`Live refresh of ${stored.name} failed:`, error.message);
                }
            }
        } finally {
            this.refreshingLive = false;
        }
        return refreshed;
    }

    start() {
        const sync = () => this.run().catch(error => this.log.error('IGDB event sync failed:', error.message));
        sync();
        this.timer = setInterval(sync, this.intervalMs);
        this.liveTimer = setInterval(() => this.refreshLive(), this.liveIntervalMs);
        this.timer.unref?.();
        this.liveTimer.unref?.();
    }

    stop() {
        clearInterval(this.timer);
        clearInterval(this.liveTimer);
    }
}
