// Reminder bells, auto-applied filters, date jump and copy buttons
document.addEventListener('click', async (event) => {
    const bell = event.target.closest('button.bell[data-game]');
    if (bell) {
        const enabled = !bell.classList.contains('on');
        bell.classList.add('busy');
        try {
            const response = await fetch(`/api/reminders/${bell.dataset.game}`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ enabled }),
            });
            if (response.status === 401) {
                location.href = `/login?return=${encodeURIComponent(location.pathname + location.search)}`;
                return;
            }
            if (!response.ok) throw new Error(`HTTP ${response.status}`);
            const { reminded } = await response.json();
            // The same game can appear more than once on a page
            for (const other of document.querySelectorAll(`button.bell[data-game="${bell.dataset.game}"]`)) {
                other.classList.toggle('on', reminded);
                other.setAttribute('aria-pressed', String(reminded));
            }
        } catch (error) {
            bell.animate([{ transform: 'translateX(-3px)' }, { transform: 'translateX(3px)' }, { transform: 'none' }], 200);
            console.error('Updating reminder failed', error);
        } finally {
            bell.classList.remove('busy');
        }
        return;
    }

    const copyValue = event.target.closest('[data-copy-value]');
    if (copyValue) {
        event.preventDefault(); // links with data-copy-value copy instead of opening
        const status = copyValue.parentElement.querySelector('.copied');
        try {
            await navigator.clipboard.writeText(copyValue.dataset.copyValue);
            if (status) status.textContent = copyValue.dataset.copiedLabel || 'Copied';
        } catch {
            if (status) status.textContent = copyValue.dataset.failedLabel || 'Copying failed';
        }
        setTimeout(() => { if (status) status.textContent = ''; }, 2500);
        return;
    }

    const copy = event.target.closest('[data-copy]');
    if (copy) {
        const input = document.getElementById(copy.dataset.copy);
        input.select();
        try {
            await navigator.clipboard.writeText(input.value);
            copy.textContent = copy.dataset.copiedLabel || 'Copied';
            setTimeout(() => { copy.textContent = copy.dataset.copyLabel || 'Copy'; }, 1500);
        } catch {
            document.execCommand('copy');
        }
    }
});

document.addEventListener('change', (event) => {
    if (event.target.matches('.mail-form[data-api] input[type=checkbox]')) {
        saveMailSetting(event.target);
    } else if (event.target.matches('.filter-form input[type=checkbox], .mail-form input[type=checkbox]')) {
        event.target.form.submit();
    }
});

// Saves the mail toggle without reloading: the box stays disabled until the server confirms,
// failed requests are retried after 1, 2 and 5 seconds, then the box flips back and a notice asks to try again
const RETRY_DELAYS_MS = [1000, 2000, 5000];
const wait = ms => new Promise(resolve => setTimeout(resolve, ms));

async function saveMailSetting(box) {
    const form = box.form;
    const enabled = box.checked;
    box.disabled = true;
    document.querySelector('.callout.error[data-mail-error]')?.remove();
    for (let attempt = 0; ; attempt++) {
        try {
            const response = await fetch(form.dataset.api, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ enabled }),
            });
            if (response.status === 401) {
                location.href = `/login?return=${encodeURIComponent(location.pathname)}`;
                return;
            }
            // Client errors won't get better by retrying
            if (response.status >= 400 && response.status < 500) throw Object.assign(new Error(`HTTP ${response.status}`), { final: true });
            if (!response.ok) throw new Error(`HTTP ${response.status}`);
            box.disabled = false;
            return;
        } catch (error) {
            if (error.final || attempt >= RETRY_DELAYS_MS.length) {
                console.error('Saving the mail setting failed', error);
                box.checked = !enabled;
                box.disabled = false;
                const notice = document.createElement('p');
                notice.className = 'callout error';
                notice.dataset.mailError = '';
                notice.setAttribute('role', 'alert');
                notice.textContent = form.dataset.errorLabel || 'Saving failed. Please try again.';
                document.querySelector('main .topbar')?.after(notice);
                notice.scrollIntoView({ block: 'nearest' });
                return;
            }
            await wait(RETRY_DELAYS_MS[attempt]);
        }
    }
}

