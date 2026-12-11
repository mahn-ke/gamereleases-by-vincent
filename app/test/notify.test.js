import test from 'node:test';
import assert from 'node:assert/strict';
import { Notifier, composeMail } from '../src/notify.js';
import { seededStore, testConfig } from './helpers.js';

const quiet = { info() {}, warn() {}, error() {} };

function fakeTransport({ failFor = [] } = {}) {
    const sent = [];
    return {
        sent,
        async sendMail(mail) {
            if (failFor.includes(mail.to)) throw new Error('SMTP refused');
            sent.push(mail);
        },
    };
}

// 2026-11-13 00:00:30 in Berlin (CET) is 2026-11-12 23:00:30 UTC
const midnightBeforeNov14 = () => new Date('2026-11-12T23:00:30Z');

test('mails each user once about tracked games releasing tomorrow (Berlin)', async () => {
    const { store, alice, bob } = seededStore();
    store.setReminder(alice.id, 1, true);
    store.setReminder(alice.id, 2, true);
    store.setReminder(alice.id, 3, true); // releases the day after tomorrow
    store.setReminder(bob.id, 2, true);
    const transport = fakeTransport();
    const notifier = new Notifier({ store, transport, config: testConfig(), log: quiet, clock: midnightBeforeNov14 });

    assert.deepEqual(await notifier.runIfDue(), { sent: 2, failed: 0 });
    assert.equal(transport.sent.length, 2);
    const toAlice = transport.sent.find(mail => mail.to === 'alice@example.test');
    assert.equal(toAlice.from, 'releases@example.test');
    assert.equal(toAlice.subject, "Out tomorrow: 2 games you're tracking");
    assert.match(toAlice.text, /Releasing tomorrow, Saturday, November 14, 2026:/);
    assert.match(toAlice.text, /Ova Magica \(PlayStation 5 \/ Xbox Series X\)/);
    assert.doesNotMatch(toAlice.text, /Remastered/);
    const toBob = transport.sent.find(mail => mail.to === 'bob@example.test');
    assert.equal(toBob.subject, 'Out tomorrow: Warhammer Survivors');

    // Same Berlin day: not due again; forced rerun finds nothing new
    assert.equal(await notifier.runIfDue(), null);
    assert.deepEqual(await notifier.run(), { sent: 0, failed: 0 });
    assert.equal(transport.sent.length, 2);
});

test('a failed mail is retried later without resending successful ones', async () => {
    const { store, alice, bob } = seededStore();
    store.setReminder(alice.id, 1, true);
    store.setReminder(bob.id, 2, true);
    const flaky = fakeTransport({ failFor: ['bob@example.test'] });
    const notifier = new Notifier({ store, transport: flaky, config: testConfig(), log: quiet, clock: midnightBeforeNov14 });
    assert.deepEqual(await notifier.runIfDue(), { sent: 1, failed: 1 });
    assert.equal(store.getMeta('last_notify_day'), null);

    const healthy = fakeTransport();
    notifier.transport = healthy;
    assert.deepEqual(await notifier.runIfDue(), { sent: 1, failed: 0 });
    assert.deepEqual(healthy.sent.map(mail => mail.to), ['bob@example.test']);
    assert.equal(store.getMeta('last_notify_day'), '2026-11-13');
});

test('refreshes tracked games before mailing and tolerates IGDB failures', async () => {
    const { store, alice } = seededStore();
    store.setReminder(alice.id, 1, true);
    let refreshed = 0;
    const sync = { async refreshTracked() { refreshed++; throw new Error('IGDB down'); } };
    const transport = fakeTransport();
    const notifier = new Notifier({ store, transport, sync, config: testConfig(), log: quiet, clock: midnightBeforeNov14 });
    await notifier.run();
    assert.equal(refreshed, 1);
    assert.equal(transport.sent.length, 1);
});

test('mail HTML escapes game names', () => {
    const mail = composeMail({
        recipient: { games: [{ id: 3, name: '<script>x</script>', url: 'https://x.test/?a=1&b="2"', platforms: ['Switch'] }] },
        day: '2026-11-15',
        baseUrl: 'https://gamereleases.example.test',
    });
    assert.doesNotMatch(mail.html, /<script>/);
    assert.match(mail.html, /&lt;script&gt;x&lt;\/script&gt;/);
    assert.match(mail.html, /href="https:\/\/x\.test\/\?a=1&amp;b=&quot;2&quot;"/);
});

test('users who switched release mails off are skipped', async () => {
    const { store, alice, bob } = seededStore();
    store.setReminder(alice.id, 1, true);
    store.setReminder(bob.id, 2, true);
    store.setEmailNotifications(alice.id, false);
    const transport = fakeTransport();
    const notifier = new Notifier({ store, transport, config: testConfig(), log: quiet, clock: midnightBeforeNov14 });
    assert.deepEqual(await notifier.run(), { sent: 1, failed: 0 });
    assert.deepEqual(transport.sent.map(mail => mail.to), ['bob@example.test']);
});

const sampleGame = { id: 1, name: 'Starfall Saga', url: 'https://www.igdb.com/games/starfall-saga', platforms: ['PC', 'Switch'], coverImageId: 'co5' };
const themedMail = games => composeMail({ recipient: { games }, day: '2026-11-14', baseUrl: 'https://gamereleases.example.test' });

