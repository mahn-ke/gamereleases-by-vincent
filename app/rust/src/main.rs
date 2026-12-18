// main.js: configuration from the environment, the database in DATA_DIR, the HTTP server on PORT
// and the background jobs (IGDB sync, event sync, popularity refresh, release mails)

use gamereleases::{build, clock, config::Config};

#[tokio::main]
async fn main() {
    clock::init_from_env();
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    let services = match build(config.clone()) {
        Ok(s) => s,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    let auth = services.app.auth.clone();
    if !auth.configured() {
        eprintln!("SSO is not configured (OAUTH_URL / OAUTH_CLIENT_ID / OAUTH_CLIENT_SECRET); login is disabled");
    } else {
        tokio::spawn(async move {
            if let Err(error) = auth.provider().await {
                eprintln!("SSO discovery failed; retrying on next login: {error}");
            }
        });
    }
    let listener = match tokio::net::TcpListener::bind(("::", config.port)).await {
        Ok(l) => l,
        Err(_) => tokio::net::TcpListener::bind(("0.0.0.0", config.port)).await.unwrap_or_else(|e| {
            eprintln!("Cannot listen on port {}: {e}", config.port);
            std::process::exit(1);
        }),
    };
    println!("Listening on :{} as {}", config.port, config.base_url);
    let mut jobs = vec![services.sync.start(), services.popscore.start()];
    jobs.extend(services.events.start());
    jobs.extend(services.notifier.start());

    let server = axum::serve(listener, gamereleases::server::router(services.app.clone())).with_graceful_shutdown(shutdown_signal());
    if let Err(error) = server.await {
        eprintln!("Server error: {error}");
    }
    // Like shutdown() in main.js: stop the timers, cancel the popularity refresh, let running syncs finish
    for job in jobs {
        job.abort();
    }
    services.popscore.stop().await;
    let _sync = services.sync.run_lock.lock().await;
    let _events = services.events.run_lock.lock().await;
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
