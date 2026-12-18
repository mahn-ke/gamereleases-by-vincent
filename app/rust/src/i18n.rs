// i18n.js: English and German UI text plus the Intl date formats the views use (hard-coded ICU output)

use crate::cat;
use crate::timeutil::*;
use chrono::{Datelike, Weekday};

pub enum A<'a> {
    S(&'a str),
    I(i64),
}

fn arg(a: &[A], i: usize) -> String {
    match &a[i] {
        A::S(s) => s.to_string(),
        A::I(n) => n.to_string(),
    }
}

fn int(a: &[A], i: usize) -> i64 {
    match &a[i] {
        A::I(n) => *n,
        A::S(_) => panic!("expected a number"),
    }
}

fn plural(a: &[A], one: &str, other: &str) -> String {
    let n = int(a, 0);
    format!("{} {}", n, if n == 1 { one } else { other })
}

fn en(key: &str, a: &[A]) -> String {
    match key {
        "calendar" => "Calendar".to_string(),
        "hot" => "Hot".to_string(),
        "events" => "Events".to_string(),
        "search" => "Search".to_string(),
        "myReminders" => "My reminders".to_string(),
        "people" => "Beings".to_string(),
        "peopleLink" => "beings".to_string(),
        "games" => "Games".to_string(),
        "platforms" => "Platforms".to_string(),
        "all" => "All".to_string(),
        "account" => "Account".to_string(),
        "navigation" => "Navigation".to_string(),
        "noGamesThisMonth" => "No games this month".to_string(),
        "logIn" => "Log in".to_string(),
        "logOut" => "Log out".to_string(),
        "home" => "gamereleases home".to_string(),
        "filter" => "Filter".to_string(),
        "versions" => "Versions".to_string(),
        "apply" => "Apply".to_string(),
        "today" => "Today".to_string(),
        "myProfile" => "My profile".to_string(),
        "unsubscribe" => "Unsubscribe".to_string(),
        "removeReminderFor" => cat!("Remove reminder for ", arg(a, 0)),
        "remindMeAbout" => cat!("Remind me about ", arg(a, 0)),
        "logInToRemind" => "Log in to set reminders".to_string(),
        "noDateYet" => "No date yet".to_string(),
        "cover" => cat!(arg(a, 0), " cover"),
        "noImage" => "No image".to_string(),
        "heat1" => "On the radar".to_string(),
        "heat2" => "Anticipated".to_string(),
        "heat3" => "Hyped".to_string(),
        "heat4" => "Big hype".to_string(),
        "heat5" => "Most wanted".to_string(),
        "hypesOnIgdb" => cat!(arg(a, 0), " hypes on IGDB"),
        "tentativeDate" => "Tentative release date".to_string(),
        "shownAs" => cat!("Shown as #", arg(a, 0)),
        "platformsTba" => "Platforms TBA".to_string(),
        "platformsUnknown" => "Unknown".to_string(),
        "watchTrailer" => "Watch trailer".to_string(),
        "watchTrailerOf" => cat!("Watch the ", arg(a, 0), " trailer"),
        "gameCount" => plural(a, "game", "games"),
        "tentativeDates" => "Tentative dates".to_string(),
        "showAll" => cat!("Show all ", arg(a, 0), " · ", arg(a, 1)),
        "noReleasesBetween" => cat!("No releases with a known date between ", arg(a, 0), " and ", arg(a, 1)),
        "mostAnticipated" => "Most anticipated".to_string(),
        "nextN" => cat!("next ", arg(a, 0)),
        "nothingUpcoming" => "Nothing upcoming yet".to_string(),
        "searchPlaceholder" => "Search games…".to_string(),
        "searchLabel" => "Search games".to_string(),
        "noGamesFor" => cat!("No games found for “", arg(a, 0), "”."),
        "searchFailed" => "Searching IGDB failed; showing games already known to this server.".to_string(),
        "firstSyncRunning" => "The first sync with IGDB is still running".to_string(),
        "igdbNotConfigured" => "IGDB is not configured yet".to_string(),
        "releaseMails" => "Release mails".to_string(),
        "mailWidgetTitle" => "Reminders by email".to_string(),
        "mailSaveFailed" => "Your email setting couldn't be saved. Please try again.".to_string(),
        "mailToggle" => "Email {email} when a tracked game comes out".to_string(),
        "refreshHint" => "Still seeing an old address? {link} to update it.".to_string(),
        "refreshLink" => "Click here".to_string(),
        "save" => "Save".to_string(),
        "sendingTo" => "Sending to".to_string(),
        "mailsOff" => "Mails are off. Address on file:".to_string(),
        "noAddress" => "(no address in your SSO account)".to_string(),
        "fromSso" => cat!("(from SSO, ", arg(a, 0), ")"),
        "changeEmail" => "Change email".to_string(),
        "editInKeycloak" => "Edit user in Keycloak".to_string(),
        "refreshFromSso" => "Refresh from SSO".to_string(),
        "ssoHint" => "The address comes from your SSO account. After changing it there, use the account page's back link or \"Refresh from SSO\" so this app picks it up. If SSO asks you to verify the new address first, refresh again after confirming it.".to_string(),
        "calendarSubscription" => "Calendar subscription".to_string(),
        "calendarHint" => "Subscribe to this address in your calendar app. It updates on its own and needs no login, so treat it like a password.".to_string(),
        "calendarUrl" => "Calendar subscription URL".to_string(),
        "copy" => "Copy".to_string(),
        "copied" => "Copied".to_string(),
        "subscribe" => "Subscribe".to_string(),
        "newAddress" => "Generate new calendar URL".to_string(),
        "newAddressHint" => "The current address stops working immediately.".to_string(),
        "newAddressTitle" => "Generate a new calendar URL?".to_string(),
        "newAddressDone" => "New calendar URL generated successfully!".to_string(),
        "copyNewUrl" => "Copy new URL.".to_string(),
        "newAddressConfirm" => "Generate new URL".to_string(),
        "cancel" => "Cancel".to_string(),
        "close" => "Close".to_string(),
        "followersOf" => cat!("Followers of ", arg(a, 0)),
        "newAddressWarning" => "If you generate a new calendar URL, you have to **update every calendar that subscribed to the old URL to the new URL to see new games**.".to_string(),
        "newAddressGoogle" => "This includes Google Calendar.".to_string(),
        "newAddressNote" => "This is only needed if you shared your URL and want to take away others' access. New games you set reminders for show up on their own after a few hours, without updating the URL.".to_string(),
        "noRemindersYet" => "No reminders yet. Click the {bell} on any game to add it.".to_string(),
        "upcoming" => "Upcoming".to_string(),
        "released" => "Released".to_string(),
        "releasedGames" => "Released games".to_string(),
        "noUpcomingGames" => "No upcoming games.".to_string(),
        "alsoFollowing" => cat!("Also tracked by ", arg(a, 0)),
        "follow" => "Follow".to_string(),
        "following" => "Following".to_string(),
        "followsOwn" => "You follow".to_string(),
        "followsOther" => "Follows".to_string(),
        "you" => "You".to_string(),
        "followerCount" => plural(a, "follower", "followers"),
        "followingCount" => cat!("following ", arg(a, 0)),
        "subscribeGoogle" => "Subscribe using Google Calendar".to_string(),
        "copyIcal" => "Copy calendar URL".to_string(),
        "copyIcalHint" => "Copy the calendar feed address for any other calendar app".to_string(),
        "calendarLinkCopied" => "Calendar link copied".to_string(),
        "copyFailed" => "Copying failed; use the calendar buttons instead".to_string(),
        "followedByFriends" => "Tracked by friends".to_string(),
        "followedByYou" => "Tracked games".to_string(),
        "followedBy" => cat!("Followed by ", arg(a, 0)),
        "followedByYouAnd" => cat!("Followed by you and ", arg(a, 0)),
        "noSharedGames" => "No games in common with anyone you follow yet.".to_string(),
        "followPeopleHint" => "Follow {people} to see the games you share.".to_string(),
        "noGamesOwn" => "No games yet. Click the {bell} on any game to follow it.".to_string(),
        "noGamesOther" => "Not following any games yet.".to_string(),
        "dateTba" => "Date to be announced".to_string(),
        "liveNow" => "Live now".to_string(),
        "showOlderEvents" => cat!("Show older events (", arg(a, 0), ")"),
        "viewGrid" => "Cards".to_string(),
        "viewMonth" => "Month calendar".to_string(),
        "gameDetails" => "Game details".to_string(),
        "trailer" => "Trailer".to_string(),
        "screenshot" => "Screenshot".to_string(),
        "playTrailer" => cat!("Play ", arg(a, 0)),
        "viewOnIgdb" => "View on IGDB".to_string(),
        "previousMedia" => "Previous".to_string(),
        "nextMedia" => "Next".to_string(),
        "scrollBack" => "Scroll back".to_string(),
        "scrollForward" => "Scroll forward".to_string(),
        "links" => "Links".to_string(),
        "linksStores" => "Get it on".to_string(),
        "linksCommunity" => "Follow on".to_string(),
        "linksOther" => "More".to_string(),
        "pressKit" => "Press kit".to_string(),
        "officialWebsite" => "Official website".to_string(),
        "noMedia" => "No trailers or screenshots yet.".to_string(),
        "detailsUnavailable" => "Details are not available right now.".to_string(),
        "previousMonth" => "Previous month".to_string(),
        "nextMonth" => "Next month".to_string(),
        "legendConfirmed" => "Confirmed date".to_string(),
        "legendEstimate" => "Announced for month/year".to_string(),
        "moreOnDay" => cat!("+", arg(a, 0), " more"),
        "hideOlderEvents" => "Hide older events".to_string(),
        "liveHint" => "New reveals appear here as IGDB adds them; this page updates every minute until the show ends.".to_string(),
        "watchStream" => "Watch the stream".to_string(),
        "shownInOrder" => "Shown in order".to_string(),
        "noGamesAnnounced" => "No games announced for this event yet.".to_string(),
        "igdbListsNone" => "IGDB lists no games for this event yet.".to_string(),
        "noEventsConfigured" => "IGDB is not configured yet, so there are no events.".to_string(),
        "noEvents" => "No recent or upcoming events on IGDB.".to_string(),
        "firstEventSync" => "The first event sync with IGDB is still running.".to_string(),
        "logInRequired" => "Log in required".to_string(),
        "logInForReminders" => "Log in with your SSO account to manage reminders.".to_string(),
        "logInForPeople" => "Log in to see who else tracks games here.".to_string(),
        "logInForProfiles" => "Log in with your SSO account to see profiles.".to_string(),
        "logInToFollow" => "Log in to follow beings.".to_string(),
        "eventNotFound" => "Event not found".to_string(),
        "eventUnknown" => "This event is not known to this server (yet).".to_string(),
        "admin" => "Admin".to_string(),
        "adminOnly" => "Admins only".to_string(),
        "adminOnlyText" => "This page needs the realm administration role. Log in again if your role changed.".to_string(),
        "notFound" => "Not found".to_string(),
        "noSuchUser" => "There is no user with this name.".to_string(),
        "noSuchPage" => "This page does not exist.".to_string(),
        "loginUnavailable" => "Login unavailable".to_string(),
        "ssoNotConfigured" => "SSO is not configured on this server.".to_string(),
        "loginFailed" => "Login failed".to_string(),
        "somethingWrong" => "Something went wrong".to_string(),
        "tryAgain" => "Please try again in a moment.".to_string(),
        "linkInvalid" => "Link not valid".to_string(),
        "unsubscribeInvalid" => "This unsubscribe link is invalid or belongs to an email address that is no longer on the account. Use the link in a newer mail, or turn mails off on My reminders.".to_string(),
        "unsubscribedTitle" => "You're unsubscribed".to_string(),
        "turnMailsBackOn" => "Turn mails back on".to_string(),
        "unsubscribeTitle" => "Unsubscribe from release mails".to_string(),
        "alreadyOff" => "Release mails are already off for".to_string(),
        "stopMailsFor" => "Stop the mails about tracked games releasing tomorrow for".to_string(),
        "mailSubjectOne" => cat!("Out tomorrow: ", arg(a, 0)),
        "mailSubjectMany" => cat!("Out tomorrow: ", arg(a, 0), " games you're tracking"),
        "mailReleasingTomorrow" => "Releasing tomorrow,".to_string(),
        "mailUpcomingOne" => "Upcoming game".to_string(),
        "mailUpcomingMany" => "Upcoming games".to_string(),
        "mailPreheaderOne" => cat!(arg(a, 0), " releases tomorrow, ", arg(a, 1), "."),
        "mailPreheaderMany" => cat!(arg(a, 0), " games you're tracking release tomorrow, ", arg(a, 1), "."),
        "mailManage" => "Manage your reminders".to_string(),
        "mailWhy" => "You get this email because you set a reminder on {site}.".to_string(),
        "unsubscribedText" => cat!(arg(a, 0), " won't get release mails anymore. Your reminders and calendar feed stay as they are."),
        "startsIn" => match int(a, 0) {
            0 => "Today".to_string(),
            1 => "Tomorrow".to_string(),
            d => format!("In {d} days"),
        },
        _ => panic!("Missing message {key}"),
    }
}

