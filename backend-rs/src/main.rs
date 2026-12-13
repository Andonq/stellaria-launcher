use stellaria_backend::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "stellaria_backend=info,tower_http=warn,axum=warn".into()),
        )
        .init();

    let state = AppState::init()?;
    let addr = format!("{}:{}", state.cfg.host, state.cfg.port);
    let app = stellaria_backend::build_router(state);

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("Stellaria backend listening on http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}