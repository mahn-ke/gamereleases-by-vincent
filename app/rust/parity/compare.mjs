// Normalising and comparing responses, database dumps, upstream request logs and mails.
import { createHash } from 'node:crypto';
import { DatabaseSync } from 'node:sqlite';

export const sha256 = data => createHash('sha256').update(data).digest('hex');

// Random 24-byte tokens (sessions, ICS tokens, salts) are 32 base64url characters
const TOKEN = /(?<=^|[^A-Za-z0-9_-]|%2F|%3D)[A-Za-z0-9_-]{32}(?![A-Za-z0-9_-])/g;
// OIDC state and PKCE verifiers are 43 characters
const STATE = /(?<![A-Za-z0-9_-])[A-Za-z0-9_-]{43}(?![A-Za-z0-9_-])/g;
const UUID = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g;

// Replaces tokens that are not part of the fixture with <tok1>, <tok2>, ... in order of appearance
export function tokenNormalizer(known) {
    const seen = new Map();
    const tokens = text => text.replace(TOKEN, token => {
        if (known.has(token) || /^[a-z]+$/i.test(token) || /^\d+$/.test(token)) return token;
        if (!seen.has(token)) seen.set(token, `<tok${seen.size + 1}>`);
        return seen.get(token);
    });
    // Recorded requests only get the token placeholders (state=bogus must stay as sent)
    const normalize = text => tokens(text)
        .replace(/([?&](?:amp;)?(?:state|code_challenge)=|%3Fstate%3D|%26state%3D)[A-Za-z0-9_-]+/g, '$1<random>')
        .replace(UUID, '<uuid>')
        .replace(/<dt>Uptime<\/dt><dd>[^<]*<\/dd>/g, '<dt>Uptime</dt><dd><uptime></dd>')
        .replace(/"uptimeSeconds":\d+/g, '"uptimeSeconds":<uptime>');
    return Object.assign(normalize, { tokens });
}

const HEADERS = ['content-type', 'cache-control', 'location', 'content-security-policy', 'x-content-type-options', 'referrer-policy', 'vary', 'etag', 'content-length', 'allow', 'content-disposition'];
const isText = type => /^(text\/|application\/(json|javascript))|svg/.test(type ?? '');

// One comparable record per response
export function record(name, response, buffer, normalize, { compareBody = true, isStatic = false } = {}) {
    const headers = {};
    for (const key of HEADERS) {
        const value = response.headers.get(key);
        if (value != null) headers[key] = value;
    }
    if (isStatic) delete headers.etag;
    const cookies = response.headers.getSetCookie();
    if (cookies.length) headers['set-cookie'] = cookies.join('\n');
    let body = isText(headers['content-type']) ? buffer.toString('utf8') : (buffer.length ? `<${buffer.length} bytes sha256 ${sha256(buffer)}>` : '');
    const before = body;
    body = normalize(body);
    for (const key of ['location', 'set-cookie']) if (headers[key]) headers[key] = normalize(headers[key]);
    if (headers.etag && body !== before) headers.etag = '<etag of normalized body>';
    if (!compareBody) body = '<not compared>';
    return { name, status: response.status, headers, body };
}

function excerpt(a, b) {
    let i = 0;
    while (i < a.length && a[i] === b[i]) i++;
    const from = Math.max(0, i - 120);
    const cut = s => JSON.stringify(s.slice(from, i + 200));
    return `    at char ${i}\n    - ${cut(a)}\n    + ${cut(b)}`;
}

// Returns null when equal, else a short description
export function diffRecords(a, b) {
    const out = [];
    if (a.name !== b.name) return `scenario order differs: ${a.name} vs ${b.name}`;
    if (a.status !== b.status) out.push(`  status ${a.status} != ${b.status}`);
    for (const key of new Set([...Object.keys(a.headers), ...Object.keys(b.headers)])) {
        if (a.headers[key] !== b.headers[key]) out.push(`  header ${key}: ${JSON.stringify(a.headers[key])} != ${JSON.stringify(b.headers[key])}`);
    }
    if (a.body !== b.body) out.push(`  body differs (${a.body.length} vs ${b.body.length} chars)\n${excerpt(a.body, b.body)}`);
    return out.length ? out.join('\n') : null;
}

export function diffValues(label, a, b) {
    const left = JSON.stringify(a, null, 1);
    const right = JSON.stringify(b, null, 1);
    return left === right ? null : `${label}\n${excerpt(left, right)}`;
}

// Every table, rows sorted, random tokens and job uuids normalised
export function dumpDatabase(file, known) {
    const db = new DatabaseSync(file, { readOnly: true });
    try {
        const norm = value => typeof value === 'string'
            ? value.replace(TOKEN, t => (known.has(t) || /^[a-z]+$/i.test(t) ? t : '<random>')).replace(STATE, '<state>').replace(UUID, '<uuid>')
            : typeof value === 'bigint' ? Number(value) : value;
        const dump = {};
        const tables = db.prepare("select name from sqlite_master where type = 'table' order by name").all().map(r => r.name);
        for (const table of tables) {
            const columns = db.prepare(`pragma table_info(${table})`).all().map(c => `${c.name} ${c.type} ${c.notnull} ${c.dflt_value} ${c.pk}`);
            const rows = db.prepare(`select * from ${table}`).all().map(row => JSON.stringify(Object.values(row).map(norm))).sort();
            dump[table] = { columns, rows };
        }
        dump.indexes = db.prepare("select name, tbl_name from sqlite_master where type = 'index' order by name").all().map(r => `${r.name} on ${r.tbl_name}`);
        return dump;
    } finally {
        db.close();
    }
}