const popularity = document.querySelector('[data-popscore]');
if (popularity) {
    const state = popularity.querySelector('[data-popscore-state]');
    const progress = popularity.querySelector('progress');
    const start = popularity.querySelector('[data-popscore-start]');
    const cancel = popularity.querySelector('[data-popscore-cancel]');
    const error = popularity.querySelector('[data-popscore-error]');
    const phases = {
        fetching_list: 'Fetching list', fetching_metrics: 'Fetching popularity',
        saving_batch: 'Saving batch', completed: 'Completed', canceling: 'Canceling',
        canceled: 'Canceled', failed: 'Failed', interrupted: 'Interrupted',
    };
    let timer;
    let busy = false;
    let authorized = true;
    let disposed = false;
    let controller;

    function render(data) {
        const job = data.job;
        state.textContent = job ? `${phases[job.state] || job.state}: ${job.completed} of ${job.total} games refreshed` : 'No refresh run yet';
        progress.max = Math.max(1, job?.total || 0);
        progress.value = job?.completed || 0;
        popularity.querySelector('[data-popscore-busy]').hidden = !data.running;
        popularity.querySelector('[data-popscore-completed]').textContent = `Last completed: ${data.lastCompleted || 'Never'}`;
        popularity.querySelector('[data-popscore-next]').textContent = `Next refresh: ${data.nextRefresh}`;
        error.textContent = job?.error || (!data.configured ? 'IGDB is not configured.' : '');
        start.disabled = data.running || !data.configured;
        cancel.hidden = !data.running;
        cancel.disabled = job?.state === 'canceling';
    }

    async function update(action) {
        if (busy || !authorized || disposed) return;
        clearTimeout(timer);
        busy = true;
        start.disabled = cancel.disabled = true;
        controller = new AbortController();
        try {
            const response = await fetch(`/api/popscore${action ? `/${action}` : ''}`, {
                method: action ? 'POST' : 'GET', signal: controller.signal,
            });
            if ([401, 403].includes(response.status)) authorized = false;
            const data = await response.json();
            if (!response.ok && response.status !== 409) throw new Error(data.error || `HTTP ${response.status}`);
            render(data);
        } catch (failure) {
            if (!controller.signal.aborted) {
                error.textContent = `${failure.message}${authorized ? ' Retrying status shortly.' : ' Log in again to check your role.'}`;
                console.error('Popularity status failed', failure);
            }
        } finally {
            busy = false;
            if (!disposed && authorized && !document.hidden) timer = setTimeout(() => update(), 2000);
        }
    }

    start.addEventListener('click', () => update('start'));
    cancel.addEventListener('click', () => update('cancel'));
    document.addEventListener('visibilitychange', () => {
        clearTimeout(timer);
        if (!document.hidden) update();
    });
    window.addEventListener('pagehide', () => {
        disposed = true;
        clearTimeout(timer);
        controller?.abort();
    });
    window.addEventListener('pageshow', event => {
        if (event.persisted) { disposed = false; update(); }
    });
    if (!document.hidden) update();
}

// Admin page: refresh the sync panels every 2 seconds while a sync runs, every 15 seconds otherwise
const adminStatus = document.querySelector('[data-admin-status]');
if (adminStatus) {
    let timer;
    const poll = async () => {
        clearTimeout(timer);
        if (document.hidden) return;
        try {
            const response = await fetch('/api/admin/status.html', { cache: 'no-store' });
            if ([401, 403].includes(response.status)) return;
            if (response.ok) adminStatus.innerHTML = await response.text();
        } catch (failure) {
            console.error('Admin status failed', failure);
        }
        const running = adminStatus.querySelector('[data-running="1"]');
        timer = setTimeout(poll, running ? 2000 : 15000);
    };
    timer = setTimeout(poll, adminStatus.querySelector('[data-running="1"]') ? 2000 : 15000);
    document.addEventListener('visibilitychange', () => { if (!document.hidden) poll(); });
}

// Live events: reload once a minute while the tab is visible to pick up new reveals
const live = document.querySelector('[data-live-refresh]');
if (live) {
    const seconds = Math.max(30, Number(live.dataset.liveRefresh) || 60);
    setInterval(() => {
        if (!document.hidden && !document.querySelector('.bell.busy')) location.reload();
    }, seconds * 1000);
}

// Collapsible sidebar sections remember whether they were open
for (const details of document.querySelectorAll('details[data-remember]')) {
    const key = `open:${details.dataset.remember}`;
    try { details.open = localStorage.getItem(key) === '1'; } catch { /* storage blocked */ }
    details.addEventListener('toggle', () => {
        try { localStorage.setItem(key, details.open ? '1' : '0'); } catch { /* storage blocked */ }
    });
}

