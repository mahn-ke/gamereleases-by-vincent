import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { html, raw, toString } from './html.js';
import { coverUrl } from './igdb.js';
import { addDays, dayInZone, estimateStart } from './time.js';
import { eventState } from './events.js';
import { classifyLinks } from './links.js';

const icon = {
    bell: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 22a2.5 2.5 0 0 0 2.45-2h-4.9A2.5 2.5 0 0 0 12 22Zm7-6V11a7 7 0 0 0-5.5-6.84V3.5a1.5 1.5 0 0 0-3 0v.66A7 7 0 0 0 5 11v5l-2 2v1h18v-1Z"/></svg>'),
    play: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5v14l11-7z"/></svg>'),
    pad: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 6h10a5 5 0 0 1 4.9 6l-1 4.6a2.6 2.6 0 0 1-4.5 1.2L14.3 15H9.7l-2.1 2.8a2.6 2.6 0 0 1-4.5-1.2l-1-4.6A5 5 0 0 1 7 6Zm1 3v2H6v2h2v2h2v-2h2v-2h-2V9Zm8.5 0a1.25 1.25 0 1 0 0 2.5 1.25 1.25 0 0 0 0-2.5Zm-2 3a1.25 1.25 0 1 0 0 2.5 1.25 1.25 0 0 0 0-2.5Z"/></svg>'),
    flame: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M13.5 1s.7 2.6.7 4.7c0 2-1.3 3.6-3.3 3.6S7.6 7.7 7.6 5.7l.03-.4A11.6 11.6 0 0 0 5 13a7 7 0 0 0 14 0c0-5.1-2.4-9.6-5.5-12Zm-1.8 18c-1.8 0-3.2-1.4-3.2-3.1 0-1.6 1-2.7 2.8-3.1 1.8-.4 3.6-1.2 4.6-2.6.4 1.3.6 2.6.6 4A5 5 0 0 1 11.7 19Z"/></svg>'),
    calendar: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 2v2H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2h-2V2h-2v2H9V2Zm-2 8h14v10H5Zm2 2v2h2v-2Zm4 0v2h2v-2Zm4 0v2h2v-2Z"/></svg>'),
    home: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3 2 12h3v8h5v-6h4v6h5v-8h3Z"/></svg>'),
    search: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M10 2a8 8 0 0 1 6.32 12.9l5.39 5.4-1.41 1.4-5.4-5.39A8 8 0 1 1 10 2Zm0 2a6 6 0 1 0 0 12 6 6 0 0 0 0-12Z"/></svg>'),
    check: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Zm-1.2 14.2L6.6 12l1.4-1.4 2.8 2.8 5.2-5.2 1.4 1.4Z"/></svg>'),
    filter: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 4h18l-7 9v6l-4 2v-8Z"/></svg>'),
    trophy: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 2h10v2h4v3a5 5 0 0 1-4.6 5A5 5 0 0 1 13 15.9V18h3v2H8v-2h3v-2.1A5 5 0 0 1 7.6 12 5 5 0 0 1 3 7V4h4Zm0 4H5v1a3 3 0 0 0 2 2.8Zm10 0v3.8A3 3 0 0 0 19 7V6Z"/></svg>'),
    people: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8Zm7.5 0a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7ZM9 13c-4 0-7 2-7 4.5V20h14v-2.5C16 15 13 13 9 13Zm7.6.1A5.6 5.6 0 0 1 18 17.5V20h4v-2.2c0-2.2-2.4-4.2-5.4-4.7Z"/></svg>'),
    link: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M10.6 13.4a1 1 0 0 1 0-1.4l.03-.03a1 1 0 0 1 1.4 1.4 2 2 0 0 0 0 2.83l-.01-.01a2 2 0 0 0 2.83 0l3.53-3.54a2 2 0 0 0 0-2.83 2 2 0 0 0-2.83 0l-.7.7a1 1 0 1 1-1.42-1.4l.71-.72a4 4 0 0 1 5.66 5.66l-3.54 3.54a4 4 0 0 1-5.66 0 4 4 0 0 1 0-5.66Zm2.8-2.8a1 1 0 0 1 0 1.4 1 1 0 0 1-1.4-1.4 2 2 0 0 0 0-2.83 2 2 0 0 0-2.83 0L5.64 11.3a2 2 0 0 0 0 2.83 2 2 0 0 0 2.83 0l.7-.7a1 1 0 0 1 1.42 1.4l-.71.72a4 4 0 0 1-5.66-5.66l3.54-3.54a4 4 0 0 1 5.66 0 4 4 0 0 1 0 5.66Z"/></svg>'),
    chevron: raw('<svg class="chevron" viewBox="0 0 24 24" aria-hidden="true"><path d="M7.4 8.6 12 13.2l4.6-4.6L18 10l-6 6-6-6Z"/></svg>'),
    refresh: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M17.65 6.35A8 8 0 1 0 19.73 14h-2.08A6 6 0 1 1 12 6c1.66 0 3.14.69 4.22 1.78L13 11h7V4Z"/></svg>'),
    cards: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 3h8v8H3Zm10 0h8v8h-8ZM3 13h8v8H3Zm10 0h8v8h-8Z"/></svg>'),
    month: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 2v2H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2h-2V2h-2v2H9V2ZM5 9h3v3H5Zm5 0h4v3h-4Zm6 0h3v3h-3ZM5 14h3v3H5Zm5 0h4v3h-4Zm6 0h3v3h-3Z"/></svg>'),
    live: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="5"/></svg>'),
    shield: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2 4 5v6c0 5 3.4 9.7 8 11 4.6-1.3 8-6 8-11V5Zm-1.2 13.6-3.5-3.5 1.4-1.4 2.1 2.1 4.6-4.6 1.4 1.4Z"/></svg>'),
    user: raw('<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 12a5 5 0 1 0 0-10 5 5 0 0 0 0 10Zm0 2c-5 0-9 2.5-9 5.5V22h18v-2.5c0-3-4-5.5-9-5.5Z"/></svg>'),
};

// Static files are cached for an hour; content-hashed URLs make browsers fetch changes right away
const assetVersion = file => createHash('sha256').update(readFileSync(new URL(`../public/${file}`, import.meta.url))).digest('hex').slice(0, 10);
const ASSETS = { css: `/static/app.css?v=${assetVersion('app.css')}`, js: `/static/app.js?v=${assetVersion('app.js')}` };

// Hotness levels 1–5 by IGDB hypes; below the first threshold a game gets no badge
const HEAT_THRESHOLDS = [5, 15, 40, 100, 250];
const ANTICIPATED_HYPES = HEAT_THRESHOLDS[0];
const heatLevel = hypes => HEAT_THRESHOLDS.filter(min => (hypes ?? 0) >= min).length;
// Five rising bars, the first `level` of them filled; the badge's text names the level for screen readers
const heatBars = level => html`<span class="heat-bars" aria-hidden="true">${HEAT_THRESHOLDS.map((_, i) => html`<i${i < level ? html` class="on"` : ''}></i>`)}</span>`;
// Year estimates can hold over a thousand games; show the most anticipated first
const TENTATIVE_PREVIEW = 24;
const PRECISION_ORDER = ['month', 'quarter', 'year'];
const TIME_ZONE = 'Europe/Berlin';

function query(params) {
    const search = new URLSearchParams();
    for (const [key, value] of Object.entries(params)) {
        for (const item of [].concat(value ?? [])) if (item !== '' && item != null) search.append(key, item);
    }
    const text = search.toString();
    return text ? `?${text}` : '';
}

// Fills `{name}` placeholders in translated text with HTML fragments (icons, links), escaping the rest
function fill(text, fragments) {
    // One wrapping span, so flex containers like .empty don't put gaps around the fragments
    return html`<span>${text.split(/(\{\w+\})/).map(part => {
        const name = /^\{(\w+)\}$/.exec(part)?.[1];
        return name && name in fragments ? fragments[name] : part;
    })}</span>`;
}

