//! Opt-in diagnostics. Never record queries, paths or selected text.
pub(super) fn init() {
    let Ok(value) = std::env::var("KEYRA_LOG") else {
        return;
    };
    let Ok(level) = value.parse::<tracing::level_filters::LevelFilter>() else {
        return;
    };
    let _ = tracing_subscriber::fmt()
        .with_max_level(level)
        .with_writer(std::io::stderr)
        .with_thread_names(true)
        .with_ansi(false)
        .compact()
        .try_init();
    tracing::debug!("Keyra started");
}