fn de(key: &str, a: &[A]) -> String {
    match key {
        "calendar" => "Kalender".to_string(),
        "hot" => "Angesagt".to_string(),
        "events" => "Events".to_string(),
        "search" => "Suche".to_string(),
        "myReminders" => "Erinnerungen".to_string(),
        "people" => "Wesen".to_string(),
        "peopleLink" => "Wesen".to_string(),
        "games" => "Spiele".to_string(),
        "platforms" => "Plattformen".to_string(),
        "all" => "Alle".to_string(),
        "account" => "Konto".to_string(),
        "navigation" => "Navigation".to_string(),
        "noGamesThisMonth" => "Keine Spiele in diesem Monat".to_string(),
        "logIn" => "Anmelden".to_string(),
        "logOut" => "Abmelden".to_string(),
        "home" => "gamereleases Startseite".to_string(),
        "filter" => "Filter".to_string(),
        "versions" => "Plattformen".to_string(),
        "apply" => "Anwenden".to_string(),
        "today" => "Heute".to_string(),
        "myProfile" => "Mein Profil".to_string(),
        "unsubscribe" => "Abbestellen".to_string(),
        "removeReminderFor" => cat!("Erinnerung für ", arg(a, 0), " entfernen"),
        "remindMeAbout" => cat!("An ", arg(a, 0), " erinnern"),
        "logInToRemind" => "Anmelden, um Erinnerungen zu setzen".to_string(),
        "noDateYet" => "Noch kein Datum".to_string(),
        "cover" => cat!("Cover von ", arg(a, 0)),
        "noImage" => "Kein Bild".to_string(),
        "heat1" => "Im Blick".to_string(),
        "heat2" => "Erwartet".to_string(),
        "heat3" => "Gehypt".to_string(),
        "heat4" => "Großer Hype".to_string(),
        "heat5" => "Heiß ersehnt".to_string(),
        "hypesOnIgdb" => cat!(arg(a, 0), " Hypes auf IGDB"),
        "tentativeDate" => "Voraussichtliches Erscheinungsdatum".to_string(),
        "shownAs" => cat!("Als Nr. ", arg(a, 0), " gezeigt"),
        "platformsTba" => "Plattformen noch offen".to_string(),
        "platformsUnknown" => "Unbekannt".to_string(),
        "watchTrailer" => "Trailer ansehen".to_string(),
        "watchTrailerOf" => cat!("Trailer zu ", arg(a, 0), " ansehen"),
        "gameCount" => plural(a, "Spiel", "Spiele"),
        "tentativeDates" => "Voraussichtliche Termine".to_string(),
        "showAll" => cat!("Alle ", arg(a, 0), " zeigen · ", arg(a, 1)),
        "noReleasesBetween" => cat!("Keine Spiele mit bekanntem Datum zwischen ", arg(a, 0), " und ", arg(a, 1)),
        "mostAnticipated" => "Am meisten erwartet".to_string(),
        "nextN" => cat!("nächste ", arg(a, 0)),
        "nothingUpcoming" => "Noch nichts angekündigt".to_string(),
        "searchPlaceholder" => "Spiele suchen…".to_string(),
        "searchLabel" => "Spiele suchen".to_string(),
        "noGamesFor" => cat!("Keine Spiele zu „", arg(a, 0), "“ gefunden."),
        "searchFailed" => "Die Suche bei IGDB ist fehlgeschlagen; angezeigt werden Spiele, die dieser Server schon kennt.".to_string(),
        "firstSyncRunning" => "Der erste Abgleich mit IGDB läuft noch".to_string(),
        "igdbNotConfigured" => "IGDB ist noch nicht eingerichtet".to_string(),
        "releaseMails" => "Release-Mails".to_string(),
        "mailWidgetTitle" => "Erinnerungen per Mail".to_string(),
        "mailSaveFailed" => "Deine E-Mail-Einstellung konnte nicht gespeichert werden. Bitte versuch es noch einmal.".to_string(),
        "mailToggle" => "E-Mail an {email} senden, wenn ein gemerktes Spiel erscheint".to_string(),
        "refreshHint" => "Wenn du noch eine alte E-Mail siehst, {link}, um sie zu aktualisieren.".to_string(),
        "refreshLink" => "klick hier".to_string(),
        "save" => "Speichern".to_string(),
        "sendingTo" => "Mails gehen an".to_string(),
        "mailsOff" => "Mails sind aus. Hinterlegte Adresse:".to_string(),
        "noAddress" => "(keine Adresse im SSO-Konto)".to_string(),
        "fromSso" => cat!("(aus dem SSO, ", arg(a, 0), ")"),
        "changeEmail" => "E-Mail ändern".to_string(),
        "editInKeycloak" => "Nutzer in Keycloak bearbeiten".to_string(),
        "refreshFromSso" => "Aus dem SSO aktualisieren".to_string(),
        "ssoHint" => "Die Adresse kommt aus deinem SSO-Konto. Nach einer Änderung dort nutze den Zurück-Link der Kontoseite oder „Aus dem SSO aktualisieren“, damit diese App sie übernimmt. Wenn das SSO die neue Adresse erst bestätigen lässt, aktualisiere danach noch einmal.".to_string(),
        "calendarSubscription" => "Kalender-Abo".to_string(),
        "calendarHint" => "Abonniere diese Adresse in deiner Kalender-App. Sie aktualisiert sich von selbst und braucht keine Anmeldung, also behandle sie wie ein Passwort.".to_string(),
        "calendarUrl" => "Adresse des Kalender-Abos".to_string(),
        "copy" => "Kopieren".to_string(),
        "copied" => "Kopiert".to_string(),
        "subscribe" => "Abonnieren".to_string(),
        "newAddress" => "Neue Kalender-URL erzeugen".to_string(),
        "newAddressHint" => "Die aktuelle Adresse funktioniert dann sofort nicht mehr.".to_string(),
        "newAddressTitle" => "Neue Kalender-URL erzeugen?".to_string(),
        "newAddressDone" => "Neue Kalender-URL erfolgreich erzeugt!".to_string(),
        "copyNewUrl" => "Neue URL kopieren.".to_string(),
        "newAddressConfirm" => "Neue URL erzeugen".to_string(),
        "cancel" => "Abbrechen".to_string(),
        "close" => "Schließen".to_string(),
        "followersOf" => cat!("Follower von ", arg(a, 0)),
        "newAddressWarning" => "Wenn du eine neue Kalender-URL erzeugst, musst du alle Kalender aktualisieren, die die alte URL abonniert hatten.".to_string(),
        "newAddressGoogle" => "Dies betrifft auch den Google Kalender.".to_string(),
        "newAddressNote" => "Dies ist nur nötig, wenn du deine URL geteilt hast und anderen Leuten den Zugriff nehmen möchtest. Neue Spiele, für die du Erinnerungen anlegst, tauchen automatisch nach ein paar Stunden auf, ohne dass du die URL dafür aktualisieren musst.".to_string(),
        "noRemindersYet" => "Noch keine Erinnerungen. Klick bei einem Spiel auf {bell}, um es hinzuzufügen.".to_string(),
        "upcoming" => "Demnächst".to_string(),
        "released" => "Erschienen".to_string(),
        "releasedGames" => "Erschienene Spiele".to_string(),
        "noUpcomingGames" => "Keine kommenden Spiele.".to_string(),
        "alsoFollowing" => cat!("Auch gemerkt von ", arg(a, 0)),
        "follow" => "Folgen".to_string(),
        "following" => "Folgst du".to_string(),
        "followsOwn" => "Du folgst".to_string(),
        "followsOther" => "Folgt".to_string(),
        "you" => "Du".to_string(),
        "followerCount" => plural(a, "Follower", "Follower"),
        "followingCount" => cat!("folgt ", arg(a, 0)),
        "subscribeGoogle" => "Mit Google Kalender abonnieren".to_string(),
        "copyIcal" => "Kalender-URL kopieren".to_string(),
        "copyIcalHint" => "Adresse des Kalender-Feeds für andere Kalender-Apps kopieren".to_string(),
        "calendarLinkCopied" => "Kalender-Link kopiert".to_string(),
        "copyFailed" => "Kopieren fehlgeschlagen; nutze stattdessen die Kalender-Buttons".to_string(),
        "followedByFriends" => "Von Freunden gemerkt".to_string(),
        "followedByYou" => "Gemerkte Spiele".to_string(),
        "followedBy" => cat!("Von ", arg(a, 0), " gemerkt"),
        "followedByYouAnd" => cat!("Von dir und ", arg(a, 0), " gemerkt"),
        "noSharedGames" => "Noch keine gemeinsamen Spiele mit Wesen, denen du folgst.".to_string(),
        "followPeopleHint" => "Folge {people}, um eure gemeinsamen Spiele zu sehen.".to_string(),
        "noGamesOwn" => "Noch keine Spiele. Klick bei einem Spiel auf {bell}, um es dir zu merken.".to_string(),
        "noGamesOther" => "Hat sich noch keine Spiele gemerkt.".to_string(),
        "dateTba" => "Termin noch offen".to_string(),
        "liveNow" => "Jetzt live".to_string(),
        "showOlderEvents" => cat!("Ältere Events anzeigen (", arg(a, 0), ")"),
        "viewGrid" => "Karten".to_string(),
        "viewMonth" => "Monatskalender".to_string(),
        "gameDetails" => "Spieldetails".to_string(),
        "trailer" => "Trailer".to_string(),
        "screenshot" => "Screenshot".to_string(),
        "playTrailer" => cat!(arg(a, 0), " abspielen"),
        "viewOnIgdb" => "Auf IGDB ansehen".to_string(),
        "previousMedia" => "Zurück".to_string(),
        "nextMedia" => "Weiter".to_string(),
        "scrollBack" => "Zurückblättern".to_string(),
        "scrollForward" => "Weiterblättern".to_string(),
        "links" => "Links".to_string(),
        "linksStores" => "Erhältlich bei".to_string(),
        "linksCommunity" => "Folgen auf".to_string(),
        "linksOther" => "Mehr".to_string(),
        "pressKit" => "Pressekit".to_string(),
        "officialWebsite" => "Offizielle Website".to_string(),
        "noMedia" => "Noch keine Trailer oder Screenshots.".to_string(),
        "detailsUnavailable" => "Details sind gerade nicht verfügbar.".to_string(),
        "previousMonth" => "Vorheriger Monat".to_string(),
        "nextMonth" => "Nächster Monat".to_string(),
        "legendConfirmed" => "Bestätigtes Datum".to_string(),
        "legendEstimate" => "Für Monat/Jahr angekündigt".to_string(),
        "moreOnDay" => cat!("+", arg(a, 0), " weitere"),
        "hideOlderEvents" => "Ältere Events ausblenden".to_string(),
        "liveHint" => "Neue Enthüllungen erscheinen hier, sobald IGDB sie einträgt; die Seite aktualisiert sich jede Minute, bis die Show endet.".to_string(),
        "watchStream" => "Stream ansehen".to_string(),
        "shownInOrder" => "In gezeigter Reihenfolge".to_string(),
        "noGamesAnnounced" => "Für dieses Event sind noch keine Spiele angekündigt.".to_string(),
        "igdbListsNone" => "IGDB listet für dieses Event noch keine Spiele.".to_string(),
        "noEventsConfigured" => "IGDB ist noch nicht eingerichtet, deshalb gibt es keine Events.".to_string(),
        "noEvents" => "Keine aktuellen oder kommenden Events bei IGDB.".to_string(),
        "firstEventSync" => "Der erste Event-Abgleich mit IGDB läuft noch.".to_string(),
        "logInRequired" => "Anmeldung erforderlich".to_string(),
        "logInForReminders" => "Melde dich mit deinem SSO-Konto an, um Erinnerungen zu verwalten.".to_string(),
        "logInForPeople" => "Melde dich an, um zu sehen, wer hier noch Spiele verfolgt.".to_string(),
        "logInForProfiles" => "Melde dich mit deinem SSO-Konto an, um Profile zu sehen.".to_string(),
        "logInToFollow" => "Melde dich an, um Wesen zu folgen.".to_string(),
        "eventNotFound" => "Event nicht gefunden".to_string(),
        "eventUnknown" => "Dieses Event kennt der Server (noch) nicht.".to_string(),
        "admin" => "Admin".to_string(),
        "adminOnly" => "Nur für Admins".to_string(),
        "adminOnlyText" => "Diese Seite braucht die Rolle zur Realm-Verwaltung. Melde dich neu an, falls sich deine Rolle geändert hat.".to_string(),
        "notFound" => "Nicht gefunden".to_string(),
        "noSuchUser" => "Es gibt niemanden mit diesem Namen.".to_string(),
        "noSuchPage" => "Diese Seite gibt es nicht.".to_string(),
        "loginUnavailable" => "Anmeldung nicht möglich".to_string(),
        "ssoNotConfigured" => "Auf diesem Server ist kein SSO eingerichtet.".to_string(),
        "loginFailed" => "Anmeldung fehlgeschlagen".to_string(),
        "somethingWrong" => "Etwas ist schiefgelaufen".to_string(),
        "tryAgain" => "Bitte versuch es gleich noch einmal.".to_string(),
        "linkInvalid" => "Link ungültig".to_string(),
        "unsubscribeInvalid" => "Dieser Abmelde-Link ist ungültig oder gehört zu einer E-Mail-Adresse, die nicht mehr am Konto hinterlegt ist. Nutze den Link aus einer neueren Mail oder schalte die Mails unter „Erinnerungen“ ab.".to_string(),
        "unsubscribedTitle" => "Du hast die Mails abbestellt".to_string(),
        "turnMailsBackOn" => "Mails wieder einschalten".to_string(),
        "unsubscribeTitle" => "Release-Mails abbestellen".to_string(),
        "alreadyOff" => "Release-Mails sind schon aus für".to_string(),
        "stopMailsFor" => "Keine Mails mehr zu gemerkten Spielen, die morgen erscheinen, für".to_string(),
        "mailSubjectOne" => cat!("Erscheint morgen: ", arg(a, 0)),
        "mailSubjectMany" => cat!("Erscheinen morgen: ", arg(a, 0), " deiner gemerkten Spiele"),
        "mailReleasingTomorrow" => "Erscheint morgen,".to_string(),
        "mailUpcomingOne" => "Bald erhältlich".to_string(),
        "mailUpcomingMany" => "Bald erhältlich".to_string(),
        "mailPreheaderOne" => cat!(arg(a, 0), " erscheint morgen, ", arg(a, 1), "."),
        "mailPreheaderMany" => cat!(arg(a, 0), " deiner gemerkten Spiele erscheinen morgen, ", arg(a, 1), "."),
        "mailManage" => "Erinnerungen verwalten".to_string(),
        "mailWhy" => "Du bekommst diese Mail, weil du auf {site} eine Erinnerung gesetzt hast.".to_string(),
        "unsubscribedText" => cat!(arg(a, 0), " bekommt keine Release-Mails mehr. Deine Erinnerungen und dein Kalender-Feed bleiben, wie sie sind."),
        "startsIn" => match int(a, 0) {
            0 => "Heute".to_string(),
            1 => "Morgen".to_string(),
            d => format!("In {d} Tagen"),
        },
        _ => en(key, a),
    }
}