// **bold** in translated text becomes <strong>; everything else stays escaped
function emphasize(text) {
    return text.split(/\*\*(.+?)\*\*/).map((part, i) => i % 2 ? html`<strong>${part}</strong>` : part);
}

function filterQuery(ctx) {
    return ctx.filterOverride ? { filtered: '1', platform: ctx.platforms } : {};
}

function filterState(ctx) {
    return ctx.filterOverride ? html`<input type="hidden" name="filtered" value="1">${ctx.platforms.map(p => html`<input type="hidden" name="platform" value="${p}">`)}` : '';
}

function filterOptions(ctx) {
    return ctx.allPlatforms.map(p => html`<input type="hidden" name="option" value="${p}">`);
}

function bell(game, ctx) {
    const { t } = ctx;
    const label = game.reminded ? t('removeReminderFor', game.name) : t('remindMeAbout', game.name);
    if (!ctx.user) {
        return html`<a class="bell" href="/login${query({ return: ctx.path })}" title="${t('logInToRemind')}" aria-label="${label}">${icon.bell}</a>`;
    }
    return html`<button type="button" class="bell${game.reminded ? ' on' : ''}" data-game="${game.id}" aria-pressed="${game.reminded ? 'true' : 'false'}" title="${label}" aria-label="${label}">${icon.bell}</button>`;
}

// People the viewer follows who also track this game: the first one's avatar, and with more a faded
// "+N" avatar tucked behind it; tapping either opens the full list in a popover (absolute, so nothing around it moves)
// Platform list, or an italic "Unknown"
function platformList(game, t) {
    return game.platforms.length ? game.platforms.join(' / ') : html`<em>${t('platformsUnknown')}</em>`;
}

function friendAvatars(game, ctx) {
    const friends = ctx.friendsByGame?.get(game.id) ?? [];
    if (!friends.length) return '';
    const label = ctx.t('alsoFollowing', friends.map(friend => friend.username).join(', '));
    const [first, second] = friends;
    return html`<details class="friends">
        <summary title="${label}" aria-label="${label}">${avatar(first, 'small')}${second ? html`<span class="avatar small more-friends hue-${avatarHue(second.username)}" aria-hidden="true">+${friends.length - 1}</span>` : ''}</summary>
        <span class="friends-list">${friends.map(friend => html`<a class="friends-person" href="/u/${encodeURIComponent(friend.username)}">${avatar(friend, 'small')}<span>${friend.username}</span></a>`)}</span>
    </details>`;
}

function card(game, ctx, { wide = false, showDay = false, numbered = false } = {}) {
    const { t } = ctx;
    const cover = coverUrl(game.cover_image_id);
    const art = wide ? coverUrl(game.art_image_id, 't_screenshot_big') : null;
    const heat = heatLevel(game.hypes);
    const tentative = game.day && game.precision && game.precision !== 'day';
    const dayText = tentative ? t.estimateLabel(game.precision, game.day, { withYear: true })
        : game.day ? (showDay ? t.dayLabel(game.day, ctx.today) : null) : (showDay ? t('noDateYet') : null);
    const coverLink = (className, image, badges) => html`<a class="${className}${badges && heat ? ` heat-${heat}` : ''}" href="${game.url || '#'}" target="_blank" rel="noopener" data-game-detail="${game.id}">
            ${image ? html`<img src="${image}" alt="${t('cover', game.name)}" loading="lazy">` : html`<span class="noimg">${icon.pad}<span>${t('noImage')}</span></span>`}
            ${badges ? html`${heat ? html`<span class="badge heat heat-${heat}" title="${t('hypesOnIgdb', game.hypes)}">${icon.flame}${heatBars(heat)}${t(`heat${heat}`)}</span>` : ''}
            ${numbered && game.position ? html`<span class="badge order" title="${t('shownAs', game.position)}">#${game.position}</span>` : ''}` : ''}
        </a>`;
    // Featured cards: the artwork with the badges, and the cover to its right at the same height
    return html`<article class="card${wide ? ' wide' : ''}">
        ${art ? html`<div class="feature-media">${coverLink('cover art', art, true)}${cover ? coverLink('cover', cover, false) : ''}</div>`
            : coverLink('cover', cover, true)}
        <div class="meta">
            <h3><span>${game.name}</span></h3>
            <p class="platforms">${icon.pad}<span>${platformList(game, t)}</span></p>
            ${dayText ? html`<p class="when${tentative ? ' est' : ''}"${tentative ? html` title="${t('tentativeDate')}"` : ''}>${icon.calendar}<span>${dayText}</span></p>` : ''}
            <div class="actions">
                ${game.video_id ? html`<a class="play" href="https://www.youtube.com/watch?v=${game.video_id}" target="_blank" rel="noopener" title="${t('watchTrailer')}" aria-label="${t('watchTrailerOf', game.name)}">${icon.play}</a>` : html`<span class="play disabled" aria-hidden="true">${icon.play}</span>`}
                ${bell(game, ctx)}
                ${friendAvatars(game, ctx)}
            </div>
        </div>
    </article>`;
}

function grid(games, ctx, options = {}) {
    // The two most anticipated releases of a day get the wide treatment, like the featured row
    const featured = options.feature ? new Set(games.filter(g => g.hypes >= ANTICIPATED_HYPES && g.art_image_id && (g.precision ?? 'day') === 'day').slice(0, 2).map(g => g.id)) : new Set();
    // They get their own row first; the normal covers continue below
    const cards = list => list.map(game => card(game, ctx, { wide: featured.has(game.id), showDay: options.showDay, numbered: options.numbered }));
    if (!featured.size) return html`<div class="grid">${cards(games)}</div>`;
    const rest = games.filter(g => !featured.has(g.id));
    return html`<div class="grid featured">${cards(games.filter(g => featured.has(g.id)))}</div>${rest.length ? html`<div class="grid">${cards(rest)}</div>` : ''}`;
}

// Card/month switch; `scope` is 'profile' or 'discovery', each saved separately
function viewToggle(ctx, scope) {
    const { t } = ctx;
    const current = ctx.views?.[scope] ?? 'grid';
    const option = (view, label, iconSvg) => html`<button type="submit" name="view" value="${view}" class="${current === view ? 'active' : ''}" aria-pressed="${current === view ? 'true' : 'false'}" title="${label}" aria-label="${label}">${iconSvg}</button>`;
    return html`<form method="post" action="/view" class="view-toggle">
        <input type="hidden" name="scope" value="${scope}">
        <input type="hidden" name="return" value="${ctx.path}">
        ${option('grid', t('viewGrid'), icon.cards)}${option('month', t('viewMonth'), icon.month)}
    </form>`;
}

// Cards or month calendars, depending on the scope's saved view
function gamesView(games, ctx, scope, options = {}) {
    return ctx.views?.[scope] === 'month' ? monthCalendar(games, ctx, options) : grid(games, ctx, options);
}

// Cells have a fixed height, so every month (and every page of a section) is equally tall
const MONTH_CELL_LIMIT = 3;

