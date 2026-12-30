use std::io::IsTerminal;

use tracing_subscriber::EnvFilter;

/// Logs to standard output. `RUST_LOG` overrides the default level.
pub fn init() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn,sea_orm_migration=warn"));
    // Fails only if a logger is already set, which is fine in tests.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        // Colour codes are unreadable in a hosted log viewer.
        .with_ansi(std::io::stdout().is_terminal())
        .try_init();
}
