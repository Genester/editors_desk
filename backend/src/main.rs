use editors_desk_backend::{config::Config, init_state, jobs, router};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,editors_desk_backend=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = Config::from_env();
    tracing::info!(
        data_dir = %config.data_dir.display(),
        host = %config.host,
        port = config.port,
        "starting Editors' Desk"
    );

    if let Some(address) = config.exposed_on() {
        tracing::warn!(
            address,
            "other devices on the network can open this app, and it has no login; \
             anyone who can reach it can read and change every document"
        );
    }

    let state = init_state(config.clone())
        .await
        .expect("failed to initialise application state");
    jobs::spawn_worker(state.clone());

    let addr = format!("{}:{}", config.host, config.port);
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|error| panic!("failed to bind {addr}: {error}"));
    tracing::info!("listening on http://{addr}");

    axum::serve(listener, router(state))
        .await
        .expect("server error");
}