function miniGame(game, ctx) {
    const cover = coverUrl(game.cover_image_id, 't_cover_small');
    const label = game.reminded ? ctx.t('removeReminderFor', game.name) : ctx.t('remindMeAbout', game.name);
    const bellControl = ctx.user
        ? html`<button type="button" class="bell mini${game.reminded ? ' on' : ''}" data-game="${game.id}" aria-pressed="${game.reminded ? 'true' : 'false'}" title="${label}" aria-label="${label}">${icon.bell}</button>`
        : html`<a class="bell mini" href="/login${query({ return: ctx.path })}" title="${ctx.t('logInToRemind')}" aria-label="${label}">${icon.bell}</a>`;
    const estimate = game.day && (game.precision ?? 'day') !== 'day' ? ctx.t.estimateLabel(game.precision, game.day, { withYear: true }) : null;
    return html`<div class="mini-game${estimate ? ' estimate' : ''}"${estimate ? html` title="${ctx.t('tentativeDate')}: ${estimate}"` : ''}>
        <a class="mini-cover" href="${game.url || '#'}" target="_blank" rel="noopener" data-game-detail="${game.id}">${cover ? html`<img src="${cover}" alt="" loading="lazy">` : icon.pad}</a>
        <a class="mini-name" href="${game.url || '#'}" target="_blank" rel="noopener" data-game-detail="${game.id}" title="${estimate ? `${game.name} (${estimate})` : game.name}">${game.name}</a>
        ${bellControl}
    </div>`;
}

// Agenda (phones): one row per game under its day, or under its estimate ("Vsl. Q1 2027")
function agendaRow(game, ctx) {
    const cover = coverUrl(game.cover_image_id, 't_cover_small');
    return html`<div class="agenda-row">
        <a class="agenda-cover" href="${game.url || '#'}" target="_blank" rel="noopener" data-game-detail="${game.id}">${cover ? html`<img src="${cover}" alt="" loading="lazy">` : icon.pad}</a>
        <a class="agenda-name" href="${game.url || '#'}" target="_blank" rel="noopener" data-game-detail="${game.id}"><strong>${game.name}</strong><small>${platformList(game, ctx.t)}</small></a>
        ${friendAvatars(game, ctx)}
        ${bell(game, ctx)}
    </div>`;
}

function agenda(groups, ctx) {
    if (!groups.length) return html`<p class="agenda-empty">${ctx.t('noGamesThisMonth')}</p>`;
    return html`<div class="agenda">${groups.map(group => group.month ? html`<h3 class="agenda-month">${group.month}</h3>` : html`<section class="agenda-group">
        ${group.label ? html`<h4 class="agenda-date${group.today ? ' today' : ''}${group.estimate ? ' estimate' : ''}">${group.label}</h4>` : ''}
        ${group.games.map(game => agendaRow(game, ctx))}
    </section>`)}</div>`;
}

// Month grids (Monday first) with each game on its release day. Estimated dates (month,
// quarter, year) are listed under their month, games without a date after all months.
// `month` forces one month even when empty; `descending` lists the newest month first;
// `dayLink(day)` links "+N more" on busy days.
// With `pageKey`, only one month is shown at a time, starting at the current month, with links to the
// previous and next month up to the last one with games; the month is kept in the URL as
// ?m_<pageKey>=YYYY-MM, so each section pages on its own.
function monthCalendar(games, ctx, { month = null, descending = false, dayLink = null, pageKey = null, previousNext = null } = {}) {
    const { t } = ctx;
    const byMonth = new Map();
    const undated = [];
    for (const game of games) {
        if (!game.day) { undated.push(game); continue; }
        // Estimates sit on the first day of their period: "Q4 2026" on October 1st
        const estimate = (game.precision ?? 'day') !== 'day';
        const day = estimate ? estimateStart(game.precision, game.day) : game.day;
        const key = day.slice(0, 7);
        if (!byMonth.has(key)) byMonth.set(key, { days: new Map() });
        const days = byMonth.get(key).days;
        if (!days.has(day)) days.set(day, []);
        days.get(day).push(game);
    }
    // Exact dates before estimates within a day
    for (const { days } of byMonth.values()) for (const list of days.values()) list.sort((a, b) => ((a.precision ?? 'day') !== 'day') - ((b.precision ?? 'day') !== 'day'));
    if (month && !byMonth.has(month.slice(0, 7))) byMonth.set(month.slice(0, 7), { days: new Map() });
    // Paged sections run without gaps from the current month to the furthest month with games
    // (back in time for `descending`), so empty months in between can be paged through too
    const current = ctx.today.slice(0, 7);
    if (pageKey && byMonth.size) {
        const known = [...byMonth.keys()].sort();
        const last = known.at(-1) > current ? known.at(-1) : current;
        for (let key = known[0] < current ? known[0] : current; key <= last; key = addDays(`${key}-01`, 31).slice(0, 7)) {
            if (!byMonth.has(key)) byMonth.set(key, { days: new Map() });
        }
    }
    const keys = [...byMonth.keys()].sort();
    if (descending) keys.reverse();
    let shown = keys;
    let arrows = previousNext;
    if (pageKey && keys.length) {
        const param = `m_${pageKey}`;
        // Opens on the current month; earlier months only hold estimates whose period has begun
        const requested = keys.indexOf(ctx.query?.[param]);
        const index = requested >= 0 ? requested : Math.max(0, keys.indexOf(current));
        shown = [keys[index]];
        const link = key => {
            const params = new URLSearchParams();
            for (const [name, value] of Object.entries(ctx.query ?? {})) for (const item of [].concat(value)) if (name !== param) params.append(name, item);
            params.set(param, key);
            return `${ctx.basePath}?${params}#months-${pageKey}`;
        };
        if (keys.length > 1) arrows = { previous: keys[index - 1] && link(keys[index - 1]), next: keys[index + 1] && link(keys[index + 1]) };
    }
    const label = key => t.monthYear(Date.parse(`${key}-01T12:00:00Z`) / 1000, 'UTC');
    // Arrows only, right of the month's name; a missing neighbour leaves its arrow inactive
    const arrow = (href, text, name) => href
        ? html`<a class="month-arrow" href="${href}" aria-label="${name}" title="${name}">${text}</a>`
        : html`<span class="month-arrow inactive" aria-hidden="true">${text}</span>`;
    const navigation = arrows ? html`<nav class="month-nav">${arrow(arrows.previous, '←', t('previousMonth'))}${arrow(arrows.next, '→', t('nextMonth'))}</nav>` : '';
    const legend = html`<span class="month-legend"><span class="legend-item">${t('legendConfirmed')}</span><span class="legend-item estimate">${t('legendEstimate')}</span></span>`;
    const weekdays = [...Array(7)].map((_, i) => t.weekdayShort(addDays('2024-01-01', i)));
    const monthGrid = key => {
        const { days } = byMonth.get(key);
        const first = `${key}-01`;
        const offset = (new Date(`${first}T00:00:00Z`).getUTCDay() + 6) % 7;
        const length = Number(addDays(`${addDays(first, 31).slice(0, 7)}-01`, -1).slice(8, 10));
        const cells = [];
        for (let i = 0; i < offset; i++) cells.push(html`<div class="month-cell blank"></div>`);
        for (let d = 1; d <= length; d++) {
            const day = `${key}-${String(d).padStart(2, '0')}`;
            const list = days.get(day) ?? [];
            const more = list.length - MONTH_CELL_LIMIT;
            // "+N more" opens the day as cards; for estimates (e.g. hundreds of "2027" games on January 1st)
            // it opens their period's list instead
            const hidden = list.slice(MONTH_CELL_LIMIT);
            const firstEstimate = hidden.find(game => (game.precision ?? 'day') !== 'day');
            const moreHref = !dayLink ? null : hidden.some(game => (game.precision ?? 'day') === 'day') || !firstEstimate ? dayLink(day) : dayLink(firstEstimate.day, true);
            cells.push(html`<div class="month-cell${day === ctx.today ? ' today' : ''}${list.length ? '' : ' no-games'}">
                <span class="month-day">${d}</span>
                ${list.slice(0, MONTH_CELL_LIMIT).map(game => miniGame(game, ctx))}
                ${more > 0 ? (moreHref ? html`<a class="month-more" href="${moreHref}">${t('moreOnDay', more)}</a>` : html`<span class="month-more">${t('moreOnDay', more)}</span>`) : ''}
            </div>`);
        }

        // Always six weeks: a 31-day month starting on a Saturday or Sunday needs six rows (Monday first),
        // and a fixed height keeps the page from jumping between months
        while (cells.length < 42) cells.push(html`<div class="month-cell blank"></div>`);
        return html`<div class="month">
            <div class="month-head"><h3 class="month-title">${label(key)}</h3>${legend}${navigation}</div>
            <div class="month-grid">${weekdays.map(w => html`<div class="month-weekday">${w}</div>`)}${cells}</div>
        </div>`;
    };
    // Phones get an agenda of every month instead (no paging): exact days under their date,
    // estimates under their period, a heading per month
    const groups = [];
    for (const key of keys) {
        const { days } = byMonth.get(key);
        if (!previousNext && days.size) groups.push({ month: label(key) });
        const dayKeys = [...days.keys()].sort();
        if (descending) dayKeys.reverse();
        for (const day of dayKeys) {
            const list = days.get(day);
            const exact = list.filter(game => (game.precision ?? 'day') === 'day');
            if (exact.length) groups.push({ label: t.dayLabel(day, ctx.today), today: day === ctx.today, games: exact });
            const estimates = new Map();
            for (const game of list.filter(game => (game.precision ?? 'day') !== 'day')) {
                const name = t.estimateLabel(game.precision, game.day, { withYear: true });
                if (!estimates.has(name)) estimates.set(name, []);
                estimates.get(name).push(game);
            }
            for (const [name, games] of estimates) groups.push({ label: name, estimate: true, games });
        }
    }
    // Undated games get their own heading at the month level, not one under the last month
    if (undated.length) groups.push(...(previousNext ? [] : [{ month: t('noDateYet') }]), { label: previousNext ? t('noDateYet') : null, estimate: true, games: undated });
    // The calendar's own month page only holds one month, so its arrows stay on phones
    return html`<div class="months${previousNext ? ' keep-nav' : ''}"${pageKey ? html` id="months-${pageKey}"` : ''}>${shown.map(monthGrid)}
        ${undated.length ? html`<div class="month-tentative undated"><span class="chip">${t('noDateYet')}</span>${undated.map(game => html`<span class="tentative-item">${miniGame(game, ctx)}</span>`)}</div>` : ''}
        ${agenda(groups, ctx)}
    </div>`;
}

