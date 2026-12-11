import { Auth } from './src/auth.js';
import { loadConfig } from './src/config.js';
import { openDatabase } from './src/db.js';
import { IgdbClient } from './src/igdb.js';
import { Notifier, createTransport } from './src/notify.js';
import { createApp } from './src/server.js';
import { Sync } from './src/sync.js';
import { PopScore } from './src/popscore.js';
import { EventSync } from './src/events.js';

const config = loadConfig();
const store = openDatabase(config.dataDir);
const igdb = new IgdbClient(config.igdb);
const auth = new Auth({ config, store });
const popscore = new PopScore({ store, igdb, timeZone: config.timeZone });
const sync = new Sync({ store, igdb, config, popscore });
const events = new EventSync({ store, igdb, popscore });
const notifier = new Notifier({ store, transport: createTransport(config.smtp), sync, config });

// Users who signed in before a pair was configured get it here; everyone else on their first login
store.applyDefaultFollows(config.defaultFollows);

if (!auth.configured) console.warn('SSO is not configured (OAUTH_URL / OAUTH_CLIENT_ID / OAUTH_CLIENT_SECRET); login is disabled');
else auth.provider().catch(error => console.warn('SSO discovery failed; retrying on next login:', error.message));

const server = createApp({ config, store, igdb, auth, popscore, sync, events }).listen(config.port, () => {
    console.log(`Listening on :${config.port} as ${config.baseUrl}`);
});
sync.start();
popscore.start();
events.start();
notifier.start();

async function shutdown() {
    sync.stop();
    events.stop();
    notifier.stop();
    const closed = new Promise((resolve, reject) => server.close(error => error ? reject(error) : resolve()));
    await popscore.stop();
    await Promise.all([closed, sync.running, events.running]);
    store.close();
}
process.on('SIGTERM', shutdown);
process.on('SIGINT', shutdown);
