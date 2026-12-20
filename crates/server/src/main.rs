use anyhow::{Context, Result};
use recall_config::Config;
use recall_server::{App, router, settings::Settings};
use recall_storage::check_format;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().init();
    let settings = Settings::from_env()?;
    let config = Config::from_env()?;
    let store = config.store()?;
    check_format(&*store).await?;
    let (listen, origin) = (settings.listen, settings.origin.clone());
    let app = App::new(settings, store, &config.project.clone(), move |project| {
        config.cache(project)
    })
    .await?;
    if let Some(link) = app.setup_link().await? {
        tracing::warn!("no administrator yet, open this link to become one: {link}");
    }
    tokio::spawn(app.clone().maintain());
    let listener = tokio::net::TcpListener::bind(listen)
        .await
        .with_context(|| format!("cannot listen on {listen}"))?;
    tracing::info!("open {origin}");
    axum::serve(listener, router(app))
        .with_graceful_shutdown(stopped())
        .await?;
    Ok(())
}

/// Ctrl+C in a terminal, or the signal that systemd and hosting platforms send.
async fn stopped() {
    let interrupt = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminate) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = interrupt => {}
                _ = terminate.recv() => {}
            }
            return;
        }
    }
    drop(interrupt.await);
}
