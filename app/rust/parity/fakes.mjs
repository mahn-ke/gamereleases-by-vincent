// Fake upstreams on 127.0.0.1: Twitch token + IGDB (/oauth2/token, /v4/*), an OIDC provider
// (/realms/test/*), YouTube thumbnails (/vi/*) on one HTTP server, plus an SMTP sink.
import http from 'node:http';
import net from 'node:net';
import { createHash, createSign, generateKeyPairSync } from 'node:crypto';
import { ALL_GAMES, GAME_VIDEOS, IGDB_EVENTS, NOW, OIDC_USERS, gameDetailsRaw, popularityOf } from './catalog.mjs';

export const CLIENT = { twitchId: 'twitch-client', twitchSecret: 'twitch-secret', oidcId: 'gamereleases-test', oidcSecret: 'oidc-secret' };
const PAGE = 500;
const b64u = value => Buffer.from(value).toString('base64url');
const { privateKey, publicKey } = generateKeyPairSync('rsa', { modulusLength: 2048 });
const jwk = { ...publicKey.export({ format: 'jwk' }), kid: 'k1', alg: 'RS256', use: 'sig' };

function jwt(claims) {
    const input = `${b64u(JSON.stringify({ alg: 'RS256', typ: 'JWT', kid: 'k1' }))}.${b64u(JSON.stringify(claims))}`;
    // Neither implementation verifies the signature; a fixed one keeps recorded tokens reproducible
    return process.env.PARITY_FIXED_SIGNATURE ? `${input}.signature` : `${input}.${createSign('RSA-SHA256').update(input).sign(privateKey).toString('base64url')}`;
}

const readBody = req => new Promise(resolve => {
    const chunks = [];
    req.on('data', c => chunks.push(c));
    req.on('end', () => resolve(Buffer.concat(chunks).toString('utf8')));
});

const json = (res, status, value) => {
    res.writeHead(status, { 'content-type': 'application/json' });
    res.end(JSON.stringify(value));
};

function page(items, body) {
    const limit = Number(/limit (\d+);/.exec(body)?.[1] ?? 10);
    const offset = Number(/offset (\d+);/.exec(body)?.[1] ?? 0);
    return items.slice(offset, offset + limit);
}

function idList(body) {
    const many = /where id = \(([\d,]+)\)/.exec(body);
    if (many) return many[1].split(',').map(Number);
    const one = /where id = (\d+);/.exec(body);
    return one ? [Number(one[1])] : null;
}