// The calendar entry doubles as the platform filter: its label opens the calendar, its arrow
// expands the platform checkboxes (saved for signed-in users, kept in the URL otherwise)
function calendarNav(ctx) {
    const { t } = ctx;
    const selected = new Set(ctx.platforms);
    return html`<details class="calendar-nav" data-remember="calendar-platforms">
        <summary class="nav-row${ctx.view === 'calendar' ? ' active' : ''}">
            <a class="nav" href="/${query(filterQuery(ctx))}">${icon.home}<span>${t('calendar')}</span></a>
            <span class="nav-toggle" title="${t('platforms')}" aria-label="${t('platforms')}">${icon.chevron}</span>
        </summary>
        <form method="post" action="/filters" class="filter-form">
            <input type="hidden" name="destination" value="${ctx.basePath === '/hot' ? '/hot' : '/'}">
            ${ctx.from ? html`<input type="hidden" name="from" value="${ctx.from}">` : ''}
            ${filterOptions(ctx)}
            ${ctx.allPlatforms.map(platform => html`<label><input type="checkbox" name="platform" value="${platform}"${selected.has(platform) ? raw(' checked') : ''}><span>${platform}</span></label>`)}
            <noscript><button type="submit">${t('apply')}</button></noscript>
        </form>
    </details>`;
}

function sidebar(ctx) {
    const { t } = ctx;
    const nav = (href, label, iconSvg, active) => html`<a class="nav${active ? ' active' : ''}" href="${href}">${iconSvg}<span>${label}</span></a>`;
    return html`<aside class="sidebar">
        <a class="logo" href="/" aria-label="${t('home')}"><span class="mark"><i></i><i></i><i></i></span><span>gamereleases</span></a>
        <nav>
            ${calendarNav(ctx)}
            ${nav(`/hot${query(filterQuery(ctx))}`, t('hot'), icon.flame, ctx.view === 'hot')}
            ${nav('/events', t('events'), icon.trophy, ctx.view === 'events')}
            ${nav('/search', t('search'), icon.search, ctx.view === 'search')}
            ${nav('/people', t('people'), icon.people, ctx.view === 'people')}
        </nav>
        <div class="account">
            <div class="group-title small">${t('account')}</div>
            ${ctx.user ? html`
                <a class="nav${ctx.view === 'profile' ? ' active' : ''}" href="/u/${encodeURIComponent(ctx.user.username)}">${avatar(ctx.user, 'small')}<span>${ctx.user.username}</span></a>
                ${ctx.isAdmin ? nav('/admin', t('admin'), icon.shield, ctx.view === 'admin') : ''}
                <form method="post" action="/logout"><button class="nav linkish" type="submit">${icon.user}<span>${t('logOut')}</span></button></form>`
            : html`<a class="nav" href="/login${query({ return: ctx.path })}">${icon.user}<span>${t('logIn')}</span></a>`}
        </div>
    </aside>`;
}

// Phones: navigation as a bar at the bottom; the account tab opens a sheet (or the login when signed out)
function tabbar(ctx) {
    const { t } = ctx;
    const tab = (href, label, iconSvg, active) => html`<a class="tab${active ? ' active' : ''}" href="${href}"${active ? raw(' aria-current="page"') : ''}>${iconSvg}<span>${label}</span></a>`;
    return html`<nav class="tabbar" aria-label="${t('navigation')}">
        ${tab(`/${query(filterQuery(ctx))}`, t('calendar'), icon.home, ctx.view === 'calendar')}
        ${tab(`/hot${query(filterQuery(ctx))}`, t('hot'), icon.flame, ctx.view === 'hot')}
        ${tab('/events', t('events'), icon.trophy, ctx.view === 'events')}
        ${tab('/search', t('search'), icon.search, ctx.view === 'search')}
        ${tab('/people', t('people'), icon.people, ctx.view === 'people')}
        ${ctx.user
            ? html`<button type="button" class="tab${['profile', 'admin'].includes(ctx.view) ? ' active' : ''}" data-open-dialog="account-sheet" aria-haspopup="dialog">${avatar(ctx.user, 'small')}<span>${t('account')}</span></button>`
            : tab(`/login${query({ return: ctx.path })}`, t('logIn'), icon.user, false)}
    </nav>
    ${ctx.user ? html`<dialog id="account-sheet" class="modal sheet" aria-label="${t('account')}">
        <a class="sheet-item" href="/u/${encodeURIComponent(ctx.user.username)}">${avatar(ctx.user)}<span>${ctx.user.username}</span></a>
        ${ctx.isAdmin ? html`<a class="sheet-item" href="/admin">${icon.shield}<span>${t('admin')}</span></a>` : ''}
        <form method="post" action="/logout"><button class="sheet-item" type="submit">${icon.user}<span>${t('logOut')}</span></button></form>
    </dialog>` : ''}`;
}

function topbar(ctx) {
    const { t } = ctx;
    // The card calendar scrolls endlessly both ways, so a date in its top bar would contradict the days in view:
    // it gets a plain title instead
    const cardCalendar = ctx.view === 'calendar' && ctx.views?.discovery !== 'month';
    return html`<header class="topbar">
        ${cardCalendar ? html`<div class="title">${t('calendar')}</div>` : ctx.view === 'calendar' ? html`<form class="datepick" method="get" action="/">
            ${filterState(ctx)}
            <label>${icon.check}<strong>${t.shortDayLabel(ctx.from)}</strong><span>${t.dayLabel(ctx.from, ctx.today)}</span>
            <input type="date" name="from" value="${ctx.from}" aria-label="${t('jumpToDate')}"></label>
            ${ctx.from !== ctx.today ? html`<a class="today" href="/${query(filterQuery(ctx))}">${t('today')}</a>` : ''}
        </form>` : html`<div class="title">${ctx.topTitle ?? ctx.title}</div>`}
        ${ctx.view === 'calendar' ? viewToggle(ctx, 'discovery') : ''}
    </header>`;
}

