use std::net::SocketAddr;

use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

use throttle::config::Config;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let config = Config::from_env();
    tracing::info!(
        host = %config.host,
        port = %config.port,
        algorithm = ?config.algorithm,
        max_tokens = config.bucket_max_tokens,
        refill_rate = config.bucket_refill_rate,
        window_size_secs = config.window_size_secs,
        "Starting server"
    );

    let addr = format!("{}:{}", config.host, config.port);
    let (app, _) = throttle::build_app(config).await?;

    let listener = TcpListener::bind(&addr).await?;
    tracing::info!("Listening on {addr}");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;

    Ok(())
}
