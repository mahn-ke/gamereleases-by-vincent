
create table if not exists users (
    id integer primary key,
    sub text not null unique,
    username text not null unique,
    email text,
    name text,
    ics_token text not null,
    email_notifications integer not null default 1,
    -- when the email was last taken from an SSO ID token
    email_synced_at integer,
    created_at integer not null
);
create table if not exists sessions (
    id text primary key,
    user_id integer not null references users(id) on delete cascade,
    id_token text,
    expires_at integer not null
);
create table if not exists login_states (
    state text primary key,
    verifier text not null,
    return_to text,
    silent integer not null default 0,
    created_at integer not null
);
create table if not exists games (
    id integer primary key,
    name text not null,
    slug text,
    url text,
    cover_image_id text,
    art_image_id text,
    video_id text,
    hypes integer not null default 0,
    updated_at integer not null
);
create table if not exists releases (
    game_id integer not null references games(id) on delete cascade,
    -- exact release day, or the last day of the period for tentative dates
    day text not null,
    platform text not null,
    precision text not null default 'day' check (precision in ('day', 'month', 'quarter', 'year')),
    primary key (game_id, day, platform, precision)
);
create index if not exists releases_day on releases(day);
create table if not exists reminders (
    user_id integer not null references users(id) on delete cascade,
    game_id integer not null references games(id) on delete cascade,
    created_at integer not null,
    primary key (user_id, game_id)
);
-- reminder counts per game (every card); the primary key starts with user_id
create index if not exists reminders_game on reminders(game_id);
create table if not exists notifications (
    user_id integer not null references users(id) on delete cascade,
    game_id integer not null,
    day text not null,
    sent_at integer not null,
    primary key (user_id, game_id, day)
);
create table if not exists meta (
    key text primary key,
    value text
);
create table if not exists user_platform_preferences (
    user_id integer not null references users(id) on delete cascade,
    platform text not null,
    enabled integer not null check(enabled in (0, 1)),
    primary key(user_id, platform)
);
create table if not exists follows (
    follower_id integer not null references users(id) on delete cascade,
    followee_id integer not null references users(id) on delete cascade,
    created_at integer not null,
    primary key (follower_id, followee_id),
    check (follower_id != followee_id)
);
-- Configured default follows (DEFAULT_FOLLOWS) are applied once per pair, so an unfollow sticks
create table if not exists default_follows_applied (
    follower text not null,
    followee text not null,
    applied_at integer not null,
    primary key (follower, followee)
);
-- Showcase events from IGDB (The Game Awards, Summer Game Fest, Directs, ...)
create table if not exists events (
    id integer primary key,
    name text not null,
    slug text not null,
    description text,
    logo_image_id text,
    start_time integer,
    end_time integer,
    time_zone text,
    live_stream_url text,
    igdb_updated_at integer,
    refreshed_at integer not null
);
create unique index if not exists events_slug on events(slug);
-- Games shown at an event, in airing order, with the trailer shown there
create table if not exists event_games (
    event_id integer not null references events(id) on delete cascade,
    game_id integer not null references games(id) on delete cascade,
    position integer not null,
    video_id text,
    primary key (event_id, game_id)
);
-- Summary and media shown in the game modal, fetched from IGDB on first view
create table if not exists game_details (
    game_id integer primary key references games(id) on delete cascade,
    details text not null,
    fetched_at integer not null
);
create table if not exists game_popularity (
    game_id integer primary key references games(id) on delete cascade,
    visits real not null,
    want_to_play real not null,
    refreshed_at text not null
);
