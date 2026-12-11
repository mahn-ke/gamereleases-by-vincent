import { addDays, dayInZone, dayToUnix } from './time.js';

export class Sync {
    constructor({ store, igdb, config, popscore = null, log = console, clock = () => new Date() }) {
        this.store = store;
        this.igdb = igdb;
        this.config = config;
        this.log = log;
        this.clock = clock;
        this.running = null;
        this.popscore = popscore;
        // Shown on the admin page: the run in progress, and how the last one ended
        this.progress = null;
        this.lastError = null;
        this.lastResult = null;
        this.nextRunAt = null;
    }

    // Tracked games are refreshed individually so reminders outside the window stay current
    async refreshTracked() {
        const ids = this.store.trackedGameIds();
        if (!ids.length || !this.igdb.configured) return 0;
        const games = await this.igdb.gamesByIds(ids);
        this.store.upsertGames(games);
        this.popscore?.requestCold();
        return games.length;
    }

    async run(now = this.clock()) {
        if (this.running) return this.running;
        this.running = (async () => {
            if (!this.igdb.configured) {
                this.log.warn('IGDB sync skipped: TWITCH_CLIENT_ID / TWITCH_CLIENT_SECRET are not set');
                return;
            }
            const today = dayInZone(now, this.config.timeZone);
            const from = dayToUnix(addDays(today, -this.config.syncDaysBack));
            const to = dayToUnix(addDays(today, this.config.syncDaysAhead + 1));
            this.progress = { phase: 'window', fetched: 0, total: null, startedAt: this.clock().toISOString() };
            try {
                const games = await this.igdb.gamesReleasingBetween(from, to, ({ fetched, total }) => {
                    this.progress = { ...this.progress, fetched, total };
                });
                this.progress = { ...this.progress, phase: 'saving' };
                this.store.upsertGames(games);
                this.popscore?.requestCold();
                this.progress = { ...this.progress, phase: 'tracked' };
                const tracked = await this.refreshTracked();
                this.store.setMeta('last_sync', this.clock().toISOString());
                this.store.pruneSessions();
                this.lastError = null;
                this.lastResult = { games: games.length, tracked };
                this.log.info(`IGDB sync: ${games.length} games in window, ${tracked} tracked refreshed`);
            } catch (error) {
                this.lastError = { message: error.message, at: this.clock().toISOString() };
                throw error;
            }
        })().finally(() => { this.running = null; this.progress = null; });
        return this.running;
    }

    status() {
        return {
            configured: this.igdb.configured,
            running: Boolean(this.running),
            progress: this.progress,
            lastSync: this.store.getMeta('last_sync'),
            lastResult: this.lastResult,
            lastError: this.lastError,
            nextRun: this.nextRunAt,
        };
    }

    start() {
        const tick = () => {
            this.nextRunAt = new Date(this.clock().getTime() + this.config.syncIntervalMs).toISOString();
            return this.run().catch(error => this.log.error('IGDB sync failed:', error.message));
        };
        tick();
        this.timer = setInterval(tick, this.config.syncIntervalMs);
        this.timer.unref?.();
    }

    stop() {
        clearInterval(this.timer);
    }
}
