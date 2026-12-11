import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

const script = readFileSync(new URL('../public/app.js', import.meta.url), 'utf8');
const turn = () => new Promise(resolve => setImmediate(resolve));

function client(widget, fetch) {
    const listeners = new Map();
    const elements = new Map();
    const timers = new Map();
    let timerId = 0;
    const panel = {
        querySelector(selector) {
            if (!elements.has(selector)) elements.set(selector, {
                textContent: '', hidden: false, disabled: false,
                addEventListener(event, callback) { listeners.set(`${selector}:${event}`, callback); },
            });
            return elements.get(selector);
        },
    };
    const document = {
        hidden: false,
        querySelector(selector) { return widget && selector === '[data-popscore]' ? panel : null; },
        querySelectorAll() { return []; },
        addEventListener(event, callback) { listeners.set(`document:${event}`, callback); },
    };
    runInNewContext(script, {
        document, fetch, AbortController, console,
        window: { addEventListener(event, callback) { listeners.set(`window:${event}`, callback); } },
        setTimeout(callback) { timers.set(++timerId, callback); return timerId; },
        clearTimeout(id) { timers.delete(id); },
    });
    return { document, elements, listeners, timers };
}

test('ordinary pages do not request admin status or schedule widget polling', () => {
    const page = client(false, () => { throw new Error('Should not fetch'); });
    assert.equal(page.timers.size, 0);
});

test('admin widget shows progress, cancellation, completion and next schedule without blocking page actions', async () => {
    const calls = [];
    let state = {
        configured: true, running: true,
        job: { state: 'fetching_metrics', completed: 20, total: 200 },
        lastCompleted: null, nextRefresh: '2026/12/22 07:00:00 Europe/Berlin',
    };
    const page = client(true, async (url, options) => {
        calls.push({ url, options });
        if (url.endsWith('/cancel')) state = { ...state, running: false, job: { ...state.job, state: 'canceled' } };
        return { ok: true, status: 200, json: async () => state };
    });
    await turn();
    assert.match(page.elements.get('[data-popscore-state]').textContent, /20 of 200 games refreshed/);
    assert.equal(page.elements.get('progress').value, 20);
    assert.equal(page.elements.get('progress').max, 200);
    assert.equal(page.elements.get('[data-popscore-cancel]').hidden, false);
    await page.listeners.get('[data-popscore-cancel]:click')();
    assert.equal(calls.at(-1).options.method, 'POST');
    assert.match(page.elements.get('[data-popscore-state]').textContent, /Canceled/);
    state = {
        ...state, job: { state: 'completed', completed: 200, total: 200 },
        lastCompleted: '2026/12/21 15:12:23 Europe/Berlin',
    };
    page.document.hidden = true;
    page.listeners.get('document:visibilitychange')();
    assert.equal(page.timers.size, 0);
    page.document.hidden = false;
    page.listeners.get('document:visibilitychange')();
    await turn();
    assert.match(page.elements.get('[data-popscore-completed]').textContent, /Completed:|completed:/);
    assert.match(page.elements.get('[data-popscore-completed]').textContent, /2026\/12\/21 15:12:23 Europe\/Berlin/);
    assert.match(page.elements.get('[data-popscore-next]').textContent, /2026\/12\/22 07:00:00 Europe\/Berlin/);
    assert.equal(page.elements.get('[data-popscore-busy]').hidden, true);
    page.listeners.get('window:pagehide')();
    assert.equal(page.timers.size, 0);
});

test('the mail toggle saves via the API, retries after 1, 2 and 5 seconds, then flips back with a notice', async () => {
    const listeners = new Map();
    const delays = [];
    let notice = null;
    const box = { checked: false, disabled: false, matches: selector => selector.includes('.mail-form[data-api]') };
    box.form = { dataset: { api: '/api/users/alice/notifications', errorLabel: 'Saving failed' } };
    const document = {
        hidden: false,
        querySelector: selector => selector === 'main .topbar' ? { after: element => { notice = element; } } : null,
        querySelectorAll: () => [],
        addEventListener: (event, callback) => listeners.set(`document:${event}`, callback),
        createElement: () => ({ dataset: {}, setAttribute() {}, scrollIntoView() {} }),
    };
    let calls = 0;
    const run = fetch => runInNewContext(script, {
        document, fetch, AbortController, console: { error() {} }, location: {}, history: {},
        window: { addEventListener() {} },
        setTimeout: (callback, ms) => { delays.push(ms); callback(); return 1; }, clearTimeout() {},
    });
    run(async () => { calls++; return { ok: false, status: 503 }; });
    box.checked = true;
    listeners.get('document:change')({ target: box });
    for (let i = 0; i < 20; i++) await turn();
    assert.equal(calls, 4, 'one attempt and three retries');
    assert.deepEqual(delays, [1000, 2000, 5000]);
    assert.equal(box.checked, false, 'flipped back');
    assert.equal(box.disabled, false);
    assert.equal(notice?.textContent, 'Saving failed');

    // Success: stays checked, enabled again, no notice
    notice = null; calls = 0; delays.length = 0;
    run(async () => { calls++; return { ok: true, status: 200 }; });
    box.checked = true;
    listeners.get('document:change')({ target: box });
    assert.equal(box.disabled, true, 'disabled while saving');
    for (let i = 0; i < 5; i++) await turn();
    assert.equal(calls, 1);
    assert.equal(box.checked, true);
    assert.equal(box.disabled, false);
    assert.equal(notice, null);
});
