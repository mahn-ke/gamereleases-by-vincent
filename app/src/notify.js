import nodemailer from 'nodemailer';
import { addDays, dayInZone, nextMidnightInZone } from './time.js';
import { formatDay, renderReleaseMail } from './mail/release-mail.js';
import { unsubscribeUrl as buildUnsubscribeUrl } from './unsubscribe.js';
import { translator } from './i18n.js';

export function createTransport(smtp) {
    if (!smtp.host || !smtp.from) return null;
    return nodemailer.createTransport({
        host: smtp.host,
        port: smtp.port,
        secure: smtp.security === 'force_tls',
        requireTLS: smtp.security === 'starttls',
        ignoreTLS: smtp.security === 'off',
        auth: smtp.username ? { user: smtp.username, pass: smtp.password } : undefined,
    });
}

export function composeMail({ recipient, day, baseUrl, unsubscribeUrl = null, locale = 'en' }) {
    const t = translator(locale);
    const date = formatDay(day, locale);
    const count = recipient.games.length;
    const subject = count === 1 ? t('mailSubjectOne', recipient.games[0].name) : t('mailSubjectMany', count);
    const line = game => `${game.name}${game.platforms.length ? ` (${game.platforms.join(' / ')})` : ''}`;
    const text = [
        `${t('mailReleasingTomorrow')} ${date}:`, '',
        ...recipient.games.map(game => `- ${line(game)}${game.url ? `\n  ${game.url}` : ''}`), '',
        `${t('mailManage')}: ${baseUrl}/reminders`, '',
        t('mailWhy', { site: new URL(baseUrl).host }),
        ...(unsubscribeUrl ? [`${t('unsubscribe')}: ${unsubscribeUrl}`] : []),
    ].join('\n');
    // Sent as multipart/alternative (text + html); the html's icons travel as inline CID attachments
    const { html, attachments } = renderReleaseMail({ games: recipient.games, day, baseUrl, unsubscribeUrl, locale });
    // RFC 8058 one-click unsubscribe: mail clients POST to the same link
    const list = unsubscribeUrl ? { list: { unsubscribe: unsubscribeUrl }, headers: { 'List-Unsubscribe-Post': 'List-Unsubscribe=One-Click' } } : {};
    return { subject, text, html, attachments, ...list };
}

// Sends "releasing tomorrow" mails at 00:00 Europe/Berlin. Each (user, game, day)
// is mailed at most once, so catch-up runs after downtime or failures are safe.
export class Notifier {
    constructor({ store, transport, sync, config, log = console, clock = () => new Date() }) {
        this.store = store;
        this.transport = transport;
        this.sync = sync;
        this.config = config;
        this.log = log;
        this.clock = clock;
    }

    async run() {
        const today = dayInZone(this.clock(), this.config.timeZone);
        if (!this.transport) {
            this.log.warn('Release mails skipped: SMTP_HOST / SMTP_FROM are not set');
            return { sent: 0, failed: 0 };
        }
        try {
            await this.sync?.refreshTracked();
        } catch (error) {
            this.log.error('Refreshing tracked games before mailing failed; using cached dates:', error.message);
        }
        const day = addDays(today, 1);
        let sent = 0;
        let failed = 0;
        for (const recipient of this.store.pendingNotifications(day)) {
            const unsubscribeUrl = buildUnsubscribeUrl(this.config.baseUrl, this.store.unsubscribeSalt(), recipient);
            const mail = composeMail({ recipient, day, baseUrl: this.config.baseUrl, unsubscribeUrl, locale: recipient.locale || this.config.defaultUserLocale });
            try {
                await this.transport.sendMail({ from: this.config.smtp.from, to: recipient.email, ...mail });
                this.store.markNotified(recipient.userId, recipient.games.map(game => game.id), day);
                sent++;
            } catch (error) {
                failed++;
                this.log.error(`Release mail to user ${recipient.username} failed:`, error.message);
            }
        }
        if (!failed) this.store.setMeta('last_notify_day', today);
        if (sent || failed) this.log.info(`Release mails for ${day}: ${sent} sent, ${failed} failed`);
        return { sent, failed };
    }

    async runIfDue() {
        const today = dayInZone(this.clock(), this.config.timeZone);
        if (this.store.getMeta('last_notify_day') === today) return null;
        return this.run();
    }

    start() {
        const safe = () => this.runIfDue().catch(error => this.log.error('Release mails failed:', error.message));
        const scheduleMidnight = () => {
            const delay = nextMidnightInZone(this.clock(), this.config.timeZone) - this.clock();
            this.midnightTimer = setTimeout(() => { safe(); scheduleMidnight(); }, Math.max(1000, delay + 1000));
            this.midnightTimer.unref?.();
        };
        safe();
        scheduleMidnight();
        // Retries a failed or missed run during the day
        this.retryTimer = setInterval(safe, 15 * 60 * 1000);
        this.retryTimer.unref?.();
    }

    stop() {
        clearTimeout(this.midnightTimer);
        clearInterval(this.retryTimer);
    }
}