const MONTHS_LONG_EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const WEEKDAYS_LONG_EN: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const WEEKDAYS_SHORT_EN: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS_SHORT_DE: [&str; 12] = ["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.", "Dez."];
const MONTHS_SHORT_DE_ALONE: [&str; 12] = ["Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez"];
const MONTHS_LONG_DE: [&str; 12] = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];
const WEEKDAYS_LONG_DE: [&str; 7] = ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"];
const WEEKDAYS_SHORT_DE: [&str; 7] = ["So.", "Mo.", "Di.", "Mi.", "Do.", "Fr.", "Sa."];
const WEEKDAYS_ALONE_DE: [&str; 7] = ["So", "Mo", "Di", "Mi", "Do", "Fr", "Sa"];

fn wd(w: Weekday) -> usize {
    w.num_days_from_sunday() as usize
}

/// translator(locale) of i18n.js
#[derive(Clone, Copy)]
pub struct Translator {
    pub locale: &'static str,
    de: bool,
}

pub fn translator(locale: &str) -> Translator {
    if locale == "de" { Translator { locale: "de", de: true } } else { Translator { locale: "en", de: false } }
}

impl Translator {
    pub fn t(&self, key: &str, a: &[A]) -> String {
        if self.de { de(key, a) } else { en(key, a) }
    }