export function layout(ctx, content) {
    return '<!doctype html>' + toString(html`<html lang="${ctx.t.locale}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>${ctx.title ? `${ctx.title} · ` : ''}gamereleases</title>
<link rel="stylesheet" href="${ASSETS.css}">
<link rel="icon" href="/static/icon.svg" type="image/svg+xml">
<script src="${ASSETS.js}" defer></script>
</head>
<body>
<div class="shell">
    ${sidebar(ctx)}
    <main>
        ${topbar(ctx)}
        ${ctx.flash ? html`<p class="flash">${ctx.flash}</p>` : ''}
        ${content}
    </main>
</div>
${tabbar(ctx)}
<dialog id="game-dialog" class="modal game-modal" tabindex="-1" aria-label="${ctx.t('gameDetails')}"></dialog>
</body>
</html>`);
}

function tentativeGroup(day, precision, games, ctx, { showAll }) {
    const { t } = ctx;
    const shown = showAll ? games : games.slice(0, TENTATIVE_PREVIEW);
    return html`<div class="tentative">
        <h3><span>${t('tentativeDates')}</span><span class="chip">${t.estimateLabel(precision, day)}</span><small class="count">${t('gameCount', games.length)}</small></h3>
        ${grid(shown, ctx)}
        ${shown.length < games.length ? html`<a class="more" href="/${query({ from: day, days: 1, all: 1, ...filterQuery(ctx) })}">${t('showAll', games.length, t.estimateLabel(precision, day, { withYear: true }))}</a>` : ''}
    </div>`;
}

// Card view: `days` days from ctx.from. The pager is the fallback without JavaScript; with it, the page
// scrolls endlessly both ways: the "later" link's days load as the pager comes into view, until `lastDay`,
// and the "earlier" link's days (`data-earlier`, back to `firstDay`) load above as the top comes into view.
export function calendarPage(ctx, releases, { days, showAll = false, month = null, firstDay = null, lastDay = null }) {
    const { t } = ctx;
    if (month) {
        const previous = `${addDays(month, -1).slice(0, 7)}-01`;
        const next = `${addDays(month, 31).slice(0, 7)}-01`;
        return layout(ctx, monthCalendar(releases, ctx, {
            month,
            dayLink: (day, estimates = false) => `/${query({ from: day, days: 1, all: estimates ? 1 : null, layout: 'grid', ...filterQuery(ctx) })}`,
            previousNext: { previous: `/${query({ from: previous, ...filterQuery(ctx) })}`, next: `/${query({ from: next, ...filterQuery(ctx) })}` },
        }));
    }
    const byDay = new Map();
    for (const game of releases) {
        if (!byDay.has(game.day)) byDay.set(game.day, { exact: [], tentative: new Map() });
        const entry = byDay.get(game.day);
        if ((game.precision ?? 'day') === 'day') entry.exact.push(game);
        else {
            if (!entry.tentative.has(game.precision)) entry.tentative.set(game.precision, []);
            entry.tentative.get(game.precision).push(game);
        }
    }
    const later = addDays(ctx.from, days);
    const earlier = addDays(ctx.from, -days);
    const content = html`
        ${byDay.size === 0 ? html`<p class="empty">${t('noReleasesBetween', t.shortDayLabel(ctx.from), t.shortDayLabel(addDays(later, -1)))}${ctx.syncNote ? html`. ${ctx.syncNote}` : ''}.</p>` : ''}
        <div class="calendar-days">${[...byDay].map(([day, { exact, tentative }]) => html`<section class="day">
            <h2><span>${t.dayLabel(day, ctx.today)}</span>${day !== ctx.today && day !== addDays(ctx.today, 1) ? '' : html`<small>${t.shortDayLabel(day)}</small>`}${exact.length ? html`<small class="count">${t('gameCount', exact.length)}</small>` : ''}</h2>
            ${exact.length ? grid(exact, ctx, { feature: true }) : ''}
            ${PRECISION_ORDER.filter(p => tentative.has(p)).map(p => tentativeGroup(day, p, tentative.get(p), ctx, { showAll }))}
        </section>`)}</div>
        <nav class="pager" data-endless>
            <a href="/${query({ from: earlier, days: days === 14 ? null : days, ...filterQuery(ctx) })}"${firstDay && firstDay < ctx.from ? ' data-earlier' : ''}>← ${t.shortDayLabel(earlier)}</a>
            ${lastDay && later <= lastDay ? html`<a href="/${query({ from: later, days: days === 14 ? null : days, ...filterQuery(ctx) })}" data-later>${t.shortDayLabel(later)} →</a>` : ''}
        </nav>`;
    return layout(ctx, content);
}

export function hotPage(ctx, releases) {
    const { t } = ctx;
    const content = releases.length
        ? html`<section class="day"><h2><span>${t('mostAnticipated')}</span>${viewToggle(ctx, 'discovery')}<small class="count">${t('nextN', releases.length)}</small></h2>${gamesView(releases, ctx, 'discovery', { showDay: true, pageKey: 'hot' })}</section>`
        : html`<p class="empty">${t('nothingUpcoming')}${ctx.syncNote ? html`. ${ctx.syncNote}` : ''}.</p>`;
    return layout(ctx, content);
}

export function searchPage(ctx, results, { q, error }) {
    const { t } = ctx;
    const content = html`
        <form class="search" method="get" action="/search">
            <input type="search" name="q" value="${q}" placeholder="${t('searchPlaceholder')}" autofocus aria-label="${t('searchLabel')}">
            <button type="submit">${icon.search}<span>${t('search')}</span></button>
        </form>
        ${error ? html`<p class="flash">${error}</p>` : ''}
        ${q && !results.length ? html`<p class="empty">${t('noGamesFor', q)}</p>` : ''}
        ${results.length ? grid(results, ctx, { showDay: true }) : ''}`;
    return layout(ctx, content);
}

// Release mail settings of `user`: on their own pages, and for admins on anyone's profile (`adminView`)
function mailPanel(ctx, user, { action, apiUrl, returnTo, accountUrl = null, adminView = false, adminUrl = null }) {
    const { t } = ctx;
    const enabled = user.email_notifications !== 0;
    const change = adminView ? (adminUrl ? html`<a class="button secondary" href="${adminUrl}" target="_blank" rel="noopener">${t('editInKeycloak')}</a>` : '')
        : accountUrl ? html`<a class="button secondary" href="${accountUrl}">${t('changeEmail')}</a>` : '';
    return html`<section class="panel mail-panel">
        <h2>${adminView ? '[ADMIN] ' : ''}${t('mailWidgetTitle')}</h2>
        <div class="mail-row">
            <form method="post" action="${action}" class="mail-form" data-api="${apiUrl}" data-error-label="${t('mailSaveFailed')}">
                <input type="hidden" name="return" value="${returnTo}">
                <label class="toggle"><input type="checkbox" name="enabled" value="1"${enabled ? raw(' checked') : ''}>
                    <span>${fill(t('mailToggle'), { email: html`<strong>${user.email || t('noAddress')}</strong>` })}</span></label>
                <noscript><button type="submit" class="secondary">${t('save')}</button></noscript>
            </form>
            ${change}
        </div>
        ${!adminView && accountUrl ? html`<p class="muted small">${fill(t('refreshHint'), { link: html`<a href="/auth/refresh${query({ return: returnTo })}">${t('refreshLink')}</a>` })}</p>` : ''}
    </section>`;
}