// Upstream calls: IGDB/discovery as a set (background jobs run concurrently), popularity as the union
// of requested ids, interactive calls (OIDC login, YouTube) in order
export function summarizeLog(log) {
    const background = new Set();
    const popularity = new Set();
    const ordered = [];
    for (const entry of log) {
        if (entry.path === '/v4/popularity_primitives') {
            for (const id of /where game_id = \(([\d,]+)\)/.exec(entry.body)?.[1].split(',') ?? []) popularity.add(Number(id));
        } else if (entry.path.startsWith('/v4/') || entry.path === '/oauth2/token' || entry.path.endsWith('openid-configuration')) {
            background.add(JSON.stringify(entry));
        } else {
            ordered.push(entry);
        }
    }
    return { background: [...background].sort(), popularityIds: [...popularity].sort((a, b) => a - b), interactive: ordered };
}

// MIME ----------------------------------------------------------------------------------------

function decodeWords(value) {
    return value.replace(/\?=\s+=\?/g, '?==?').replace(/=\?([^?]+)\?([bq])\?([^?]*)\?=/gi, (all, charset, enc, text) => {
        const bytes = enc.toLowerCase() === 'b' ? Buffer.from(text, 'base64')
            : Buffer.from(text.replace(/_/g, ' ').replace(/=([0-9a-f]{2})/gi, (m, h) => String.fromCharCode(parseInt(h, 16))), 'latin1');
        return bytes.toString(/utf-?8/i.test(charset) ? 'utf8' : 'latin1');
    });
}

function parseHeaders(text) {
    const headers = {};
    for (const line of text.replace(/\r\n[ \t]+/g, ' ').split('\r\n')) {
        const i = line.indexOf(':');
        if (i > 0) headers[line.slice(0, i).trim().toLowerCase()] = line.slice(i + 1).trim();
    }
    return headers;
}

const param = (header, name) => new RegExp(`${name}\\*?=(?:"([^"]*)"|([^;\\s]+))`, 'i').exec(header ?? '')?.slice(1).find(v => v != null) ?? null;

function parsePart(raw, leaves) {
    const split = raw.indexOf('\r\n\r\n');
    const headers = parseHeaders(split < 0 ? raw : raw.slice(0, split));
    const body = split < 0 ? '' : raw.slice(split + 4);
    const type = (headers['content-type'] ?? 'text/plain').split(';')[0].trim().toLowerCase();
    if (type.startsWith('multipart/')) {
        const boundary = param(headers['content-type'], 'boundary');
        const parts = body.split(`--${boundary}`).slice(1);
        for (const part of parts) {
            if (part.startsWith('--')) break;
            parsePart(part.replace(/^\r\n/, '').replace(/\r\n$/, ''), leaves);
        }
        return headers;
    }
    const encoding = (headers['content-transfer-encoding'] ?? '7bit').toLowerCase();
    let bytes = encoding === 'base64' ? Buffer.from(body.replace(/\s+/g, ''), 'base64')
        : encoding === 'quoted-printable' ? Buffer.from(body.replace(/=\r\n/g, '').replace(/=([0-9A-F]{2})/gi, (m, h) => String.fromCharCode(parseInt(h, 16))), 'latin1')
        : Buffer.from(body, 'latin1');
    const leaf = { type, cid: headers['content-id']?.replace(/[<>]/g, '') ?? null, disposition: (headers['content-disposition'] ?? '').split(';')[0].trim() || null,
        filename: param(headers['content-disposition'], 'filename') ?? param(headers['content-type'], 'name') };
    if (type.startsWith('text/')) leaf.text = bytes.toString('utf8').replace(/\r\n/g, '\n').replace(/\n+$/, '');
    else leaf.sha256 = sha256(bytes);
    leaves.push(leaf);
    return headers;
}

const addresses = value => (value ?? '').match(/[^\s<>",]+@[^\s<>",]+/g) ?? [];

export function parseMail({ raw, from, to }, normalize) {
    const leaves = [];
    const headers = parsePart(raw.toString('latin1'), leaves);
    return {
        envelope: { from, to },
        subject: decodeWords(headers.subject ?? ''),
        fromName: decodeWords(headers.from ?? '').replace(/<[^>]*>|"/g, '').trim(),
        fromAddresses: addresses(headers.from), to: addresses(headers.to),
        listUnsubscribe: headers['list-unsubscribe'] ?? null,
        listUnsubscribePost: headers['list-unsubscribe-post'] ?? null,
        parts: leaves.map(leaf => (leaf.text ? { ...leaf, text: normalize(leaf.text) } : leaf)),
    };
}