    pub fn s(&self, key: &str) -> String {
        self.t(key, &[])
    }

    pub fn day_label(&self, day: &str, today: &str) -> String {
        if day == today {
            return (if self.de { "Heute" } else { "Today" }).to_string();
        }
        if day == add_days(today, 1) {
            return (if self.de { "Morgen" } else { "Tomorrow" }).to_string();
        }
        if day == add_days(today, -1) {
            return (if self.de { "Gestern" } else { "Yesterday" }).to_string();
        }
        let d = parse_day(day);
        let m = d.month0() as usize;
        if self.de {
            format!("{}, {}. {}", WEEKDAYS_LONG_DE[wd(d.weekday())], d.day(), MONTHS_SHORT_DE[m])
        } else {
            format!("{}, {} {}", WEEKDAYS_LONG_EN[wd(d.weekday())], MONTHS_SHORT_EN[m], d.day())
        }
    }

    pub fn short_day_label(&self, day: &str) -> String {
        let d = parse_day(day);
        let m = d.month0() as usize;
        if self.de {
            format!("{}. {}", d.day(), MONTHS_SHORT_DE[m])
        } else {
            format!("{} {}{}", MONTHS_SHORT_EN[m], d.day(), ordinal_suffix(d.day()))
        }
    }

    pub fn estimate_label(&self, precision: &str, day: &str, with_year: bool) -> String {
        if !self.de {
            return estimate_label_en(precision, day, with_year);
        }
        let year = &day[0..4];
        let m = atoi(&day[5..7]);
        match precision {
            "month" if with_year => format!("Vsl. {} {}", MONTHS_SHORT_DE[(m - 1) as usize], year),
            "month" => format!("Vsl. {}", MONTHS_SHORT_DE_ALONE[(m - 1) as usize]),
            "quarter" => format!("Vsl. Q{}{}", ceil_div3(m), if with_year { format!(" {year}") } else { String::new() }),
            "year" => format!("Vsl. {year}"),
            _ => String::new(),
        }
    }