test('mail HTML is a themed card layout with cover, headline day and reminders button', () => {
    const mail = themedMail([sampleGame]);
    assert.match(mail.html, /<meta name="color-scheme" content="dark">/);
    assert.match(mail.html, /<img src="cid:logo@gamereleases"[^>]*alt="gamereleases"/);
    assert.match(mail.html, />Upcoming game<\/h1>/);
    assert.match(mail.html, /<img src="https:\/\/images\.igdb\.com\/igdb\/image\/upload\/t_cover_big\/co5\.jpg"[^>]*alt="Starfall Saga cover"/);
    assert.match(mail.html, /<a href="https:\/\/www\.igdb\.com\/games\/starfall-saga"[^>]*>Starfall Saga<\/a>/);
    assert.match(mail.html, /PC \/ Switch/);
    assert.match(mail.html, /Releasing tomorrow, <strong[^>]*>Saturday, November 14, 2026<\/strong>/);
    assert.doesNotMatch(mail.html, /Releases tomorrow ·/, 'the day is only in the headline');
    assert.match(mail.html, /<a href="https:\/\/gamereleases\.example\.test\/reminders"[^>]*>Manage your reminders<\/a>/);
    assert.match(mail.html, /<v:roundrect[^>]*href="https:\/\/gamereleases\.example\.test\/reminders"/);
    assert.match(mail.html, /display:none[^>]*>Starfall Saga releases tomorrow, Saturday, November 14, 2026\./);
    // Plain-text alternative stays
    assert.match(mail.text, /Starfall Saga \(PC \/ Switch\)/);
});

test('mail embeds its icons as inline CID attachments', () => {
    const mail = themedMail([sampleGame]);
    const cids = mail.attachments.map(attachment => attachment.cid);
    assert.deepEqual(cids, ['logo@gamereleases', 'platforms@gamereleases']);
    for (const attachment of mail.attachments) {
        assert.equal(attachment.contentType, 'image/png');
        assert.equal(attachment.contentDisposition, 'inline');
        assert.deepEqual([...attachment.content.subarray(1, 4)].map(c => String.fromCharCode(c)).join(''), 'PNG');
        assert.match(mail.html, new RegExp(`src="cid:${attachment.cid}"`));
    }
});

test('mail with several games uses a plural headline and a placeholder for missing covers', () => {
    const mail = themedMail([sampleGame, { id: 2, name: 'Harbor Lights', url: null, platforms: [] }]);
    assert.match(mail.html, />Upcoming games<\/h1>/);
    assert.match(mail.html, /display:none[^>]*>2 games you&#39;re tracking release tomorrow/);
    assert.match(mail.html, /src="cid:no-cover@gamereleases"/);
    assert.match(mail.html, /No image/);
    assert.match(mail.html, /Platforms TBA/);
    assert.ok(mail.attachments.some(attachment => attachment.cid === 'no-cover@gamereleases'));
    assert.equal((mail.html.match(/images\.igdb\.com/g) || []).length, 1);
});

test('mails carry an unsubscribe link and one-click headers', async () => {
    const { store, alice } = seededStore();
    store.setReminder(alice.id, 1, true);
    const transport = fakeTransport();
    const notifier = new Notifier({ store, transport, config: testConfig(), log: quiet, clock: midnightBeforeNov14 });
    await notifier.run();
    const [mail] = transport.sent;
    const url = mail.list.unsubscribe;
    assert.match(url, /^https:\/\/gamereleases\.example\.test\/unsubscribe\/alice\/[\w-]{43}$/);
    assert.equal(mail.headers['List-Unsubscribe-Post'], 'List-Unsubscribe=One-Click');
    assert.match(mail.html, /You get this email because you set a reminder on <a href="https:\/\/gamereleases\.example\.test"[^>]*>gamereleases\.example\.test<\/a>\./);
    assert.ok(mail.html.includes(`<a href="${url}"`) && /Unsubscribe<\/a>/.test(mail.html));
    assert.match(mail.text, new RegExp(`Unsubscribe: ${url}$`));
});

test('mails follow the recipient language, falling back to the configured default', async () => {
    const { store, alice, bob } = seededStore();
    store.upsertUser({ sub: 'sub-alice', username: 'alice', email: 'alice@example.test', locale: 'en' });
    store.setReminder(alice.id, 1, true);
    store.setReminder(bob.id, 2, true);
    const transport = fakeTransport();
    const notifier = new Notifier({ store, transport, config: { ...testConfig(), defaultUserLocale: 'de' }, log: quiet, clock: midnightBeforeNov14 });
    await notifier.run();
    const toAlice = transport.sent.find(mail => mail.to === 'alice@example.test');
    const toBob = transport.sent.find(mail => mail.to === 'bob@example.test');
    assert.equal(toAlice.subject, 'Out tomorrow: Ova Magica');
    assert.equal(toBob.subject, 'Erscheint morgen: Warhammer Survivors');
    assert.match(toBob.html, /<html lang="de"/);
    assert.match(toBob.html, />Bald erhältlich<\/h1>/);
    assert.match(toBob.html, /Erscheint morgen, <strong[^>]*>Samstag, 14\. November 2026<\/strong>/);
    assert.match(toBob.html, />Erinnerungen verwalten</);
    assert.match(toBob.html, /Du bekommst diese Mail, weil du auf <a[^>]*>gamereleases\.example\.test<\/a> eine Erinnerung gesetzt hast\./);
    assert.match(toBob.html, />Abbestellen<\/a>/);
    assert.match(toBob.text, /^Erscheint morgen, Samstag, 14\. November 2026:/);
    assert.match(toBob.text, /Abbestellen: https:\/\/gamereleases\.example\.test\/unsubscribe\/bob\//);
});
