//! GLib-safe hop onto the dedicated Tokio runtime (Issue #2).
//!
//! GTK drives futures with `glib::spawn_future_local`. That loop has no
//! Tokio reactor. `reqwest` (async) and `tokio::spawn` / `tokio::time`
//! panic with "there is no reactor running" if they run there.
//!
//! Search Pack (the original crash in
//! `asx_search_pack::run_query`) uses `reqwest::blocking` on a worker
//! thread. Other UI-thread HTTP uses this module: spawn the future on
//! [`crate::cloud::runtime`] and await a oneshot back on GLib.
//! The oneshot receiver does not need a reactor.

use std::future::Future;
use std::time::Duration;

/// Run `fut` on the dedicated runtime. Await this from GLib.
pub async fn on_runtime<T: Send + 'static>(
    fut: impl Future<Output = T> + Send + 'static,
) -> Result<T, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    crate::cloud::spawn(async move {
        let _ = tx.send(fut.await);
    });
    rx.await.map_err(|_| "asx-net worker dropped".into())
}

/// Fire-and-forget on the dedicated runtime. Safe from the GTK thread.
pub fn spawn<F>(fut: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    crate::cloud::spawn(fut)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gtk_thread_has_no_tokio_handle() {
        assert!(
            tokio::runtime::Handle::try_current().is_err(),
            "lib tests must not inherit a Tokio context"
        );
    }

    #[test]
    fn tokio_sleep_without_runtime_panics() {
        // Same panic as Issue #2 (reqwest::send → tokio::time::sleep).
        let panicked = std::panic::catch_unwind(|| {
            tokio::runtime::Handle::current();
        });
        assert!(panicked.is_err());
    }

    #[test]
    fn dedicated_runtime_sleeps_without_current_handle() {
        assert!(tokio::runtime::Handle::try_current().is_err());
        let (tx, rx) = std::sync::mpsc::channel();
        spawn(async move {
            tokio::time::sleep(Duration::from_millis(1)).await;
            let _ = tx.send(());
        });
        rx.recv_timeout(Duration::from_secs(2))
            .expect("asx-net runtime should complete tokio::time::sleep");
    }

    #[test]
    fn on_runtime_from_thread_without_tokio() {
        assert!(tokio::runtime::Handle::try_current().is_err());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            crate::cloud::runtime().block_on(async move {
                let n = on_runtime(async {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                    7u8
                })
                .await
                .expect("oneshot");
                let _ = tx.send(n);
            });
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), 7);
    }
}