    pub fn long_date(&self, day: &str) -> String {
        let d = parse_day(day);
        let m = d.month0() as usize;
        if self.de {
            format!("{}, {}. {} {}", WEEKDAYS_LONG_DE[wd(d.weekday())], d.day(), MONTHS_LONG_DE[m], d.year())
        } else {
            format!("{}, {} {}, {}", WEEKDAYS_LONG_EN[wd(d.weekday())], MONTHS_LONG_EN[m], d.day(), d.year())
        }
    }

    /// Europe/Berlin; end 0 = none
    pub fn event_span(&self, start: i64, end: i64) -> String {
        let t = berlin(start);
        let m = t.month0() as usize;
        let date = if self.de {
            format!("{}, {}. {} {}", WEEKDAYS_SHORT_DE[wd(t.weekday())], t.day(), MONTHS_SHORT_DE[m], t.year())
        } else {
            format!("{}, {} {} {}", WEEKDAYS_SHORT_EN[wd(t.weekday())], MONTHS_SHORT_EN[m], t.day(), t.year())
        };
        let mut out = format!("{}: {}", date, hour_minute(start));
        if end != 0 {
            out.push_str(" – ");
            out.push_str(&hour_minute(end));
        }
        out
    }

    pub fn weekday_short(&self, day: &str) -> &'static str {
        let w = wd(parse_day(day).weekday());
        if self.de { WEEKDAYS_ALONE_DE[w] } else { WEEKDAYS_SHORT_EN[w] }
    }

    /// monthYear for a UTC month key ("2026-12")
    pub fn month_year_utc(&self, key: &str) -> String {
        let m = atoi(&key[5..7]) as usize - 1;
        let names = if self.de { &MONTHS_LONG_DE } else { &MONTHS_LONG_EN };
        format!("{} {}", names[m], &key[0..4])
    }

    pub fn month_year_berlin(&self, unix: i64) -> String {
        let t = berlin(unix);
        let names = if self.de { &MONTHS_LONG_DE } else { &MONTHS_LONG_EN };
        format!("{} {}", names[t.month0() as usize], t.year())
    }
}
