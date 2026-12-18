# gamereleases.by.vincent.mahn.ke

A game release calendar at [gamereleases.by.vincent.mahn.ke](https://gamereleases.by.vincent.mahn.ke), laid out like releases.com:
covers, platforms, trailers and a reminder bell per game.

- **Browse** upcoming releases by day (`/`), the most anticipated ones (`/hot`), showcase events like The Game Awards (`/events`), or search all of IGDB (`/search`). Filter by platform. Covers carry a hotness badge from IGDB's hype count (follows), coloured like loot rarity and with a five-bar meter: **On the radar** (5–14, grey), **Anticipated** (15–39, green), **Hyped** (40–99, blue), **Big hype** (100–249, purple) and **Most wanted** (250+, gold); the two hottest also ring the cover. Month calendars and the phone agenda show the same colour and bars as a small chip before a game's bell, after any friends' avatars.
- **Remind**: log in with the SSO account (sso.by.vincent.mahn.ke) and click a game's bell. Pages that need an account (`/people`, following) redirect straight to the SSO login and return afterwards. Next to the bell, the avatars of people you follow who also track the game. Your reminders, mail settings and calendar feed live on your profile; the old `/reminders` address redirects there.
- **Email**: at 00:00 Europe/Berlin on the day before a tracked game releases, one mail per user goes to the address on their SSO account. Each game and day is mailed once; runs missed during downtime are caught up the same day. Users can switch these mails off on their profile (saved without a page reload, retried after 1, 2 and 5 seconds before reporting an error), or with the mail's **Unsubscribe** link: it opens a page with an Unsubscribe button that needs no login. Its token is an HMAC of the recipient's address with a per-installation salt (generated once and kept in the database), so it is deterministic and never expires; it stops working once the account's address changes. Mails also carry `List-Unsubscribe` and one-click `List-Unsubscribe-Post` headers (RFC 8058).
- **Changing the email**: the address belongs to the SSO account, so the profile's **Change email** links to the Keycloak account console; admins viewing someone else's profile get an **[ADMIN]** version of the panel linking to that user in Keycloak's admin console. Keycloak doesn't notify apps about profile changes, so the app pulls them: on every login, and silently via `/auth/refresh` (an OIDC request with `prompt=none` that returns immediately while the SSO session is active). The account console's "Back to …" link and the profile's "click here" refresh link both go through it.
- **Calendar feed**: your profile shows a personal `https://gamereleases.by.vincent.mahn.ke/<username>/<secret>.ics` subscription. It needs no login, tells clients to refresh every 6 hours, and can be regenerated at any time (after a confirmation that explains every subscribed calendar, Google Calendar included, must switch to the new URL), which immediately disables the old address.

## Events

`/events` lists the big showcases among IGDB [events](https://api-docs.igdb.com/#event) oldest first, grouped by month: by default current and upcoming ones plus the past 7 days, with a **Show older events** button for the rest of the last 400 days. Each row shows the event's time and a **Live now** or countdown badge ("Tomorrow", "In 5 days"). Shown are Summer Game Fest, The Game Awards, Nintendo Directs (and other "Direct"s), Xbox and PlayStation events (including State of Play), PC Gaming Show and gamescom Opening Night Live (`is_showcase` in `app/rust/src/events.rs`). Summer Game Fest partner showcases, fan "Modding Directs" and other events are not synced. An event page shows its date and time in Europe/Berlin ("Fri, Dec 11 2026: 1:30 – 5:30") and its games in airing order, like Hot, with the trailer shown at the event behind the play button.

IGDB's game list per event is unordered. The order comes from, in priority:
1. a hand-curated airing order in `app/rust/src/events.rs` (`TGA_2026`), matched by game name (case, punctuation and roman numerals are ignored; aliases cover renames). The Game Awards 2026 is curated from Worthplaying's roundup, cross-checked against the presenters' order of appearance on Wikipedia;
2. the order IGDB editors attached the event's trailers (game video IDs ascend as they are added, which during a live show follows the broadcast);
3. the remaining games as IGDB lists them.

Events sync every 6 hours. While an event is live (between IGDB's start and end time), it is refreshed every minute: one request for the event, plus one each for its trailers and newly added games, far below IGDB's 4 requests per second. Events without a start or end time are not polled live. Open event pages reload every minute while live.

## People

Every user has a profile at `/u/<username>` with their avatar (initials of the username), username, followers and the people they follow. Your own profile shows **Tracked by friends** (once you follow someone), one subsection per person you follow with the upcoming games you both track, then **Tracked games**, your upcoming reminders soonest first, and **Released games**, newest first. Someone else's profile shows the upcoming games you both track, then theirs, split the same way. On your own profile, **Subscribe using Google Calendar** subscribes Google Calendar to your calendar feed, **Copy calendar URL** copies the feed address for other calendar apps, and **Generate new calendar URL** replaces it. Your follower count opens the list of your followers; others (except admins) only see the number. `/people` lists everyone with Follow buttons. Profiles are public, including the games someone tracks; following someone, the people list (`/people`) and your own settings need a login, which signed-out visitors are sent to directly.

`DEFAULT_FOLLOWS` (`follower:followee`, comma-separated) makes one user follow another by default; the deployed instance sets `daniel:vimaster`. A pair is applied at startup and after every login as soon as both users exist, so it works whether either has signed in before or not. It is applied once, so unfollowing sticks.

## Game details

Clicking a game's cover (or its name in month view) opens a modal instead of IGDB; Cmd/Ctrl-click still opens IGDB. A spinner covers the cover until the details and all their images have loaded (at most 8 seconds), then the modal opens complete. It shows release date, platforms, the bell, the summary, store / community / other links sorted by domain (`classify_links` in `app/rust/src/feeds.rs`, named buttons rather than brand logos) and a media carousel with trailers first, then screenshots and artworks: ← → keys or buttons step through it and loop at both ends. On desktop the thumbnail strip is inset between round ‹ › buttons, centred on the thumbnails, that scroll it by 80% of its visible width; each only shows while there is more in its direction. On touch screens there are no buttons: the strip is swiped, sized so the last visible thumbnail is cut in half under a fade, and ends with half a thumbnail of empty room, so the fade never covers the last one. Mouse clicks leave no focus ring; keyboard focus shows in the app's own colours instead of the browser's blue. Details come from IGDB on first view and are cached for a day in `game_details`; when IGDB is unreachable the cached state is shown. Trailer previews are proxied through `/yt/<id>.jpg`, and the `youtube-nocookie.com` player only loads after clicking play, so opening a modal sends nothing to Google. The local sample data gives every game a sample trailer (Blender's "Big Buck Bunny") and eight drawn screenshots.

## Card and month views

The Calendar's card view starts at today (or `?from=YYYY-MM-DD`), shows only its title in the top bar (no date, in the month view too), and scrolls endlessly both ways: the next 14 days load as the end of the page comes into view, until the last stored release, and the previous 14 days are loaded right away above today without moving the view, with older ones loading as the top comes into view, back to the first stored release. Without JavaScript, links to the previous and next 14 days take their place.

Profile sections and the discovery pages (Calendar, Hot, event pages) switch between cards and month calendars with the toggle left of a section's count (on Calendar: in the top bar). The choice is saved separately for profiles and for discovery pages: in the account when signed in, otherwise in a cookie; `?layout=grid|month` shows another view once. Month calendars show one month at a time with six Monday-first weeks. The Calendar's own month view grows each day to fit all its games, hottest first (the app's one ranking, below; games announced only for a period: the ten hottest, then "+N more" linking to the rest). The other month calendars keep fixed-height days, so nothing shifts between months; a day holding more than fits shows "+N" and expands over the days below on hover; sections open on the current month (today is highlighted) and run without gaps, empty months included, up to the last month with games (back to the oldest for released games); the ← → arrows next to the month name step one month, stop at that end and swap only that section. Games announced only for a month, quarter or year sit on the first day of their period with a dashed outline (see the legend); games without a date are listed below.

## Languages

The site and mails come in English (US) and German. Signed-in users get the language chosen in their SSO account (Keycloak's account console → language; the `locale` claim of the `profile` scope), read on every login and SSO refresh. Users who never chose one get `DEFAULT_USER_LOCALE` (`de` on the deployed instance, `en` otherwise); signed-out visitors always get English. Mails use the recipient's language. Texts live in `app/rust/src/i18n.rs`.

## Release mails

Mails have a plain-text part and an HTML part in the site's dark theme: an "Upcoming game(s)" headline with the app icon, a card per game with cover, title and platforms (the release day, Europe/Berlin, is in the headline), a "Manage your reminders" button, and a footer with the Unsubscribe link. Icons are inline (CID) PNG attachments, so they show without loading remote content; covers load from IGDB, so clients blocking remote images show the alt text. The HTML is table-based with inline styles, with fallbacks for Outlook desktop (ghost table, VML button).

To check the layout:

```sh
cd app/rust
cargo run --release -- mail-preview /tmp/mail-preview                      # writes sample .html, .no-style.html and .txt files
cargo run --release -- mail-preview /tmp/mail-preview --smtp 127.0.0.1:1125  # also sends them, e.g. to the local Mailpit below
```

Open the `.html` files in Firefox (Thunderbird's engine) and Chrome; `.no-style.html` shows what clients that drop `<style>` blocks display. Mailpit's "HTML Check" tab reports client support (caniemail data) for Outlook, Gmail, Thunderbird and others. Outlook desktop's Word engine and Gmail cannot be rendered in Docker; use that check or a paid preview service (Litmus, Email on Acid) for them.

## Platform filters

Calendar and Hot remember signed-in users' platform choices in SQLite across sessions and devices. Anonymous choices stay in the URL. Shared/bookmarked URLs override the current view without overwriting account preferences; deliberately changing a checkbox saves the new selection. The checkboxes sit behind the arrow of the sidebar's **Calendar** entry, which remembers whether it was open.

By default, every platform is enabled except **iOS, Android, Mac, Linux, browser, Steam VR, Meta Quest 2, Meta Quest 3, PSVR2, Evercade, visionOS, neogeomvs, neogeoaes, ZXS, Oculus Quest, Handheld, and Arduboy**. Newly discovered platforms use that same rule and are persisted when account preferences are next loaded. Existing choices survive platforms disappearing and returning. **All** enables all available platforms, including the default exclusions; unchecking everything shows no games. Search, reminders, emails, and calendar feeds are not platform-filtered.

## Ranking, popularity and refresh administration

Wherever games are ranked rather than listed by date or name, the app uses one order, defined once in `app/rust/src/events.rs` (`HOTNESS_ORDER_SQL` and `by_hotness`) for SQL and Rust alike: **IGDB hypes** (the hotness the badges show) descending, then **popularity** (50% IGDB Want to Play + 50% IGDB Visits, from [IGDB PopScore](https://api-docs.igdb.com/#popscore)) descending, then local reminders, then name and ID. That covers the Calendar's days (within each date-precision group), Hot, month calendar days, profiles within a day, and search results (instead of IGDB's text relevance). Dates stay chronological, including month/quarter/year estimates, and event pages keep their airing order.

Missing metrics contribute zero. A successful zero-valued snapshot is cached, not repeatedly fetched. Missing snapshots are filled asynchronously at startup and after games are cached by sync/search. Full refreshes run daily at **07:00 Europe/Berlin**, including daylight-saving changes. One missed latest scheduled run is caught up at startup. Manual runs never move the next scheduled time.

Users with the **`manage-realm` client role on `realm-management`** in Keycloak get an **Admin** entry in the account menu (between their name and Log out). The admin page shows the IGDB release sync (current phase, games fetched of IGDB's count with a progressbar, last completion and result, next run, last error), the showcase event sync, row counts and uptime, refreshed every 2 seconds while a sync runs and every 15 seconds otherwise. It also holds the popularity refresh widget, which displays the current phase, committed/total games, a progressbar, last successful completion and next scheduled refresh, with Europe/Berlin timestamps. Admins can start a full refresh or cancel the active job. Requests run in batches in the background; the app remains usable and only sorting changes as batches finish. Completed batches survive cancellation/failure; unprocessed games retain their previous scores. Interrupted jobs are marked on restart. Status is persisted in SQLite, and IGDB errors are logged.

Admin roles come from the **access token returned directly by Keycloak during the server-side authorization-code exchange**, at `resource_access["realm-management"].roles`, following Multiworld and Reports. The ID token is validated by the OIDC library; the access token's issuer and subject must match that identity. No custom ID-token mapper or Terraform change is needed. Admin permission is stored in the session only until the access token expires; log in again to renew it. Existing sessions and users without that exact role see no widget and cannot call its start/status/cancel APIs. Ordinary login and reminders remain available after the admin permission expires.

## Data

Release dates, covers and trailers come from [IGDB](https://api-docs.igdb.com). Like on releases.com, releases dated only to a month, quarter or year appear as **tentative dates** after the last day of that period ("Nov 2026" after Nov 30, "Q4 2026" and then "2026" after Dec 31), marked with an "Est." label. Mails and calendar feeds only use exact days; TBD releases are left out. Every 6 hours the app syncs games releasing from 14 days ago to 180 days ahead, plus every tracked game. Release days are the UTC calendar days IGDB publishes.

releases.com is no longer used: it has no API and blocks automated clients with a Cloudflare challenge.

State (users, sessions, follows, platform preferences, reminders, cached games, events and popularity, refresh progress) lives in SQLite at `DATA_DIR` (`/app/data`, the `data` volume, which is backed up). The app uses one process per SQLite data directory; background refresh coordination is process-local.

## Configuration

| Variable | Source |
| --- | --- |
| `OAUTH_URL`, `OAUTH_CLIENT_ID`, `OAUTH_CLIENT_SECRET`, `OAUTH_NAME` | Repository secrets managed by `mahn-ke/repos` (`oauth_clients`) |
| `TWITCH_CLIENT_ID`, `TWITCH_CLIENT_SECRET` | Repository secrets from a [Twitch developer application](https://dev.twitch.tv/console/apps) (client credentials, used for IGDB) |
| `SMTP_HOST`, `SMTP_PORT`, `SMTP_SECURITY` (`starttls`, `force_tls` or `off`), `SMTP_USERNAME`, `SMTP_PASSWORD`, `SMTP_FROM` | Organization secrets |
| `APP_BASE_URL` | Public origin; used for the SSO redirect and feed URLs |
| `DEFAULT_FOLLOWS` | Optional default follows, e.g. `daniel:vimaster` (see People) |
| `DEFAULT_USER_LOCALE` | `en` or `de`, for signed-in users without an SSO language (see Languages) |

Without IGDB credentials the app still serves cached data; without SMTP settings it skips mails. `/healthz` reports which integrations are configured.

## Development

The server is the Rust binary in `app/rust`; `app/public` holds the browser code (`app.js`, `app.css`), which the binary embeds and serves under `/static`.

```sh
cd app/rust
cargo test                                                     # unit, ported scenario and golden tests
DATA_DIR=./data APP_BASE_URL=http://localhost:3000 cargo run --release
cd .. && npm test                                              # browser code (public/app.js), Node only
```

### Local instance with test users

```sh
dev/start.sh
```

This starts a mock SSO and [Mailpit](http://localhost:8125) in Docker and the app on http://localhost:3000. The SSO login page offers two test users, **alice** (admin) and **bob**, without passwords; `DEFAULT_FOLLOWS=alice:bob` and `DEFAULT_USER_LOCALE=de` are set; Alice has English set in her account, Bob none, so he sees German. Release mails go to Mailpit.

Without IGDB credentials it serves offline fixtures from `dev/data/fixtures`: fake games, The Game Awards 2026 in curated order, a showcase that is live right now, and reminders for both users. For real IGDB data in `dev/data/igdb` instead, run `dev/start-with-vault.sh`: it logs the Bitwarden CLI in to Vaultwarden (secrets.by.vincent.mahn.ke) through the browser (SSO, falling back to email and password), asks for the master password to unlock, reads the Twitch client ID and secret from the items `TWITCH_CLIENT_ID` and `TWITCH_CLIENT_SECRET` in the folder `Services/Webservice/GitHub Builds/mahn-ke/gamereleases-by-vincent` and starts the app with them as environment variables only. Exporting `TWITCH_CLIENT_ID` and `TWITCH_CLIENT_SECRET` yourself before `dev/start.sh` works too. `docker compose -f dev/docker-compose.yml down` stops the containers.

The Docker build runs the test suite, so a failing test fails the deployment.

### Server, tests and goldens

The server in `app/rust` replaced the former Node/Express server (`app/main.js`, `app/src`) with the same routes, pages (byte for byte), cookies, sessions, ICS and unsubscribe tokens, environment variables, SQLite file, schema and migrations, background jobs and the same port, `/healthz` and `/app/data` volume. The container starts as root only to hand `/app/data` to the user `app` and then runs the server unprivileged; the image has no Node.js.

`app/rust/tests/golden.rs` holds the behaviour of the former JS server: `tests/golden` was recorded from it (336 HTTP scenarios after the JS tests and every route, with fake IGDB, Twitch, OIDC, SMTP and YouTube upstreams and a frozen clock via the test-only `GAMERELEASES_TEST_*` variables) and the test replays the scenarios against the Rust binary and compares every response, the final database, the upstream requests and the mails. The recorder (`app/rust/parity/run.mjs --record`) needs the JS server, so it is only in the history: to change the recorded behaviour itself, check out the commit before the one that deleted it (`git log --diff-filter=D -1 --format=%H -- app/main.js`, then its parent `^`) and run `node rust/parity/run.mjs --record rust/tests/golden` in `app`. `dev-seed` and `mail-preview` are commands of the binary (`gamereleases dev-seed <dir>`, `gamereleases mail-preview [dir] [--smtp host:port]`).

## Verifying a backup

`scripts/verify-backup.sh` checks a restored copy of the `data` volume and runs the Rust server on it. It never changes the backup: it works on a copy, switches SMTP off (no mail can be sent) and IGDB off unless `--with-igdb`, and prints only PASS/FAIL lines and row counts, never row contents.

```sh
# from the restic repository (see autogenerated-backup.yml: one repository per project, the volume at /data)
restic -r "$RESTIC_ROOT/gamereleases" restore latest --path /data --target /tmp/gamereleases-restore
scripts/verify-backup.sh /tmp/gamereleases-restore            # finds data/gamereleases.sqlite
# or straight from a Docker volume (copied read-only)
scripts/verify-backup.sh --volume gamereleases_data
# or test a built image
scripts/verify-backup.sh /tmp/gamereleases-restore --image ghcr.io/mahn-ke/gamereleases-by-vincent:latest
```

It runs `PRAGMA integrity_check` and `foreign_key_check`, compares tables, columns and indexes with the server's schema, prints row counts per table, starts the server (configuration from your shell, like `docker-compose.yml`: `APP_BASE_URL`, `OAUTH_*`, `DEFAULT_*`) and requests the main pages, a game modal, a user's profile and ICS feed, an existing unsubscribe link (GET only) and, with `OAUTH_URL` set, the SSO redirect, then checks the schema again after the server's migrations. It needs `sqlite3`, `curl` and `openssl` (plus `cargo` or `docker` for the chosen mode) and exits non-zero on any failure.
