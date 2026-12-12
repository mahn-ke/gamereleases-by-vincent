// The one way games are ranked wherever an order is neither chronological nor alphabetical: hottest first
// (IGDB hypes, as the badges show), then the most popular (IGDB visits and want-to-play), then the most
// reminded here, then by name. SQL and JavaScript use the same rule, so a game never ranks differently
// on another page or view.

// Needs `left join game_popularity pop on pop.game_id = g.id` in the query
export const POPULARITY_SQL = '(coalesce(pop.visits, 0) + coalesce(pop.want_to_play, 0)) * 0.5';

// Needs the columns `popularity` (POPULARITY_SQL) and `reminder_count` in the select
export const HOTNESS_ORDER_SQL = 'g.hypes desc, popularity desc, reminder_count desc, g.name asc, g.id asc';

// Names compare like SQLite's default (by character code), so ties break the same way in both
const byName = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

export function byHotness(a, b) {
    return (b.hypes ?? 0) - (a.hypes ?? 0)
        || (b.popularity ?? 0) - (a.popularity ?? 0)
        || (b.reminder_count ?? 0) - (a.reminder_count ?? 0)
        || byName(String(a.name ?? ''), String(b.name ?? ''))
        || (a.id ?? 0) - (b.id ?? 0);
}
