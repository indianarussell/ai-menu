//! Counts SQL statements per request. Prisma Postgres bills by statement, and
//! every round trip crosses a network, so the number is worth watching.

use std::{
    future::Future,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};

tokio::task_local! {
    static COUNT: Arc<AtomicU32>;
}

/// Runs a future and returns how many statements it sent, `BEGIN` and
/// `COMMIT` included.
pub async fn measure<F: Future>(work: F) -> (F::Output, u32) {
    let count = Arc::new(AtomicU32::new(0));
    let output = COUNT.scope(Arc::clone(&count), work).await;
    (output, count.load(Ordering::Relaxed))
}

pub(crate) fn add(statements: u32) {
    // Outside a measured request there is nothing to count.
    let _ = COUNT.try_with(|count| count.fetch_add(statements, Ordering::Relaxed));
}