// Admin-only IGDB popularity refresh, on the admin page
function popscorePanel(popscore) {
    return html`<section class="panel" data-popscore>
        <h2>[ADMIN] IGDB popularity refresh <span data-popscore-busy hidden aria-label="Running" class="spinner"></span></h2>
        <p data-popscore-state role="status">Loading refresh status</p>
        <progress data-popscore-progress max="1" value="0" aria-label="Games refreshed"></progress>
        <p data-popscore-completed>Last completed: ${popscore.lastCompleted || 'Never'}</p>
        <p data-popscore-next>Next refresh: ${popscore.nextRefresh}</p>
        <p data-popscore-error role="alert"></p>
        <button type="button" data-popscore-start>Refresh all games</button>
        <button type="button" data-popscore-cancel hidden>Cancel refresh</button>
        <noscript><p>Enable JavaScript to view progress and control background refreshes.</p></noscript>
    </section>`;
}

// People ------------------------------------------------------------------

const AVATAR_HUES = 8;

export function avatarHue(username) {
    let hash = 0;
    for (const char of String(username)) hash = (hash * 31 + char.codePointAt(0)) >>> 0;
    return hash % AVATAR_HUES;
}

function initials(user) {
    const words = String(user.username).trim().split(/[\s._-]+/).filter(Boolean);
    return ((words[0]?.[0] ?? '?') + (words.length > 1 ? words[words.length - 1][0] : '')).toUpperCase();
}

function avatar(user, size = '') {
    return html`<span class="avatar hue-${avatarHue(user.username)}${size ? ` ${size}` : ''}" aria-hidden="true">${initials(user)}</span>`;
}

function followButton(person, ctx, returnTo) {
    const { t } = ctx;
    // Signed out: following starts with the SSO login and comes back here
    if (!ctx.user) return html`<a class="button follow-form" href="/login${query({ return: returnTo })}">${t('follow')}</a>`;
    if (person.id === ctx.user.id) return '';
    return html`<form method="post" action="/u/${encodeURIComponent(person.username)}/follow" class="follow-form">
        <input type="hidden" name="enabled" value="${person.followed ? '0' : '1'}">
        <input type="hidden" name="return" value="${returnTo}">
        <button type="submit" class="${person.followed ? 'secondary following' : ''}" aria-pressed="${person.followed ? 'true' : 'false'}">${person.followed ? t('following') : t('follow')}</button>
    </form>`;
}

export function peoplePage(ctx, people) {
    const { t } = ctx;
    const content = html`<section class="people">
        ${people.map(person => html`<div class="person">
            <a class="person-link" href="/u/${encodeURIComponent(person.username)}">${avatar(person)}
                <span><strong>${person.username}</strong><small>${t('gameCount', person.reminder_count)} · ${t('followerCount', person.follower_count)}</small></span></a>
            ${person.id === ctx.user.id ? html`<span class="you">${t('you')}</span>` : followButton(person, ctx, '/people')}
        </div>`)}
    </section>`;
    return layout(ctx, content);
}

// Not yet released: dated ones soonest first, then those without a date (reminder order already sorts by day)
function upcomingGames(games) {
    return [...games.filter(game => game.day), ...games.filter(game => !game.day && !game.past_day)];
}

// Released: newest first, each shown on its last release day
function releasedGames(games) {
    return games.filter(game => !game.day && game.past_day)
        .sort((a, b) => b.past_day.localeCompare(a.past_day))
        .map(game => ({ ...game, day: game.past_day, precision: 'day' }));
}

export function profilePage(ctx, profile, games, { own, following, shared, icsUrl, googleCalendarUrl, mailUser = null, accountUrl = null, adminUrl = null, calendarRegenerated = false, followers = null }) {
    const { t } = ctx;
    const path = `/u/${encodeURIComponent(profile.username)}`;
    const name = profile.username;
    const personLink = person => html`<a class="person-heading" href="/u/${encodeURIComponent(person.username)}">${avatar(person, 'small')}<span>${person.username}</span></a>`;
    // Shared games only count while they are still to come
    const withShared = shared.map(entry => ({ ...entry, games: upcomingGames(entry.games) })).filter(entry => entry.games.length);
    const upcoming = upcomingGames(games);
    const released = releasedGames(games);
    // Own profile: only once you follow someone; someone else's: only when you share games
    const sharedSection = own && following.length
        ? html`<section class="profile-section"><h2>${t('followedByFriends')}${viewToggle(ctx, 'profile')}</h2>
            ${withShared.length
                ? withShared.map(({ person, games: both }) => html`<div class="day"><h3>${personLink(person)}<small class="count">${t('gameCount', both.length)}</small></h3>${gamesView(both, ctx, 'profile', { showDay: true, pageKey: `friend-${person.username}` })}</div>`)
                : html`<p class="empty">${t('noSharedGames')}</p>`}
        </section>`
        : !own && withShared.length
            ? html`<section class="profile-section"><h2>${t('followedByYouAnd', name)}${viewToggle(ctx, 'profile')}</h2>${gamesView(withShared[0].games, ctx, 'profile', { showDay: true, pageKey: 'shared' })}</section>`
            : '';
    const content = html`${calendarRegenerated ? html`<p class="callout success" data-clear-query>
            ${icon.check}<span>${t('newAddressDone')} <a href="${icsUrl}" data-copy-value="${icsUrl}" data-copied-label="${t('calendarLinkCopied')}" data-failed-label="${t('copyFailed')}">${t('copyNewUrl')}</a> <span class="copied" role="status" aria-live="polite"></span></span>
        </p>` : ''}
        <section class="profile-head">
            ${avatar(profile, 'large')}
            <div class="profile-title">
                <h1>${name}</h1>
                <p class="muted">${followers && followers.length
                    ? html`<button type="button" class="linkish follower-link" data-open-dialog="followers-dialog">${t('followerCount', profile.follower_count)}</button>`
                    : t('followerCount', profile.follower_count)} · ${t('followingCount', profile.following_count)}</p>
            </div>
            ${followButton(profile, ctx, path)}
        </section>
        ${followers && followers.length ? html`<dialog id="followers-dialog" class="modal" aria-labelledby="followers-title">
            <button type="button" class="modal-close" data-close-dialog aria-label="${t('close')}">×</button>
            <h2 id="followers-title">${t('followersOf', name)}</h2>
            <div class="follower-list">${followers.map(person => html`<a class="person-chip" href="/u/${encodeURIComponent(person.username)}">${avatar(person, 'small')}<span>${person.username}</span></a>`)}</div>
        </dialog>` : ''}
        ${own ? html`<section class="calendar-links" aria-label="${t('calendarSubscription')}">
            <a class="button" href="${googleCalendarUrl}" target="_blank" rel="noopener noreferrer">${icon.calendar}<span>${t('subscribeGoogle')}</span></a>
            <button type="button" class="secondary" data-copy-value="${icsUrl}" data-copied-label="${t('calendarLinkCopied')}" data-failed-label="${t('copyFailed')}" title="${t('copyIcalHint')}">${icon.link}<span>${t('copyIcal')}</span></button>
            <button type="button" class="secondary" data-open-dialog="regen-dialog">${icon.refresh}<span>${t('newAddress')}</span></button>
            <span class="copied" role="status" aria-live="polite"></span>
        </section>
        <dialog id="regen-dialog" class="modal" aria-labelledby="regen-title">
            <h2 id="regen-title">${t('newAddressTitle')}</h2>
            <p>${emphasize(t('newAddressWarning'))}</p>
            <p>${t('newAddressGoogle')}</p>
            <p>${t('newAddressNote')}</p>
            <form method="post" action="/reminders/ics/regenerate" class="modal-actions">
                <button type="button" class="secondary" data-close-dialog>${t('cancel')}</button>
                <button type="submit" class="danger">${t('newAddressConfirm')}</button>
            </form>
        </dialog>` : ''}
        ${mailUser ? mailPanel(ctx, mailUser, { action: `${path}/notifications`, apiUrl: `/api/users/${encodeURIComponent(profile.username)}/notifications`, returnTo: path, accountUrl, adminView: !own, adminUrl }) : ''}
        ${following.length ? html`<section class="following"><h2>${t(own ? 'followsOwn' : 'followsOther')}</h2><div class="chips">${following.map(person =>
            html`<a class="person-chip" href="/u/${encodeURIComponent(person.username)}">${avatar(person, 'small')}<span>${person.username}</span></a>`)}</div></section>` : ''}
        ${sharedSection}
        <section class="profile-section"><h2>${own ? t('followedByYou') : t('followedBy', name)}${viewToggle(ctx, 'profile')}<small class="count">${t('gameCount', upcoming.length)}</small></h2>
            ${upcoming.length ? gamesView(upcoming, ctx, 'profile', { showDay: true, pageKey: 'tracked' }) : html`<p class="empty">${!games.length && own ? fill(t('noGamesOwn'), { bell: icon.bell }) : t(released.length ? 'noUpcomingGames' : 'noGamesOther')}</p>`}
        </section>
        ${released.length ? html`<section class="profile-section"><h2>${t('releasedGames')}${viewToggle(ctx, 'profile')}<small class="count">${t('gameCount', released.length)}</small></h2>
            ${gamesView(released, ctx, 'profile', { showDay: true, descending: true, pageKey: 'released' })}
        </section>` : ''}`;
    return layout(ctx, content);
}