export async function startFakes() {
    const state = { log: [], mails: [], codes: new Map(), codeCount: 0, held: [], hold: false, nextUser: 'alice', silentError: null, deny: false, failSearch: true };
    let base = '';
    const issuer = () => `${base}/realms/test`;

    function igdb(endpoint, body) {
        const games = [...ALL_GAMES.values()].sort((a, b) => a.id - b.id);
        if (endpoint === 'games/count' || endpoint === 'games') {
            const window = /where release_dates\.date >= (\d+) & release_dates\.date < (\d+);/.exec(body);
            if (window) {
                const [from, to] = [Number(window[1]), Number(window[2])];
                const hits = games.filter(g => g.release_dates.some(r => r.date >= from && r.date < to));
                return endpoint === 'games/count' ? { count: hits.length } : page(hits, body);
            }
            const search = /search "([^"]*)";/.exec(body);
            if (search) {
                if (search[1].includes('broken')) return 500;
                const q = search[1].toLowerCase();
                return games.filter(g => g.name.toLowerCase().includes(q)).slice(0, 40);
            }
            const ids = idList(body) ?? [];
            if (body.startsWith('fields summary')) {
                const details = gameDetailsRaw(ids[0]);
                if (details === 'fail') return 500;
                return details === 'none' || !ALL_GAMES.has(ids[0]) ? [] : [details];
            }
            return ids.map(id => ALL_GAMES.get(id)).filter(Boolean);
        }
        if (endpoint === 'events') {
            const ids = idList(body);
            if (ids) return IGDB_EVENTS.filter(e => ids.includes(e.id));
            const since = Number(/where start_time >= (-?\d+) \| start_time = null;/.exec(body)?.[1] ?? 0);
            return page(IGDB_EVENTS.filter(e => e.start_time == null || e.start_time >= since).sort((a, b) => a.id - b.id), body);
        }
        if (endpoint === 'game_videos') return (idList(body) ?? []).map(id => GAME_VIDEOS.get(id)).filter(Boolean);
        if (endpoint === 'popularity_primitives') {
            const ids = /where game_id = \(([\d,]+)\)/.exec(body)[1].split(',').map(Number);
            const rows = [];
            for (const id of ids) {
                const score = popularityOf(id);
                if (score) score.forEach((value, i) => rows.push({ id: id * 10 + i, game_id: id, popularity_type: i + 1, value }));
            }
            return page(rows.sort((a, b) => a.id - b.id), body);
        }
        return 404;
    }

    async function handle(req, res) {
        const url = new URL(req.url, base);
        const body = req.method === 'POST' ? await readBody(req) : '';
        const entry = { method: req.method, path: url.pathname, query: url.search, body };
        state.log.push(entry);
        if (url.pathname === '/oauth2/token') {
            entry.query = url.search.replace(/client_secret=[^&]*/, 'client_secret=<set>');
            if (url.searchParams.get('client_id') !== CLIENT.twitchId || url.searchParams.get('client_secret') !== CLIENT.twitchSecret) return json(res, 400, {});
            return json(res, 200, { access_token: 'twitch-token', expires_in: 5000000, token_type: 'bearer' });
        }
        if (url.pathname.startsWith('/v4/')) {
            entry.auth = req.headers['client-id'] === CLIENT.twitchId && req.headers.authorization === 'Bearer twitch-token';
            if (!entry.auth) return json(res, 401, { message: 'unauthorized' });
            const endpoint = url.pathname.slice(4);
            if (endpoint === 'popularity_primitives' && state.hold) {
                state.held.push(res);
                return;
            }
            const result = igdb(endpoint, body);
            if (typeof result === 'number') {
                res.writeHead(result, { 'content-type': 'text/plain' });
                return res.end('upstream failure');
            }
            return json(res, 200, result);
        }
        if (url.pathname.startsWith('/vi/')) {
            const id = url.pathname.split('/')[2];
            if (id.startsWith('missing')) {
                res.writeHead(404);
                return res.end();
            }
            res.writeHead(200, { 'content-type': 'image/jpeg' });
            return res.end(Buffer.from(`\xff\xd8\xff\xe0JFIF-${id}`, 'latin1'));
        }
        if (url.pathname === '/realms/test/.well-known/openid-configuration') {
            return json(res, 200, {
                issuer: issuer(), authorization_endpoint: `${issuer()}/protocol/openid-connect/auth`, token_endpoint: `${issuer()}/protocol/openid-connect/token`,
                jwks_uri: `${issuer()}/protocol/openid-connect/certs`, response_types_supported: ['code'], subject_types_supported: ['public'],
                id_token_signing_alg_values_supported: ['RS256'], code_challenge_methods_supported: ['S256'], authorization_response_iss_parameter_supported: true,
                token_endpoint_auth_methods_supported: ['client_secret_post', 'client_secret_basic'],
            });
        }
        if (url.pathname === '/realms/test/protocol/openid-connect/certs') return json(res, 200, { keys: [jwk] });
        if (url.pathname === '/realms/test/protocol/openid-connect/auth') {
            const p = url.searchParams;
            entry.query = [...p.keys()].join(',');
            entry.params = { client_id: p.get('client_id'), redirect_uri: p.get('redirect_uri'), response_type: p.get('response_type'), scope: p.get('scope'), code_challenge_method: p.get('code_challenge_method'), prompt: p.get('prompt') };
            const back = new URL(p.get('redirect_uri'));
            back.searchParams.set('state', p.get('state'));
            if (state.deny) {
                back.searchParams.set('error', 'access_denied');
                back.searchParams.set('error_description', 'Nope');
            } else if (p.get('prompt') === 'none' && state.silentError) {
                back.searchParams.set('error', state.silentError);
            } else {
                const code = `code-${++state.codeCount}`;
                state.codes.set(code, { user: state.nextUser, challenge: p.get('code_challenge'), redirect: p.get('redirect_uri') });
                back.searchParams.set('code', code);
            }
            back.searchParams.set('iss', issuer());
            res.writeHead(302, { location: back.href });
            return res.end();
        }
        if (url.pathname === '/realms/test/protocol/openid-connect/token') {
            const form = new URLSearchParams(body);
            entry.body = [...form.keys()].sort().join(',');
            let [id, secret] = [form.get('client_id'), form.get('client_secret')];
            if (req.headers.authorization?.startsWith('Basic ')) {
                [id, secret] = Buffer.from(req.headers.authorization.slice(6), 'base64').toString().split(':').map(decodeURIComponent);
            }
            const grant = state.codes.get(form.get('code'));
            state.codes.delete(form.get('code'));
            const verifier = form.get('code_verifier') ?? '';
            const ok = id === CLIENT.oidcId && secret === CLIENT.oidcSecret && form.get('grant_type') === 'authorization_code' && grant
                && grant.redirect === form.get('redirect_uri') && createHash('sha256').update(verifier).digest('base64url') === grant.challenge;
            entry.ok = Boolean(ok);
            if (!ok) return json(res, 400, { error: 'invalid_grant', error_description: 'Code not valid' });
            const user = OIDC_USERS[grant.user];
            const { admin, ...profile } = user;
            const idToken = jwt({ iss: issuer(), aud: CLIENT.oidcId, azp: CLIENT.oidcId, iat: NOW, exp: NOW + 300, auth_time: NOW, ...profile });
            const access = jwt({ iss: issuer(), sub: user.sub, aud: 'account', azp: CLIENT.oidcId, iat: NOW, exp: NOW + 280, typ: 'Bearer',
                resource_access: admin ? { 'realm-management': { roles: ['view-users', 'manage-realm'] } } : { account: { roles: ['view-profile'] } } });
            return json(res, 200, { access_token: access, id_token: idToken, token_type: 'Bearer', expires_in: 280, scope: 'openid profile email' });
        }
        res.writeHead(404);
        res.end();
    }

    const server = http.createServer((req, res) => { handle(req, res).catch(error => { res.writeHead(500); res.end(String(error)); }); });
    // --record pins the port: it is part of recorded URLs and tokens (tests/golden.rs uses the same)
    await new Promise(resolve => server.listen(Number(process.env.PARITY_FAKES_PORT ?? 0), '127.0.0.1', resolve));
    base = `http://127.0.0.1:${server.address().port}`;

    const smtp = net.createServer(socket => {
        let buffer = '';
        let data = null;
        let envelope = { from: null, to: [] };
        socket.write('220 sink ESMTP\r\n');
        socket.on('data', chunk => {
            buffer += chunk.toString('latin1');
            for (;;) {
                if (data !== null) {
                    const end = buffer.indexOf('\r\n.\r\n');
                    if (end < 0) return;
                    data += buffer.slice(0, end + 2);
                    buffer = buffer.slice(end + 5);
                    state.mails.push({ ...envelope, raw: Buffer.from(data.replace(/^\.\./gm, '.'), 'latin1') });
                    data = null;
                    envelope = { from: null, to: [] };
                    socket.write('250 queued\r\n');
                    continue;
                }
                const line = buffer.indexOf('\r\n');
                if (line < 0) return;
                const command = buffer.slice(0, line);
                buffer = buffer.slice(line + 2);
                const verb = command.slice(0, 4).toUpperCase();
                if (verb === 'EHLO') socket.write('250-sink\r\n250-8BITMIME\r\n250 SMTPUTF8\r\n');
                else if (verb === 'HELO') socket.write('250 sink\r\n');
                else if (verb === 'MAIL') { envelope.from = /<([^>]*)>/.exec(command)?.[1]; socket.write('250 ok\r\n'); }
                else if (verb === 'RCPT') { envelope.to.push(/<([^>]*)>/.exec(command)?.[1]); socket.write('250 ok\r\n'); }
                else if (verb === 'DATA') { data = ''; socket.write('354 go ahead\r\n'); }
                else if (verb === 'QUIT') { socket.end('221 bye\r\n'); return; }
                else socket.write('250 ok\r\n');
            }
        });
        socket.on('error', () => {});
    });
    await new Promise(resolve => smtp.listen(0, '127.0.0.1', resolve));

    return {
        state,
        base,
        issuer: issuer(),
        smtpPort: smtp.address().port,
        reset() {
            Object.assign(state, { log: [], mails: [], codes: new Map(), codeCount: 0, hold: false, nextUser: 'alice', silentError: null, deny: false });
            this.release();
        },
        release() {
            for (const res of state.held.splice(0)) { try { res.writeHead(500); res.end('released'); } catch { /* client gone */ } }
        },
        close: () => Promise.all([new Promise(r => server.close(r)), new Promise(r => smtp.close(r))]).then(() => server.closeAllConnections?.()),
    };
}
