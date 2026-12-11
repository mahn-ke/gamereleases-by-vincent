import { readFileSync } from 'node:fs';
import { html, raw, toString } from '../html.js';
import { coverUrl } from '../igdb.js';
import { translator } from '../i18n.js';

// Email-safe rendering of the "releasing tomorrow" mail in the site's dark theme:
// table layout, inline styles plus bgcolor for Outlook, a VML button for Outlook
// desktop, and PNG icons embedded as CID attachments (SVG is blocked by Gmail and
// Outlook, and CID images show without loading remote content).

const asset = (file, cid) => ({
    filename: file.split('/').pop(),
    content: readFileSync(new URL(file, import.meta.url)),
    cid,
    contentType: 'image/png',
    contentDisposition: 'inline',
});

const ASSETS = {
    logo: asset('../../public/icon-64.png', 'logo@gamereleases'),
    platforms: asset('./platforms.png', 'platforms@gamereleases'),
    noCover: asset('./no-cover.png', 'no-cover@gamereleases'),
};

const C = {
    bg: '#15102f', panel: '#1d1642', panel2: '#241b52', line: '#2e2463', text: '#f1edff',
    muted: '#9c90d6', accent: '#7c3aed', when: '#c4b5fd', noimg: '#3b3170', noimgText: '#5a4b9e',
};
// raw() keeps the quotes literal instead of &#39; inside style attributes
const FONT = raw(`system-ui,-apple-system,'Segoe UI',Roboto,Helvetica,Arial,sans-serif`);
const COVER = { width: 120, height: 170 }; // IGDB t_cover_big is 264x374

export const formatDay = (day, locale = 'en') => translator(locale).longDate(day);

// A small icon followed by text, as a table so it lines up in Outlook too
function iconLine(image, text, color, top) {
    return html`<table role="presentation" cellpadding="0" cellspacing="0" border="0" style="border-collapse:collapse;margin-top:${top}px;">
        <tr>
            <td width="16" valign="top" style="width:16px;padding:1px 6px 0 0;line-height:0;"><img src="cid:${image.cid}" width="16" height="16" alt="" style="display:block;width:16px;height:16px;border:0;"></td>
            <td valign="top" style="font-family:${FONT};font-size:13px;line-height:18px;color:${color};">${text}</td>
        </tr>
    </table>`;
}

function cover(game, t) {
    const url = coverUrl(game.coverImageId);
    const image = url
        ? html`<img src="${url}" width="${COVER.width}" height="${COVER.height}" alt="${t('cover', game.name)}" style="display:block;width:${COVER.width}px;height:${COVER.height}px;border:0;border-radius:8px;object-fit:cover;background-color:${C.panel2};color:${C.muted};font-family:${FONT};font-size:12px;">`
        : html`<table class="noimg" role="presentation" width="${COVER.width}" cellpadding="0" cellspacing="0" border="0" bgcolor="${C.noimg}" style="width:${COVER.width}px;border-collapse:separate;background-color:${C.noimg};border-radius:8px;">
            <tr><td height="${COVER.height}" align="center" valign="middle" style="height:${COVER.height}px;font-family:${FONT};font-size:13px;color:${C.noimgText};">
                <img src="cid:${ASSETS.noCover.cid}" width="48" height="48" alt="" style="display:block;margin:0 auto 6px;width:48px;height:48px;border:0;">${t('noImage')}
            </td></tr>
        </table>`;
    return game.url ? html`<a href="${game.url}" target="_blank" style="display:block;text-decoration:none;">${image}</a>` : image;
}

function gameCard(game, t) {
    const title = game.url
        ? html`<a href="${game.url}" target="_blank" style="color:${C.text};text-decoration:none;">${game.name}</a>`
        : game.name;
    return html`<tr><td style="padding:0 0 12px;">
        <table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" bgcolor="${C.panel}" style="width:100%;border-collapse:separate;background-color:${C.panel};border:1px solid ${C.line};border-radius:10px;">
            <tr>
                <td class="cover" width="${COVER.width}" valign="top" style="width:${COVER.width}px;padding:12px;">${cover(game, t)}</td>
                <td valign="top" style="padding:14px 14px 12px 4px;">
                    <h2 style="margin:0;font-family:${FONT};font-size:17px;line-height:22px;font-weight:600;color:${C.text};">${title}</h2>
                    ${iconLine(ASSETS.platforms, game.platforms.join(' / ') || t('platformsTba'), C.muted, 6)}
                </td>
            </tr>
        </table>
    </td></tr>`;
}

function button(href, label) {
    return html`<!--[if mso]>
        <v:roundrect xmlns:v="urn:schemas-microsoft-com:vml" xmlns:w="urn:schemas-microsoft-com:office:word" href="${href}" style="height:42px;v-text-anchor:middle;width:240px;" arcsize="19%" stroke="f" fillcolor="${C.accent}">
            <w:anchorlock/>
            <center style="color:#ffffff;font-family:'Segoe UI',Arial,sans-serif;font-size:15px;font-weight:bold;">${label}</center>
        </v:roundrect>
        <![endif]--><!--[if !mso]><!-- --><a href="${href}" target="_blank" style="display:inline-block;background-color:${C.accent};color:#ffffff;font-family:${FONT};font-size:15px;font-weight:600;line-height:42px;width:240px;text-align:center;text-decoration:none;border-radius:8px;-webkit-text-size-adjust:none;">${label}</a><!--<![endif]-->`;
}

