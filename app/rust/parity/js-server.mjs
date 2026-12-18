// Starts the UNCHANGED JS app (main.js) with a frozen clock and IGDB/Twitch/YouTube pointed at fakes,
// configured by the same environment variables as the Rust binary.
const NOW_MS = Number(process.env.GAMERELEASES_TEST_NOW_MS);
if (Number.isFinite(NOW_MS)) {
    const RealDate = Date;
    globalThis.Date = class FrozenDate extends RealDate {
        constructor(...args) {
            if (args.length === 0) super(NOW_MS);
            else super(...args);
        }
        static now() { return NOW_MS; }
    };
}
const rewrites = [
    ['https://api.igdb.com/v4', process.env.GAMERELEASES_TEST_IGDB_URL],
    ['https://id.twitch.tv/oauth2/token', process.env.GAMERELEASES_TEST_TWITCH_TOKEN_URL],
    ['https://i.ytimg.com', process.env.GAMERELEASES_TEST_YOUTUBE_URL],
].filter(([, to]) => to);
const realFetch = globalThis.fetch;
globalThis.fetch = (input, init) => {
    if (typeof input === 'string' || input instanceof URL) {
        const url = String(input);
        const hit = rewrites.find(([from]) => url.startsWith(from));
        if (hit) input = hit[1] + url.slice(hit[0].length);
    }
    return realFetch(input, init);
};
await import('../../main.js');