// Confirmation modals: <button data-open-dialog="id"> opens <dialog id>, [data-close-dialog] closes it
document.addEventListener('click', (event) => {
    const opener = event.target.closest('[data-open-dialog]');
    if (opener) document.getElementById(opener.dataset.openDialog)?.showModal();
    const closer = event.target.closest('[data-close-dialog]');
    if (closer) closer.closest('dialog')?.close();
    // A click on the backdrop lands on the dialog element itself
    if (event.target.matches?.('dialog.modal')) event.target.close();
});

// Endless calendar: instead of the pager, more days load as either end comes into view, until no releases are
// left that way. The previous days are loaded right away above the first ones, keeping the view where it was.
const endlessPager = document.querySelector('.pager[data-endless]');
const calendarDays = document.querySelector('.calendar-days');
if (endlessPager && calendarDays && 'IntersectionObserver' in window) {
    endlessPager.classList.add('endless');
    // The view is kept in place by hand below, so the browser's own scroll anchoring must not add to it
    document.documentElement.style.overflowAnchor = 'none';
    // "No releases between …" belongs between the earlier and later days
    const emptyNote = calendarDays.previousElementSibling?.matches('.empty') ? calendarDays.previousElementSibling : null;
    if (emptyNote) calendarDays.prepend(emptyNote);
    const topSentinel = document.createElement('div');
    topSentinel.className = 'endless-top';
    calendarDays.before(topSentinel);

    const loadDays = async (url) => {
        const response = await fetch(url, { headers: { Accept: 'text/html' } });
        if (!response.ok) throw new Error(`HTTP ${response.status}`);
        const page = new DOMParser().parseFromString(await response.text(), 'text/html');
        const days = page.querySelector('.calendar-days');
        if (!days) throw new Error('Days missing');
        return {
            days: [...days.children].map(day => document.importNode(day, true)),
            later: page.querySelector('.pager [data-later]')?.href ?? null,
            earlier: page.querySelector('.pager [data-earlier]')?.href ?? null,
        };
    };

    // One direction: `load` fetches and inserts, `watch` is the element whose coming into view loads more
    const endless = ({ url, watch, rootMargin, insert, spinner }) => {
        let loading = false;
        const observer = new IntersectionObserver(entries => {
            if (entries.some(entry => entry.isIntersecting)) more();
        }, { rootMargin });
        const more = async () => {
            if (loading || !url) return;
            loading = true;
            spinner.classList.add('loading');
            try {
                const result = await loadDays(url);
                insert(result.days);
                url = insert === prepend ? result.earlier : result.later;
            } catch (error) {
                // Fall back to the pager's links
                console.error('Loading more days failed', error);
                url = null;
                endlessPager.classList.remove('endless');
                endlessPager.hidden = false;
            } finally {
                loading = false;
                spinner.classList.remove('loading');
            }
            // Observing again reports the element at once if it is still in view (e.g. after days without releases)
            observer.unobserve(watch);
            if (url) observer.observe(watch);
            else if (watch === endlessPager && endlessPager.classList.contains('endless')) endlessPager.hidden = true;
        };
        return { start: () => url && observer.observe(watch), more };
    };

    // Earlier days go above the first ones; the page scrolls down by what was added, so nothing moves on screen
    const prepend = days => {
        const anchor = calendarDays.firstElementChild;
        const before = anchor?.getBoundingClientRect().top ?? 0;
        calendarDays.prepend(...days);
        if (anchor) window.scrollBy(0, anchor.getBoundingClientRect().top - before);
    };
    const append = days => calendarDays.append(...days);

    const later = endless({ url: endlessPager.querySelector('[data-later]')?.href ?? null, watch: endlessPager, rootMargin: '0px 0px 1200px 0px', insert: append, spinner: endlessPager });
    const earlier = endless({ url: endlessPager.querySelector('[data-earlier]')?.href ?? null, watch: topSentinel, rootMargin: '600px 0px 0px 0px', insert: prepend, spinner: topSentinel });
    if (!endlessPager.querySelector('[data-later]')) endlessPager.hidden = true;
    later.start();
    // Preload the previous days, then load older ones as the top comes into view
    earlier.more().then(() => earlier.start());
}

// One-off notices (e.g. after generating a new calendar URL) drop their query, so a reload doesn't repeat them
if (document.querySelector('[data-clear-query]') && location.search) history.replaceState(null, '', location.pathname);