// Events ------------------------------------------------------------------

function eventWhen(event, t, { long = false } = {}) {
    if (!event.start_time) return t('dateTba');
    return long ? t.eventSpan(event.start_time, event.end_time, TIME_ZONE) : t.eventDay(event.start_time, TIME_ZONE);
}

// Whole Europe/Berlin days between now and the event's start
function daysUntil(startUnix, nowUnix) {
    const day = unix => Date.parse(`${dayInZone(new Date(unix * 1000), TIME_ZONE)}T00:00:00Z`);
    return Math.round((day(startUnix) - day(nowUnix)) / 86400000);
}

function stateChip(state, t, event = null, nowUnix = null) {
    if (state === 'live') return html`<span class="chip live">${icon.live}${t('liveNow')}</span>`;
    if (state === 'upcoming') return html`<span class="chip upcoming">${event ? t('startsIn', daysUntil(event.start_time, nowUnix)) : t('upcoming')}</span>`;
    return '';
}

export function eventsPage(ctx, events, { nowUnix, configured, synced, showOlder = false, olderCount = 0 }) {
    const { t } = ctx;
    // One grid for all rows, so logo, name, time and badge line up; a heading per month
    const rows = [];
    let month = null;
    for (const event of events) {
        const label = event.start_time ? t.monthYear(event.start_time, TIME_ZONE) : t('dateTba');
        if (label !== month) {
            month = label;
            rows.push(html`<h2 class="event-month">${label}</h2>`);
        }
        rows.push(html`<a class="event-tile" href="/events/${encodeURIComponent(event.slug)}">
            <span class="event-logo">${event.logo_image_id ? html`<img src="${coverUrl(event.logo_image_id, 't_logo_med')}" alt="" loading="lazy">` : html`${icon.trophy}`}</span>
            <span class="event-info">
                <span class="event-name"><strong>${event.name}</strong><small>${t('gameCount', event.game_count)}</small></span>
                <span class="event-time">${eventWhen(event, t, { long: true })}</span>
                <span class="event-badge">${stateChip(eventState(event, nowUnix), t, event, nowUnix)}</span>
            </span>
        </a>`);
    }
    // Older events sit above the list, so the toggle does too
    const toggle = showOlder ? html`<a class="more older-toggle" href="/events">${t('hideOlderEvents')}</a>`
        : olderCount ? html`<a class="more older-toggle" href="/events?older=1">${t('showOlderEvents', olderCount)}</a>` : '';
    const content = html`${toggle}${events.length
        ? html`<section class="events">${rows}</section>`
        : html`<p class="empty">${!configured ? t('noEventsConfigured') : synced ? t('noEvents') : t('firstEventSync')}</p>`}`;
    return layout(ctx, content);
}

export function eventPage(ctx, event, games, { nowUnix }) {
    const { t } = ctx;
    const state = eventState(event, nowUnix);
    const content = html`<section class="event-head"${state === 'live' ? raw(' data-live-refresh="60"') : ''}>
            ${event.logo_image_id ? html`<img class="event-logo-large" src="${coverUrl(event.logo_image_id, 't_logo_med')}" alt="">` : ''}
            <div>
                <h1>${event.name} ${stateChip(state, t, event, nowUnix)}</h1>
                <p class="when">${icon.calendar}<span>${eventWhen(event, t, { long: true })}</span></p>
                ${state === 'live' ? html`<p class="muted small">${t('liveHint')}</p>` : ''}
                ${event.live_stream_url && state !== 'past' ? html`<p><a class="more" href="${event.live_stream_url}" target="_blank" rel="noopener">${icon.play} ${t('watchStream')}</a></p>` : ''}
            </div>
        </section>
        ${games.length
            ? html`<section class="day"><h2><span>${t('shownInOrder')}</span>${viewToggle(ctx, 'discovery')}<small class="count">${t('gameCount', games.length)}</small></h2>${gamesView(games, ctx, 'discovery', { showDay: true, numbered: true, pageKey: 'event' })}</section>`
            : html`<p class="empty">${state === 'upcoming' ? t('noGamesAnnounced') : t('igdbListsNone')}</p>`}`;
    return layout(ctx, content);
}

// Admin page: everything below the popularity refresh is re-rendered by /admin/status while running
export function adminPage(ctx, status, popscore) {
    return layout(ctx, html`
        <div data-admin-status>${adminStatus(status)}</div>
        ${popscore ? popscorePanel(popscore) : ''}`);
}

