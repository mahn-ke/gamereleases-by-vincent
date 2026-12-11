// Renders sample "releasing tomorrow" mails for visual checks.
//
//   node scripts/mail-preview.js [outDir] [--smtp host:port]
//
// Writes per sample: <name>.html (CID images swapped for data: URIs so a browser can
// open it), <name>.no-style.html (all <style> blocks removed, approximating clients
// that drop head styles, e.g. some Gmail apps), and <name>.txt. With --smtp the mails
// are also sent, unauthenticated and unencrypted, to that SMTP server (e.g. Mailpit).
// Sample data is made up; covers are real IGDB images so the layout is realistic.
import { mkdirSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import nodemailer from 'nodemailer';
import { composeMail } from '../src/notify.js';

const args = process.argv.slice(2);
const smtpIndex = args.indexOf('--smtp');
const smtp = smtpIndex >= 0 ? args.splice(smtpIndex, 2)[1] : null;
const outDir = resolve(args[0] || 'mail-preview');
const baseUrl = 'https://gamereleases.example.test';
const day = '2026-11-14';

const samples = {
    single: [
        { id: 1, name: 'Starfall Saga', url: 'https://www.igdb.com/games/starfall-saga', platforms: ['PC', 'PlayStation 5', 'Xbox Series X'], coverImageId: 'co1wyy' },
    ],
    multiple: [
        { id: 2, name: 'Harbor Lights', url: 'https://www.igdb.com/games/harbor-lights', platforms: ['Switch'], coverImageId: 'co2lbd' },
        { id: 3, name: 'Chronicles of the Very Long Title: Definitive Anniversary Edition', url: 'https://www.igdb.com/games/chronicles', platforms: ['PC', 'PlayStation 5', 'Xbox Series X', 'Switch 2', 'Mac'], coverImageId: 'co670h' },
        { id: 4, name: 'Unboxed Indie <Demo> & Friends', url: null, platforms: [], coverImageId: null },
    ],
};

mkdirSync(outDir, { recursive: true });
const transport = smtp ? nodemailer.createTransport({ host: smtp.split(':')[0], port: Number(smtp.split(':')[1] || 25), secure: false, ignoreTLS: true }) : null;

for (const [name, games] of Object.entries(samples)) {
    const mail = composeMail({ recipient: { games }, day, baseUrl });
    let html = mail.html;
    for (const attachment of mail.attachments) {
        html = html.replaceAll(`cid:${attachment.cid}`, `data:${attachment.contentType};base64,${attachment.content.toString('base64')}`);
    }
    writeFileSync(`${outDir}/${name}.html`, html);
    writeFileSync(`${outDir}/${name}.no-style.html`, html.replace(/<style[\s\S]*?<\/style>/g, ''));
    writeFileSync(`${outDir}/${name}.txt`, `Subject: ${mail.subject}\n\n${mail.text}\n`);
    if (transport) {
        await transport.sendMail({ from: 'gamereleases <releases@example.test>', to: `${name}@example.test`, ...mail });
    }
    console.log(`${name}: ${outDir}/${name}.html${transport ? ` (sent via ${smtp})` : ''}`);
}