// Days of fixed-height month calendars that cut games off get .overflowing and the hidden count (shown as "+N";
// the day expands over its neighbours on hover)
function markOverflowingDays(root = document) {
    for (const cell of root.querySelectorAll('.months:not(.fit) .month-cell:not(.blank)')) {
        cell.classList.remove('overflowing');
        const limit = cell.clientHeight;
        const hidden = [...cell.querySelectorAll('.mini-game')].filter(game => game.offsetTop + game.offsetHeight > limit).length;
        cell.dataset.more = hidden;
        cell.classList.toggle('overflowing', hidden > 0);
    }
}
markOverflowingDays();
let overflowTimer;
window.addEventListener('resize', () => {
    clearTimeout(overflowTimer);
    overflowTimer = setTimeout(markOverflowingDays, 150);
});

// Month arrows inside a section swap just that section's month, so the page doesn't reload or jump
document.addEventListener('click', async (event) => {
    const arrow = event.target.closest('.months[id] a.month-arrow');
    if (!arrow || event.metaKey || event.ctrlKey || event.shiftKey) return;
    const section = arrow.closest('.months[id]');
    const url = new URL(arrow.href, location.href);
    url.hash = '';
    event.preventDefault();
    try {
        const response = await fetch(url, { headers: { Accept: 'text/html' } });
        if (!response.ok) throw new Error(`HTTP ${response.status}`);
        const page = new DOMParser().parseFromString(await response.text(), 'text/html');
        const replacement = page.getElementById(section.id);
        if (!replacement) throw new Error('Section missing');
        const swapped = document.importNode(replacement, true);
        section.replaceWith(swapped);
        markOverflowingDays(swapped.parentElement);
        history.replaceState(null, '', url);
    } catch (error) {
        console.error('Switching the month failed', error);
        location.href = arrow.href;
    }
});

// Game modal: clicking a cover (or a name in month view) shows details here instead of opening IGDB;
// Cmd/Ctrl/Shift-clicks and middle clicks still open IGDB
const gameDialog = document.getElementById?.('game-dialog');
const PRELOAD_TIMEOUT_MS = 8000;

// Resolves once every image is loaded (or failed), so the modal opens complete
function preloadImages(urls) {
    return Promise.all([...new Set(urls)].map(url => new Promise(resolve => {
        const image = new Image();
        image.onload = image.onerror = resolve;
        image.src = url;
    })));
}

document.addEventListener('click', async (event) => {
    const trigger = event.target.closest('[data-game-detail]');
    if (!trigger || !gameDialog || event.metaKey || event.ctrlKey || event.shiftKey || event.button !== 0) return;
    event.preventDefault();
    // A spinner over the clicked cover while details and images load in the background
    const host = trigger.closest('.mini-game, .agenda-row')?.querySelector('.mini-cover, .agenda-cover') ?? trigger;
    if (host.querySelector('.loading-overlay')) return;
    const overlay = document.createElement('span');
    overlay.className = 'loading-overlay';
    overlay.innerHTML = '<span class="spinner"></span>';
    host.append(overlay);
    try {
        const response = await fetch(`/games/${trigger.dataset.gameDetail}/detail`, { headers: { Accept: 'text/html' } });
        if (!response.ok) throw new Error(`HTTP ${response.status}`);
        const template = document.createElement('template');
        template.innerHTML = await response.text();
        const images = [...template.content.querySelectorAll('img')].map(image => image.src);
        await Promise.race([preloadImages(images), new Promise(resolve => setTimeout(resolve, PRELOAD_TIMEOUT_MS))]);
        gameDialog.replaceChildren(template.content);
        gameDialog.showModal();
        for (const strip of gameDialog.querySelectorAll('.media-strip')) updateStripScroll(strip);
        // An entry of its own, so the browser's back button closes the modal
        if (!history.state?.gameDialog) history.pushState({ ...history.state, gameDialog: true }, '');
        // Focus the dialog itself, so no control shows a focus ring after a mouse click
        gameDialog.focus();
    } catch (error) {
        console.error('Loading game details failed', error);
        location.href = trigger.href;
    } finally {
        overlay.remove();
    }
});

// Media carousel: thumbnails, the ← → buttons and the arrow keys switch the stage, looping at both ends;
// trailers load the (privacy-enhanced) YouTube player only on click
function showMedia(dialog, index) {
    const thumbs = [...dialog.querySelectorAll('.media-thumb')];
    const stage = dialog.querySelector('[data-media-stage]');
    if (!thumbs.length || !stage) return;
    const thumb = thumbs[(index + thumbs.length) % thumbs.length];
    for (const other of thumbs) other.classList.toggle('active', other === thumb);
    thumb.scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: 'smooth' });
    stage.replaceChildren();
    if (thumb.dataset.mediaKind === 'video') {
        const poster = document.createElement('button');
        poster.type = 'button';
        poster.className = 'media-poster';
        poster.dataset.video = thumb.dataset.mediaId;
        poster.setAttribute('aria-label', thumb.getAttribute('aria-label'));
        const image = document.createElement('img');
        image.src = thumb.dataset.mediaThumb;
        image.alt = '';
        poster.append(image, thumb.querySelector('.play-overlay').cloneNode(true));
        stage.append(poster);
    } else {
        const image = document.createElement('img');
        image.src = thumb.dataset.mediaFull;
        image.alt = thumb.getAttribute('aria-label');
        stage.append(image);
    }
}