export function adminStatus({ sync, events, counts, sso, uptimeSeconds }) {
    const number = n => n == null ? '?' : n.toLocaleString('en-US');
    const progressBar = (value, max, label) => max ? html`<progress max="${max}" value="${value}" aria-label="${label}"></progress>` : '';
    const syncPhases = { window: 'Fetching games releasing in the sync window', saving: 'Saving games', tracked: 'Refreshing tracked games' };
    const p = sync.progress;
    const syncLine = !sync.configured ? 'IGDB is not configured (TWITCH_CLIENT_ID / TWITCH_CLIENT_SECRET)'
        : p ? `${syncPhases[p.phase] || p.phase}${p.phase === 'window' ? `: ${number(p.fetched)} of ${number(p.total)} games` : ''}`
        : 'Idle';
    const ep = events.progress;
    const eventLine = !events.configured ? 'IGDB is not configured' : events.running ? (ep ? `Syncing showcases: ${ep.done} of ${ep.total}` : 'Fetching the event list') : 'Idle';
    const uptime = `${Math.floor(uptimeSeconds / 86400)}d ${Math.floor(uptimeSeconds % 86400 / 3600)}h ${Math.floor(uptimeSeconds % 3600 / 60)}m`;
    return html`<section class="panel admin-panel" data-running="${sync.running || events.running ? '1' : '0'}">
            <h2>[ADMIN] IGDB release sync ${sync.running ? html`<span aria-label="Running" class="spinner"></span>` : ''}</h2>
            <p role="status">${syncLine}${p?.startedAt ? ` (started ${p.startedAt})` : ''}</p>
            ${p?.phase === 'window' ? progressBar(p.fetched, p.total, 'Games fetched') : ''}
            <p>Last completed: ${sync.lastSync || 'Never'}${sync.lastResult ? ` · ${number(sync.lastResult.games)} games in window, ${number(sync.lastResult.tracked)} tracked refreshed` : ''}</p>
            ${sync.nextRun ? html`<p>Next sync: ${sync.nextRun}</p>` : ''}
            ${sync.lastError ? html`<p class="admin-error" role="alert">Last run failed at ${sync.lastError.at}: ${sync.lastError.message}</p>` : ''}
        </section>
        <section class="panel admin-panel">
            <h2>[ADMIN] Showcase events ${events.running ? html`<span aria-label="Running" class="spinner"></span>` : ''}</h2>
            <p role="status">${eventLine}</p>
            ${ep ? progressBar(ep.done, ep.total, 'Events synced') : ''}
            <p>Last completed: ${events.lastSync || 'Never'}</p>
        </section>
        <section class="panel admin-panel">
            <h2>[ADMIN] System</h2>
            <dl class="admin-counts">
                <dt>Games</dt><dd>${number(counts.games)}</dd>
                <dt>Release dates</dt><dd>${number(counts.releases)}</dd>
                <dt>With popularity</dt><dd>${number(counts.popularity)}</dd>
                <dt>Cached details</dt><dd>${number(counts.details)}</dd>
                <dt>Events</dt><dd>${number(counts.events)}</dd>
                <dt>Users</dt><dd>${number(counts.users)}</dd>
                <dt>Active sessions</dt><dd>${number(counts.sessions)}</dd>
                <dt>Reminders</dt><dd>${number(counts.reminders)}</dd>
                <dt>Follows</dt><dd>${number(counts.follows)}</dd>
                <dt>IGDB</dt><dd>${sync.configured ? 'Configured' : 'Not configured'}</dd>
                <dt>SSO</dt><dd>${sso ? 'Configured' : 'Not configured'}</dd>
                <dt>Uptime</dt><dd>${uptime}</dd>
            </dl>
        </section>`;
}

export const adminStatusFragment = status => toString(adminStatus(status));

export function messagePage(ctx, title, message, status) {
    return layout({ ...ctx, title }, html`<section class="panel"><h2>${title}</h2><p>${message}</p>${status === 401 ? html`<p><a class="button" href="/login${query({ return: ctx.path })}">${ctx.t('logIn')}</a></p>` : ''}</section>`);
}

function maskEmail(email) {
    const [local, domain] = String(email).split('@');
    return `${local.slice(0, 1)}•••@${domain ?? ''}`;
}

export function unsubscribePage(ctx, user, { action, done }) {
    const { t } = ctx;
    const content = done
        ? html`<section class="panel"><h2>${t('unsubscribedTitle')}</h2>
            <p>${t('unsubscribedText', maskEmail(user.email))}</p>
            <p><a class="button secondary" href="/reminders">${t('turnMailsBackOn')}</a></p></section>`
        : html`<section class="panel"><h2>${t('unsubscribeTitle')}</h2>
            <p>${user.email_notifications === 0 ? t('alreadyOff') : t('stopMailsFor')} <strong>${maskEmail(user.email)}</strong>.</p>
            <form method="post" action="${action}"><button type="submit">${t('unsubscribe')}</button></form></section>`;
    return layout(ctx, content);
}

// Game modal (loaded into #game-dialog): header with cover, date, platforms and bell, the summary,
// a large media stage and a strip of trailers, screenshots and artworks
export function gameDetailFragment(ctx, game, details) {
    const { t } = ctx;
    const cover = coverUrl(game.cover_image_id);
    const tentative = game.day && game.precision && game.precision !== 'day';
    const when = !game.day ? t('noDateYet') : tentative ? t.estimateLabel(game.precision, game.day, { withYear: true }) : t.longDate(game.day);
    const media = [
        ...(details?.videos ?? []).map(video => ({ kind: 'video', id: video.videoId, label: video.name || t('trailer'), thumb: `/yt/${video.videoId}.jpg` })),
        // IGDB image IDs, or finished image URLs (the local sample data draws its own screenshots)
        ...(details?.images ?? []).map(imageId => {
            const url = size => /^(https:|data:image\/)/.test(imageId) ? imageId : coverUrl(imageId, size);
            return { kind: 'image', id: imageId, label: t('screenshot'), thumb: url('t_screenshot_med'), full: url('t_1080p') };
        }),
    ];
    const stage = item => item.kind === 'video'
        ? html`<button type="button" class="media-poster" data-video="${item.id}" aria-label="${t('playTrailer', item.label)}"><img src="${item.thumb}" alt=""><span class="play-overlay">${icon.play}</span></button>`
        : html`<img src="${item.full}" alt="${item.label}">`;
    return toString(html`<button type="button" class="modal-close" data-close-dialog aria-label="${t('close')}">×</button>
    <article class="game-detail">
        <header class="game-detail-head">
            ${cover ? html`<img class="game-detail-cover" src="${cover}" alt="${t('cover', game.name)}">` : html`<span class="game-detail-cover placeholder">${icon.pad}</span>`}
            <div class="game-detail-meta">
                <h2>${game.name}</h2>
                <p class="when${tentative ? ' est' : ''}">${icon.calendar}<span>${when}</span></p>
                <p class="platforms">${icon.pad}<span>${platformList(game, t)}</span></p>
                <div class="actions">${bell(game, ctx)}${friendAvatars(game, ctx)}${game.url ? html`<a class="igdb-link" href="${game.url}" target="_blank" rel="noopener">${t('viewOnIgdb')}</a>` : ''}</div>
            </div>
        </header>
        ${details?.summary ? html`<p class="game-detail-summary">${details.summary}</p>` : ''}
        ${gameLinks(classifyLinks(details?.websites ?? []), t)}
        ${media.length ? html`<div class="media-carousel">
            <div class="media-stage" data-media-stage>${stage(media[0])}</div>
            ${media.length > 1 ? html`<button type="button" class="media-step previous" data-media-step="-1" aria-label="${t('previousMedia')}">←</button><button type="button" class="media-step next" data-media-step="1" aria-label="${t('nextMedia')}">→</button>` : ''}
        </div>
        ${media.length > 1 ? html`<div class="media-strip-wrap"><div class="media-strip">${media.map((item, i) => html`<button type="button" class="media-thumb${i === 0 ? ' active' : ''}" data-media-kind="${item.kind}" data-media-id="${item.id}" data-media-full="${item.full ?? ''}" data-media-thumb="${item.thumb}" aria-label="${item.label}">
            <img src="${item.thumb}" alt="" loading="lazy">${item.kind === 'video' ? html`<span class="play-overlay small">${icon.play}</span>` : ''}</button>`)}</div>
            <button type="button" class="strip-scroll previous" data-strip-scroll="-1" aria-label="${t('scrollBack')}" title="${t('scrollBack')}" hidden>‹</button><button type="button" class="strip-scroll next" data-strip-scroll="1" aria-label="${t('scrollForward')}" title="${t('scrollForward')}" hidden>›</button></div>` : ''}` : html`<p class="empty">${details ? t('noMedia') : t('detailsUnavailable')}</p>`}
    </article>`);
}

// Store, community and other links of a game, as named buttons in the platforms' colours
function gameLinks(links, t) {
    if (!links.length) return '';
    const label = link => link.label ?? t(link.kind === 'press' ? 'pressKit' : 'officialWebsite');
    const row = (group, title) => {
        const entries = links.filter(link => link.group === group);
        return entries.length ? html`<div class="link-row"><span class="link-row-title">${title}</span>${entries.map(link =>
            html`<a class="game-link link-${link.kind}" href="${link.url}" target="_blank" rel="noopener noreferrer">${label(link)}</a>`)}</div>` : '';
    };
    return html`<section class="game-links" aria-label="${t('links')}">${row('store', t('linksStores'))}${row('community', t('linksCommunity'))}${row('other', t('linksOther'))}</section>`;
}
