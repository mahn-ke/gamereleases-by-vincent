// English (US) and German UI text. Signed-in users get the language from their SSO
// account's `locale` claim (Keycloak's account console sets it), falling back to
// DEFAULT_USER_LOCALE; signed-out visitors get English.
import { addDays, dayLabel as enDayLabel, estimateLabel as enEstimateLabel, shortDayLabel as enShortDayLabel } from './time.js';

export const LOCALES = ['en', 'de'];

export function normalizeLocale(value) {
    const match = /^(en|de)(?:[-_]|$)/i.exec(String(value ?? '').trim());
    return match ? match[1].toLowerCase() : null;
}

const plural = (one, other) => n => `${n} ${n === 1 ? one : other}`;

const MESSAGES = {
    en: {
        // Navigation and layout
        calendar: 'Calendar', hot: 'Hot', events: 'Events', search: 'Search', myReminders: 'My reminders', people: 'Beings', peopleLink: 'beings',
        games: 'Games', platforms: 'Platforms', all: 'All', account: 'Account', navigation: 'Navigation', noGamesThisMonth: 'No games this month', logIn: 'Log in', logOut: 'Log out', home: 'gamereleases home',
        filter: 'Filter', versions: 'Versions', apply: 'Apply', today: 'Today', jumpToDate: 'Jump to date',
        myProfile: 'My profile', unsubscribe: 'Unsubscribe',
        // Cards
        removeReminderFor: name => `Remove reminder for ${name}`, remindMeAbout: name => `Remind me about ${name}`,
        logInToRemind: 'Log in to set reminders', noDateYet: 'No date yet', cover: name => `${name} cover`, noImage: 'No image',
        heat1: 'On the radar', heat2: 'Anticipated', heat3: 'Hyped', heat4: 'Big hype', heat5: 'Most wanted', hypesOnIgdb: n => `${n} hypes on IGDB`, tentativeDate: 'Tentative release date', shownAs: n => `Shown as #${n}`,
        platformsTba: 'Platforms TBA', platformsUnknown: 'Unknown', watchTrailer: 'Watch trailer', watchTrailerOf: name => `Watch the ${name} trailer`,
        gameCount: plural('game', 'games'),
        // Calendar, Hot, Search
        tentativeDates: 'Tentative dates', showAll: (n, label) => `Show all ${n} · ${label}`,
        noReleasesBetween: (from, to) => `No releases with a known date between ${from} and ${to}`,
        mostAnticipated: 'Most anticipated', nextN: n => `next ${n}`, nothingUpcoming: 'Nothing upcoming yet',
        searchPlaceholder: 'Search games…', searchLabel: 'Search games', noGamesFor: q => `No games found for “${q}”.`,
        searchFailed: 'Searching IGDB failed; showing games already known to this server.',
        firstSyncRunning: 'The first sync with IGDB is still running', igdbNotConfigured: 'IGDB is not configured yet',
        // Reminders page
        releaseMails: 'Release mails', mailWidgetTitle: 'Reminders by email', mailSaveFailed: 'Your email setting couldn\'t be saved. Please try again.', mailToggle: 'Email {email} when a tracked game comes out',
        refreshHint: 'Still seeing an old address? {link} to update it.', refreshLink: 'Click here',
        save: 'Save', sendingTo: 'Sending to', mailsOff: 'Mails are off. Address on file:', noAddress: '(no address in your SSO account)',
        fromSso: when => `(from SSO, ${when})`, changeEmail: 'Change email', editInKeycloak: 'Edit user in Keycloak', refreshFromSso: 'Refresh from SSO',
        ssoHint: 'The address comes from your SSO account. After changing it there, use the account page\'s back link or "Refresh from SSO" so this app picks it up. If SSO asks you to verify the new address first, refresh again after confirming it.',
        calendarSubscription: 'Calendar subscription',
        calendarHint: 'Subscribe to this address in your calendar app. It updates on its own and needs no login, so treat it like a password.',
        calendarUrl: 'Calendar subscription URL', copy: 'Copy', copied: 'Copied', subscribe: 'Subscribe',
        newAddress: 'Generate new calendar URL', newAddressHint: 'The current address stops working immediately.',
        newAddressTitle: 'Generate a new calendar URL?', newAddressDone: 'New calendar URL generated successfully!', copyNewUrl: 'Copy new URL.', newAddressConfirm: 'Generate new URL', cancel: 'Cancel', close: 'Close', followersOf: name => `Followers of ${name}`,
        newAddressWarning: 'If you generate a new calendar URL, you have to **update every calendar that subscribed to the old URL to the new URL to see new games**.',
        newAddressGoogle: 'This includes Google Calendar.',
        newAddressNote: 'This is only needed if you shared your URL and want to take away others\' access. New games you set reminders for show up on their own after a few hours, without updating the URL.',
        noRemindersYet: 'No reminders yet. Click the {bell} on any game to add it.',
        upcoming: 'Upcoming', released: 'Released', releasedGames: 'Released games', noUpcomingGames: 'No upcoming games.',
        // People and profiles
        alsoFollowing: names => `Also tracked by ${names}`,
        follow: 'Follow', following: 'Following', followsOwn: 'You follow', followsOther: 'Follows', you: 'You', followerCount: plural('follower', 'followers'),
        followingCount: n => `following ${n}`,
        subscribeGoogle: 'Subscribe using Google Calendar', copyIcal: 'Copy calendar URL',
        copyIcalHint: 'Copy the calendar feed address for any other calendar app',
        calendarLinkCopied: 'Calendar link copied', copyFailed: 'Copying failed; use the calendar buttons instead',
        followedByFriends: 'Tracked by friends', followedByYou: 'Tracked games', followedBy: name => `Followed by ${name}`,
        followedByYouAnd: name => `Followed by you and ${name}`,
        noSharedGames: 'No games in common with anyone you follow yet.',
        followPeopleHint: 'Follow {people} to see the games you share.',
        noGamesOwn: 'No games yet. Click the {bell} on any game to follow it.', noGamesOther: 'Not following any games yet.',
        // Events
        dateTba: 'Date to be announced', liveNow: 'Live now',
        showOlderEvents: n => `Show older events (${n})`, viewGrid: 'Cards', viewMonth: 'Month calendar', gameDetails: 'Game details', trailer: 'Trailer', screenshot: 'Screenshot', playTrailer: name => `Play ${name}`, viewOnIgdb: 'View on IGDB', previousMedia: 'Previous', nextMedia: 'Next', scrollBack: 'Scroll back', scrollForward: 'Scroll forward', links: 'Links', linksStores: 'Get it on', linksCommunity: 'Follow on', linksOther: 'More', pressKit: 'Press kit', officialWebsite: 'Official website', noMedia: 'No trailers or screenshots yet.', detailsUnavailable: 'Details are not available right now.', previousMonth: 'Previous month', nextMonth: 'Next month', legendConfirmed: 'Confirmed date', legendEstimate: 'Announced for month/year', moreOnDay: n => `+${n} more`, hideOlderEvents: 'Hide older events',
        startsIn: days => days === 0 ? 'Today' : days === 1 ? 'Tomorrow' : `In ${days} days`,
        liveHint: 'New reveals appear here as IGDB adds them; this page updates every minute until the show ends.',
        watchStream: 'Watch the stream', shownInOrder: 'Shown in order',
        noGamesAnnounced: 'No games announced for this event yet.', igdbListsNone: 'IGDB lists no games for this event yet.',
        noEventsConfigured: 'IGDB is not configured yet, so there are no events.',
        noEvents: 'No recent or upcoming events on IGDB.', firstEventSync: 'The first event sync with IGDB is still running.',
        // Messages
        logInRequired: 'Log in required', logInForReminders: 'Log in with your SSO account to manage reminders.',
        logInForPeople: 'Log in to see who else tracks games here.',
        logInForProfiles: 'Log in with your SSO account to see profiles.', logInToFollow: 'Log in to follow beings.',
        eventNotFound: 'Event not found', eventUnknown: 'This event is not known to this server (yet).',
        admin: 'Admin', adminOnly: 'Admins only', adminOnlyText: 'This page needs the realm administration role. Log in again if your role changed.',
        notFound: 'Not found', noSuchUser: 'There is no user with this name.', noSuchPage: 'This page does not exist.',
        loginUnavailable: 'Login unavailable', ssoNotConfigured: 'SSO is not configured on this server.', loginFailed: 'Login failed',
        somethingWrong: 'Something went wrong', tryAgain: 'Please try again in a moment.',
        // Unsubscribe
        linkInvalid: 'Link not valid',
        unsubscribeInvalid: 'This unsubscribe link is invalid or belongs to an email address that is no longer on the account. Use the link in a newer mail, or turn mails off on My reminders.',
        unsubscribedTitle: "You're unsubscribed",
        unsubscribedText: email => `${email} won't get release mails anymore. Your reminders and calendar feed stay as they are.`,
        turnMailsBackOn: 'Turn mails back on', unsubscribeTitle: 'Unsubscribe from release mails',
        alreadyOff: 'Release mails are already off for', stopMailsFor: 'Stop the mails about tracked games releasing tomorrow for',
        // Mail
        mailSubjectOne: name => `Out tomorrow: ${name}`, mailSubjectMany: n => `Out tomorrow: ${n} games you're tracking`,
        mailReleasingTomorrow: 'Releasing tomorrow,', mailUpcomingOne: 'Upcoming game', mailUpcomingMany: 'Upcoming games',
        mailPreheaderOne: (name, date) => `${name} releases tomorrow, ${date}.`,
        mailPreheaderMany: (n, date) => `${n} games you're tracking release tomorrow, ${date}.`,
        mailManage: 'Manage your reminders', mailWhy: 'You get this email because you set a reminder on {site}.',
    },
    de: {
        calendar: 'Kalender', hot: 'Angesagt', events: 'Events', search: 'Suche', myReminders: 'Erinnerungen', people: 'Wesen', peopleLink: 'Wesen',
        games: 'Spiele', platforms: 'Plattformen', all: 'Alle', account: 'Konto', navigation: 'Navigation', noGamesThisMonth: 'Keine Spiele in diesem Monat', logIn: 'Anmelden', logOut: 'Abmelden', home: 'gamereleases Startseite',
        filter: 'Filter', versions: 'Plattformen', apply: 'Anwenden', today: 'Heute', jumpToDate: 'Zu Datum springen',
        myProfile: 'Mein Profil', unsubscribe: 'Abbestellen',
        removeReminderFor: name => `Erinnerung für ${name} entfernen`, remindMeAbout: name => `An ${name} erinnern`,
        logInToRemind: 'Anmelden, um Erinnerungen zu setzen', noDateYet: 'Noch kein Datum', cover: name => `Cover von ${name}`, noImage: 'Kein Bild',
        heat1: 'Im Blick', heat2: 'Erwartet', heat3: 'Gehypt', heat4: 'Großer Hype', heat5: 'Heiß ersehnt', hypesOnIgdb: n => `${n} Hypes auf IGDB`, tentativeDate: 'Voraussichtliches Erscheinungsdatum', shownAs: n => `Als Nr. ${n} gezeigt`,
        platformsTba: 'Plattformen noch offen', platformsUnknown: 'Unbekannt', watchTrailer: 'Trailer ansehen', watchTrailerOf: name => `Trailer zu ${name} ansehen`,
        gameCount: plural('Spiel', 'Spiele'),
        tentativeDates: 'Voraussichtliche Termine', showAll: (n, label) => `Alle ${n} zeigen · ${label}`,
        noReleasesBetween: (from, to) => `Keine Spiele mit bekanntem Datum zwischen ${from} und ${to}`,
        mostAnticipated: 'Am meisten erwartet', nextN: n => `nächste ${n}`, nothingUpcoming: 'Noch nichts angekündigt',
        searchPlaceholder: 'Spiele suchen…', searchLabel: 'Spiele suchen', noGamesFor: q => `Keine Spiele zu „${q}“ gefunden.`,
        searchFailed: 'Die Suche bei IGDB ist fehlgeschlagen; angezeigt werden Spiele, die dieser Server schon kennt.',
        firstSyncRunning: 'Der erste Abgleich mit IGDB läuft noch', igdbNotConfigured: 'IGDB ist noch nicht eingerichtet',
        releaseMails: 'Release-Mails', mailWidgetTitle: 'Erinnerungen per Mail', mailSaveFailed: 'Deine E-Mail-Einstellung konnte nicht gespeichert werden. Bitte versuch es noch einmal.', mailToggle: 'E-Mail an {email} senden, wenn ein gemerktes Spiel erscheint',
        refreshHint: 'Wenn du noch eine alte E-Mail siehst, {link}, um sie zu aktualisieren.', refreshLink: 'klick hier',
        save: 'Speichern', sendingTo: 'Mails gehen an', mailsOff: 'Mails sind aus. Hinterlegte Adresse:', noAddress: '(keine Adresse im SSO-Konto)',
        fromSso: when => `(aus dem SSO, ${when})`, changeEmail: 'E-Mail ändern', editInKeycloak: 'Nutzer in Keycloak bearbeiten', refreshFromSso: 'Aus dem SSO aktualisieren',
        ssoHint: 'Die Adresse kommt aus deinem SSO-Konto. Nach einer Änderung dort nutze den Zurück-Link der Kontoseite oder „Aus dem SSO aktualisieren“, damit diese App sie übernimmt. Wenn das SSO die neue Adresse erst bestätigen lässt, aktualisiere danach noch einmal.',
        calendarSubscription: 'Kalender-Abo',
        calendarHint: 'Abonniere diese Adresse in deiner Kalender-App. Sie aktualisiert sich von selbst und braucht keine Anmeldung, also behandle sie wie ein Passwort.',
        calendarUrl: 'Adresse des Kalender-Abos', copy: 'Kopieren', copied: 'Kopiert', subscribe: 'Abonnieren',
        newAddress: 'Neue Kalender-URL erzeugen', newAddressHint: 'Die aktuelle Adresse funktioniert dann sofort nicht mehr.',
        newAddressTitle: 'Neue Kalender-URL erzeugen?', newAddressDone: 'Neue Kalender-URL erfolgreich erzeugt!', copyNewUrl: 'Neue URL kopieren.', newAddressConfirm: 'Neue URL erzeugen', cancel: 'Abbrechen', close: 'Schließen', followersOf: name => `Follower von ${name}`,
        newAddressWarning: 'Wenn du eine neue Kalender-URL erzeugst, musst du alle Kalender aktualisieren, die die alte URL abonniert hatten.',
        newAddressGoogle: 'Dies betrifft auch den Google Kalender.',
        newAddressNote: 'Dies ist nur nötig, wenn du deine URL geteilt hast und anderen Leuten den Zugriff nehmen möchtest. Neue Spiele, für die du Erinnerungen anlegst, tauchen automatisch nach ein paar Stunden auf, ohne dass du die URL dafür aktualisieren musst.',
        noRemindersYet: 'Noch keine Erinnerungen. Klick bei einem Spiel auf {bell}, um es hinzuzufügen.',
        upcoming: 'Demnächst', released: 'Erschienen', releasedGames: 'Erschienene Spiele', noUpcomingGames: 'Keine kommenden Spiele.',
        alsoFollowing: names => `Auch gemerkt von ${names}`,
        follow: 'Folgen', following: 'Folgst du', followsOwn: 'Du folgst', followsOther: 'Folgt', you: 'Du', followerCount: plural('Follower', 'Follower'),
        followingCount: n => `folgt ${n}`,
        subscribeGoogle: 'Mit Google Kalender abonnieren', copyIcal: 'Kalender-URL kopieren',
        copyIcalHint: 'Adresse des Kalender-Feeds für andere Kalender-Apps kopieren',
        calendarLinkCopied: 'Kalender-Link kopiert', copyFailed: 'Kopieren fehlgeschlagen; nutze stattdessen die Kalender-Buttons',
        followedByFriends: 'Von Freunden gemerkt', followedByYou: 'Gemerkte Spiele', followedBy: name => `Von ${name} gemerkt`,
        followedByYouAnd: name => `Von dir und ${name} gemerkt`,
        noSharedGames: 'Noch keine gemeinsamen Spiele mit Wesen, denen du folgst.',
        followPeopleHint: 'Folge {people}, um eure gemeinsamen Spiele zu sehen.',
        noGamesOwn: 'Noch keine Spiele. Klick bei einem Spiel auf {bell}, um es dir zu merken.', noGamesOther: 'Hat sich noch keine Spiele gemerkt.',
        dateTba: 'Termin noch offen', liveNow: 'Jetzt live',
        showOlderEvents: n => `Ältere Events anzeigen (${n})`, viewGrid: 'Karten', viewMonth: 'Monatskalender', gameDetails: 'Spieldetails', trailer: 'Trailer', screenshot: 'Screenshot', playTrailer: name => `${name} abspielen`, viewOnIgdb: 'Auf IGDB ansehen', previousMedia: 'Zurück', nextMedia: 'Weiter', scrollBack: 'Zurückblättern', scrollForward: 'Weiterblättern', links: 'Links', linksStores: 'Erhältlich bei', linksCommunity: 'Folgen auf', linksOther: 'Mehr', pressKit: 'Pressekit', officialWebsite: 'Offizielle Website', noMedia: 'Noch keine Trailer oder Screenshots.', detailsUnavailable: 'Details sind gerade nicht verfügbar.', previousMonth: 'Vorheriger Monat', nextMonth: 'Nächster Monat', legendConfirmed: 'Bestätigtes Datum', legendEstimate: 'Für Monat/Jahr angekündigt', moreOnDay: n => `+${n} weitere`, hideOlderEvents: 'Ältere Events ausblenden',
        startsIn: days => days === 0 ? 'Heute' : days === 1 ? 'Morgen' : `In ${days} Tagen`,
        liveHint: 'Neue Enthüllungen erscheinen hier, sobald IGDB sie einträgt; die Seite aktualisiert sich jede Minute, bis die Show endet.',
        watchStream: 'Stream ansehen', shownInOrder: 'In gezeigter Reihenfolge',
        noGamesAnnounced: 'Für dieses Event sind noch keine Spiele angekündigt.', igdbListsNone: 'IGDB listet für dieses Event noch keine Spiele.',
        noEventsConfigured: 'IGDB ist noch nicht eingerichtet, deshalb gibt es keine Events.',
        noEvents: 'Keine aktuellen oder kommenden Events bei IGDB.', firstEventSync: 'Der erste Event-Abgleich mit IGDB läuft noch.',
        logInRequired: 'Anmeldung erforderlich', logInForReminders: 'Melde dich mit deinem SSO-Konto an, um Erinnerungen zu verwalten.',
        logInForPeople: 'Melde dich an, um zu sehen, wer hier noch Spiele verfolgt.',
        logInForProfiles: 'Melde dich mit deinem SSO-Konto an, um Profile zu sehen.', logInToFollow: 'Melde dich an, um Wesen zu folgen.',
        eventNotFound: 'Event nicht gefunden', eventUnknown: 'Dieses Event kennt der Server (noch) nicht.',
        admin: 'Admin', adminOnly: 'Nur für Admins', adminOnlyText: 'Diese Seite braucht die Rolle zur Realm-Verwaltung. Melde dich neu an, falls sich deine Rolle geändert hat.',
        notFound: 'Nicht gefunden', noSuchUser: 'Es gibt niemanden mit diesem Namen.', noSuchPage: 'Diese Seite gibt es nicht.',
        loginUnavailable: 'Anmeldung nicht möglich', ssoNotConfigured: 'Auf diesem Server ist kein SSO eingerichtet.', loginFailed: 'Anmeldung fehlgeschlagen',
        somethingWrong: 'Etwas ist schiefgelaufen', tryAgain: 'Bitte versuch es gleich noch einmal.',
        linkInvalid: 'Link ungültig',
        unsubscribeInvalid: 'Dieser Abmelde-Link ist ungültig oder gehört zu einer E-Mail-Adresse, die nicht mehr am Konto hinterlegt ist. Nutze den Link aus einer neueren Mail oder schalte die Mails unter „Erinnerungen“ ab.',
        unsubscribedTitle: 'Du hast die Mails abbestellt',
        unsubscribedText: email => `${email} bekommt keine Release-Mails mehr. Deine Erinnerungen und dein Kalender-Feed bleiben, wie sie sind.`,
        turnMailsBackOn: 'Mails wieder einschalten', unsubscribeTitle: 'Release-Mails abbestellen',
        alreadyOff: 'Release-Mails sind schon aus für', stopMailsFor: 'Keine Mails mehr zu gemerkten Spielen, die morgen erscheinen, für',
        mailSubjectOne: name => `Erscheint morgen: ${name}`, mailSubjectMany: n => `Erscheinen morgen: ${n} deiner gemerkten Spiele`,
        mailReleasingTomorrow: 'Erscheint morgen,', mailUpcomingOne: 'Bald erhältlich', mailUpcomingMany: 'Bald erhältlich',
        mailPreheaderOne: (name, date) => `${name} erscheint morgen, ${date}.`,
        mailPreheaderMany: (n, date) => `${n} deiner gemerkten Spiele erscheinen morgen, ${date}.`,
        mailManage: 'Erinnerungen verwalten', mailWhy: 'Du bekommst diese Mail, weil du auf {site} eine Erinnerung gesetzt hast.',
    },
};

