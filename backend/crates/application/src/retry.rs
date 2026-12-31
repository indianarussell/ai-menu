use std::{future::Future, time::Duration};

use domain::RepoError;
use rand::Rng;

const RETRIES: u32 = 3;

/// Runs a whole transaction again after a deadlock or busy error, up to three
/// more times. Version conflicts are not retried here: the caller has to
/// reload and decide whether the change still makes sense.
pub async fn on_busy<T, F, Fut>(mut attempt: F) -> Result<T, RepoError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, RepoError>>,
{
    for round in 0..RETRIES {
        match attempt().await {
            Err(RepoError::Busy) => {
                tracing::debug!(round, "database busy, trying again");
                tokio::time::sleep(wait(round + 1)).await;
            }
            done => return done,
        }
    }
    attempt().await
}

/// A random pause that doubles with each attempt, starting at 1.
pub(crate) fn wait(attempt: u32) -> Duration {
    let ceiling = 10_u64 << attempt.min(6);
    Duration::from_millis(rand::rng().random_range(ceiling / 2..=ceiling))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[tokio::test]
    async fn gives_up_after_three_retries() {
        let calls = AtomicU32::new(0);
        let result: Result<(), _> = on_busy(|| async {
            calls.fetch_add(1, Ordering::Relaxed);
            Err(RepoError::Busy)
        })
        .await;
        assert!(matches!(result, Err(RepoError::Busy)));
        assert_eq!(calls.load(Ordering::Relaxed), 4);
    }

    #[tokio::test]
    async fn a_version_conflict_is_returned_at_once() {
        let calls = AtomicU32::new(0);
        let result: Result<(), _> = on_busy(|| async {
            calls.fetch_add(1, Ordering::Relaxed);
            Err(RepoError::VersionConflict)
        })
        .await;
        assert!(matches!(result, Err(RepoError::VersionConflict)));
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
}