// The release day is only in the headline; each card shows cover, title and platforms
export function renderReleaseMail({ games, day, baseUrl, unsubscribeUrl = null, locale = 'en' }) {
    const t = translator(locale);
    const date = formatDay(day, locale);
    const headline = t(games.length === 1 ? 'mailUpcomingOne' : 'mailUpcomingMany');
    const preheader = games.length === 1 ? t('mailPreheaderOne', games[0].name, date) : t('mailPreheaderMany', games.length, date);
    const site = html`<a href="${baseUrl}" target="_blank" style="color:${C.when};text-decoration:underline;">${new URL(baseUrl).host}</a>`;
    const [whyBefore, whyAfter] = t('mailWhy').split('{site}');
    const remindersUrl = `${baseUrl}/reminders`;
    const usesNoCover = games.some(game => !coverUrl(game.coverImageId));

    const body = html`<!DOCTYPE html>
<html lang="${t.locale}" xmlns="http://www.w3.org/1999/xhtml" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="X-UA-Compatible" content="IE=edge">
<meta name="x-apple-disable-message-reformatting">
<meta name="format-detection" content="telephone=no, date=no, address=no, email=no">
<meta name="color-scheme" content="dark">
<meta name="supported-color-schemes" content="dark">
<title>${headline}</title>
<!--[if mso]><noscript><xml><o:OfficeDocumentSettings><o:PixelsPerInch>96</o:PixelsPerInch></o:OfficeDocumentSettings></xml></noscript>
<style>body, table, td, h1, h2, p, a { font-family: 'Segoe UI', Arial, sans-serif !important; }</style><![endif]-->
<style>
:root { color-scheme: dark; supported-color-schemes: dark; }
body { margin: 0; padding: 0; width: 100%; background-color: ${C.bg}; }
@media (max-width: 480px) {
    .cover { width: 96px !important; padding: 10px !important; }
    .cover a > img, .cover > img { width: 96px !important; height: 136px !important; }
    .noimg { width: 96px !important; }
    .noimg td { height: 136px !important; }
}
</style>
</head>
<body bgcolor="${C.bg}" style="margin:0;padding:0;width:100%;background-color:${C.bg};color:${C.text};-webkit-text-size-adjust:100%;-ms-text-size-adjust:100%;">
<div style="display:none;font-size:1px;line-height:1px;max-height:0;max-width:0;opacity:0;overflow:hidden;mso-hide:all;color:${C.bg};">${preheader}${raw('&#847;&zwnj;&nbsp;'.repeat(60))}</div>
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" bgcolor="${C.bg}" style="width:100%;border-collapse:collapse;background-color:${C.bg};">
    <tr><td align="center" style="padding:28px 12px 32px;">
        <!--[if mso]><table role="presentation" width="560" align="center" cellpadding="0" cellspacing="0" border="0"><tr><td><![endif]-->
        <table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="width:100%;max-width:560px;border-collapse:collapse;">
            <tr><td style="padding:0 0 4px;">
                <table role="presentation" cellpadding="0" cellspacing="0" border="0" style="border-collapse:collapse;">
                    <tr>
                        <td width="32" valign="middle" style="width:32px;padding:0 10px 0 0;line-height:0;"><img src="cid:${ASSETS.logo.cid}" width="32" height="32" alt="gamereleases" style="display:block;width:32px;height:32px;border:0;border-radius:7px;"></td>
                        <td valign="middle"><h1 style="margin:0;font-family:${FONT};font-size:24px;line-height:32px;font-weight:700;letter-spacing:-0.02em;color:${C.text};">${headline}</h1></td>
                    </tr>
                </table>
            </td></tr>
            <tr><td style="padding:0 0 18px;font-family:${FONT};font-size:15px;line-height:21px;color:${C.muted};">${t('mailReleasingTomorrow')} <strong style="color:${C.text};">${date}</strong></td></tr>
            ${games.map(game => gameCard(game, t))}
            <tr><td align="center" style="padding:12px 0 24px;">${button(remindersUrl, t('mailManage'))}</td></tr>
            <tr><td align="center" style="border-top:1px solid ${C.line};padding:16px 8px 0;font-family:${FONT};font-size:12px;line-height:18px;color:${C.muted};">
                ${whyBefore}${site}${whyAfter}
                ${unsubscribeUrl ? html`<br><br><a href="${unsubscribeUrl}" target="_blank" style="color:${C.when};text-decoration:underline;">${t('unsubscribe')}</a>` : ''}
            </td></tr>
        </table>
        <!--[if mso]></td></tr></table><![endif]-->
    </td></tr>
</table>
</body>
</html>`;

    const attachments = [ASSETS.logo, ASSETS.platforms, ...(usesNoCover ? [ASSETS.noCover] : [])]
        .map(attachment => ({ ...attachment }));
    return { html: toString(body), attachments };
}