const formatters = new Map();
function format(intl, options, date) {
    const key = `${intl}|${JSON.stringify(options)}`;
    if (!formatters.has(key)) formatters.set(key, new Intl.DateTimeFormat(intl, options));
    return formatters.get(key).format(date);
}
const utcDay = day => new Date(`${day}T00:00:00Z`);

function hourMinute(intl, unixSeconds, timeZone) {
    const parts = Object.fromEntries(new Intl.DateTimeFormat(intl, { timeZone, hour: 'numeric', minute: '2-digit', hourCycle: 'h23' })
        .formatToParts(new Date(unixSeconds * 1000)).map(part => [part.type, part.value]));
    return `${Number(parts.hour)}:${parts.minute}`;
}

// t(key, ...args) returns the text for `key`; function messages take arguments, `{name}` placeholders
// in string messages are filled from an object argument. Date helpers follow the language.
export function translator(locale) {
    const lang = LOCALES.includes(locale) ? locale : 'en';
    const intl = lang === 'de' ? 'de-DE' : 'en-US';
    const t = (key, ...args) => {
        const message = MESSAGES[lang][key] ?? MESSAGES.en[key];
        if (message === undefined) throw new Error(`Missing message ${key}`);
        if (typeof message === 'function') return message(...args);
        return args[0] && typeof args[0] === 'object' ? message.replace(/\{(\w+)\}/g, (all, name) => args[0][name] ?? all) : message;
    };
    const month = (day, withYear) => format(intl, { timeZone: 'UTC', month: 'short', ...(withYear ? { year: 'numeric' } : {}) }, utcDay(day));
    return Object.assign(t, {
        locale: lang,
        intl,
        dayLabel(day, today) {
            if (lang === 'en') return enDayLabel(day, today);
            if (day === today) return 'Heute';
            if (day === addDays(today, 1)) return 'Morgen';
            if (day === addDays(today, -1)) return 'Gestern';
            return format(intl, { timeZone: 'UTC', weekday: 'long', day: 'numeric', month: 'short' }, utcDay(day));
        },
        shortDayLabel(day) {
            return lang === 'en' ? enShortDayLabel(day) : format(intl, { timeZone: 'UTC', day: 'numeric', month: 'short' }, utcDay(day));
        },
        estimateLabel(precision, day, { withYear = false } = {}) {
            if (lang === 'en') return enEstimateLabel(precision, day, { withYear });
            const year = day.slice(0, 4);
            if (precision === 'month') return `Vsl. ${month(day, withYear)}`;
            if (precision === 'quarter') return `Vsl. Q${Math.ceil(Number(day.slice(5, 7)) / 3)}${withYear ? ` ${year}` : ''}`;
            if (precision === 'year') return `Vsl. ${year}`;
            return null;
        },
        // "Saturday, November 14, 2026" / "Samstag, 14. November 2026"
        longDate(day) {
            return format(intl, { timeZone: 'UTC', weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }, utcDay(day));
        },
        // "Dec 11, 2026" / "11. Dez. 2026"
        eventDay(unixSeconds, timeZone) {
            return format(intl, { timeZone, day: 'numeric', month: 'short', year: 'numeric' }, new Date(unixSeconds * 1000));
        },
        // "Fri, Dec 11 2026: 1:30 – 5:30" / "Fr., 11. Dez. 2026: 1:30 – 5:30" (the end may be on the next day)
        eventSpan(start, end, timeZone) {
            const date = format(intl, { timeZone, weekday: 'short', day: 'numeric', month: 'short', year: 'numeric' }, new Date(start * 1000))
                .replace(/(\d), (\d{4})$/, '$1 $2');
            return `${date}: ${hourMinute(intl, start, timeZone)}${end ? ` – ${hourMinute(intl, end, timeZone)}` : ''}`;
        },
        weekdayShort(day) {
            return format(intl, { timeZone: 'UTC', weekday: 'short' }, utcDay(day));
        },
        // "December 2026" / "Dezember 2026"
        monthYear(unixSeconds, timeZone) {
            return format(intl, { timeZone, month: 'long', year: 'numeric' }, new Date(unixSeconds * 1000));
        },
        timestamp(unixSeconds, timeZone) {
            return format(lang === 'de' ? 'de-DE' : 'en-GB', { timeZone, day: 'numeric', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit' }, new Date(unixSeconds * 1000));
        },
    });
}
