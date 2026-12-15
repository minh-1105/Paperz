//! One run per key at a time, the newest winning (`paperz_pipeline::latest`).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use paperz_pipeline::latest::Latest;
use tokio::time::sleep;

#[tokio::test]
async fn later_run_supersedes() {
    let latest = Arc::new(Latest::default());
    let first = {
        let latest = latest.clone();
        tokio::spawn(async move {
            latest
                .run("p", async {
                    sleep(Duration::from_secs(30)).await;
                    1
                })
                .await
        })
    };
    sleep(Duration::from_millis(50)).await;
    let second = latest.run("p", async { 2 }).await;
    assert_eq!(second, Some(2));
    let first = tokio::time::timeout(Duration::from_secs(5), first)
        .await
        .unwrap_or_else(|_| panic!("the first run was not stopped"))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(first, None);
}

struct Leave(Arc<AtomicUsize>);

impl Drop for Leave {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

#[tokio::test]
async fn runs_with_one_key_do_not_overlap() {
    let latest = Arc::new(Latest::default());
    let inside = Arc::new(AtomicUsize::new(0));
    let most = Arc::new(AtomicUsize::new(0));
    let mut handles = Vec::new();
    for _ in 0..5 {
        let (latest, inside, most) = (latest.clone(), inside.clone(), most.clone());
        handles.push(tokio::spawn(async move {
            latest
                .run("p", async {
                    let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(now, Ordering::SeqCst);
                    // Leaves even when the run is stopped (its future dropped).
                    let _leave = Leave(inside.clone());
                    sleep(Duration::from_millis(20)).await;
                })
                .await
        }));
        tokio::task::yield_now().await;
    }
    let mut finished = 0;
    for h in handles {
        if h.await.unwrap_or_else(|e| panic!("{e}")).is_some() {
            finished += 1;
        }
    }
    assert_eq!(most.load(Ordering::SeqCst), 1);
    assert!(finished >= 1, "the last run must finish");
}

#[tokio::test]
async fn other_keys_run_together() {
    let latest = Arc::new(Latest::default());
    let a = {
        let latest = latest.clone();
        tokio::spawn(async move {
            latest
                .run("a", async {
                    sleep(Duration::from_millis(200)).await;
                    "a"
                })
                .await
        })
    };
    sleep(Duration::from_millis(20)).await;
    assert_eq!(latest.run("b", async { "b" }).await, Some("b"));
    assert_eq!(a.await.unwrap_or_else(|e| panic!("{e}")), Some("a"));
}