// Thumbnail strip: ‹ › scroll it by 80% of its visible width; each arrow only shows while there is more that way
function updateStripScroll(strip) {
    const wrap = strip.closest('.media-strip-wrap');
    if (!wrap) return;
    const end = strip.scrollWidth - strip.clientWidth;
    wrap.querySelector('.strip-scroll.previous').hidden = strip.scrollLeft <= 1;
    wrap.querySelector('.strip-scroll.next').hidden = strip.scrollLeft >= end - 1;
}

document.addEventListener('scroll', (event) => {
    if (event.target.classList?.contains('media-strip')) updateStripScroll(event.target);
}, true);
window.addEventListener('resize', () => {
    for (const strip of document.querySelectorAll('dialog[open] .media-strip')) updateStripScroll(strip);
});

function stepMedia(dialog, step) {
    const thumbs = [...dialog.querySelectorAll('.media-thumb')];
    showMedia(dialog, thumbs.findIndex(thumb => thumb.classList.contains('active')) + step);
}

document.addEventListener('click', (event) => {
    const dialog = event.target.closest('dialog');
    const thumb = event.target.closest('.media-thumb');
    if (thumb && dialog) {
        showMedia(dialog, [...dialog.querySelectorAll('.media-thumb')].indexOf(thumb));
        return;
    }
    const scroll = event.target.closest('[data-strip-scroll]');
    if (scroll) {
        const strip = scroll.closest('.media-strip-wrap').querySelector('.media-strip');
        strip.scrollBy({ left: Number(scroll.dataset.stripScroll) * strip.clientWidth * 0.8, behavior: 'smooth' });
        return;
    }
    const step = event.target.closest('[data-media-step]');
    if (step && dialog) {
        stepMedia(dialog, Number(step.dataset.mediaStep));
        return;
    }
    const poster = event.target.closest('.media-poster[data-video]');
    if (poster) {
        const frame = document.createElement('iframe');
        frame.src = `https://www.youtube-nocookie.com/embed/${encodeURIComponent(poster.dataset.video)}?autoplay=1&rel=0`;
        frame.allow = 'autoplay; encrypted-media; fullscreen; picture-in-picture';
        frame.allowFullscreen = true;
        frame.title = poster.getAttribute('aria-label');
        poster.replaceWith(frame);
    }
});

document.addEventListener('keydown', (event) => {
    if (!gameDialog?.open || !['ArrowLeft', 'ArrowRight'].includes(event.key) || event.altKey || event.metaKey || event.ctrlKey) return;
    if (!gameDialog.querySelector('.media-thumb')) return;
    event.preventDefault();
    stepMedia(gameDialog, event.key === 'ArrowLeft' ? -1 : 1);
});
// Closing the modal stops a playing trailer
gameDialog?.addEventListener('close', () => {
    gameDialog.innerHTML = '';
    // Closed by ×, the backdrop or Escape: drop the modal's history entry too
    if (history.state?.gameDialog) history.back();
});
// Back closes the modal
window.addEventListener('popstate', () => {
    if (gameDialog?.open && !history.state?.gameDialog) gameDialog.close();
});

// Friend popovers: one open at a time, closed by a tap elsewhere, and kept inside the viewport
document.addEventListener('click', (event) => {
    for (const open of document.querySelectorAll('details.friends[open]')) if (!open.contains(event.target)) open.open = false;
});
document.addEventListener('toggle', (event) => {
    const details = event.target;
    if (!details.matches?.('details.friends') || !details.open) return;
    const list = details.querySelector('.friends-list');
    list.style.removeProperty('--shift');
    const box = list.getBoundingClientRect();
    const margin = 8;
    const overRight = box.right - (document.documentElement.clientWidth - margin);
    if (overRight > 0) list.style.setProperty('--shift', `${-overRight}px`);
    else if (box.left < margin) list.style.setProperty('--shift', `${margin - box.left}px`);
}, true);
