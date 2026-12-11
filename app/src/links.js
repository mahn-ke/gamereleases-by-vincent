// Sorts a game's IGDB websites into stores, community channels and other links by their domain,
// so the game modal can offer "buy" and "follow" shortcuts. Unknown domains count as the official site.
const KINDS = [
    { kind: 'steam', group: 'store', label: 'Steam', hosts: ['store.steampowered.com', 'steamcommunity.com'] },
    { kind: 'xbox', group: 'store', label: 'Xbox', hosts: ['xbox.com', 'microsoft.com'] },
    { kind: 'playstation', group: 'store', label: 'PlayStation', hosts: ['store.playstation.com', 'playstation.com'] },
    { kind: 'nintendo', group: 'store', label: 'Nintendo', hosts: ['nintendo.com', 'nintendo.de', 'nintendo.co.uk', 'nintendo.co.jp'] },
    { kind: 'epic', group: 'store', label: 'Epic Games', hosts: ['store.epicgames.com', 'epicgames.com'] },
    { kind: 'gog', group: 'store', label: 'GOG', hosts: ['gog.com'] },
    { kind: 'itch', group: 'store', label: 'itch.io', hosts: ['itch.io'] },
    { kind: 'apple', group: 'store', label: 'App Store', hosts: ['apps.apple.com', 'itunes.apple.com'] },
    { kind: 'google-play', group: 'store', label: 'Google Play', hosts: ['play.google.com'] },
    { kind: 'discord', group: 'community', label: 'Discord', hosts: ['discord.gg', 'discord.com', 'discordapp.com'] },
    { kind: 'youtube', group: 'community', label: 'YouTube', hosts: ['youtube.com', 'youtu.be'] },
    { kind: 'twitch', group: 'community', label: 'Twitch', hosts: ['twitch.tv'] },
    { kind: 'twitter', group: 'community', label: 'X / Twitter', hosts: ['twitter.com', 'x.com'] },
    { kind: 'bluesky', group: 'community', label: 'Bluesky', hosts: ['bsky.app'] },
    { kind: 'instagram', group: 'community', label: 'Instagram', hosts: ['instagram.com'] },
    { kind: 'facebook', group: 'community', label: 'Facebook', hosts: ['facebook.com'] },
    { kind: 'reddit', group: 'community', label: 'Reddit', hosts: ['reddit.com'] },
    { kind: 'tiktok', group: 'community', label: 'TikTok', hosts: ['tiktok.com'] },
];
const SKIPPED = ['wikipedia.org', 'fandom.com', 'wikia.com', 'igdb.com'];

export function classifyLinks(urls) {
    const seen = new Set();
    const links = [];
    for (const url of urls) {
        let parsed;
        try { parsed = new URL(url); } catch { continue; }
        if (!['http:', 'https:'].includes(parsed.protocol)) continue;
        const host = parsed.hostname.replace(/^www\./, '').toLowerCase();
        const matches = candidate => host === candidate || host.endsWith(`.${candidate}`);
        if (SKIPPED.some(matches)) continue;
        const known = KINDS.find(entry => entry.hosts.some(matches));
        const press = /press|presskit|media-kit/i.test(parsed.pathname + parsed.hostname);
        const entry = known ?? (press ? { kind: 'press', group: 'other', label: null } : { kind: 'website', group: 'other', label: null });
        const key = known ? known.kind : parsed.href;
        if (seen.has(key)) continue;
        seen.add(key);
        links.push({ url: parsed.href, kind: entry.kind, group: entry.group, label: entry.label });
    }
    return links;
}
