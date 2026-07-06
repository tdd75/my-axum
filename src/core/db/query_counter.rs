use std::{
    cell::Cell,
    future::Future,
    time::{Duration, Instant},
};

tokio::task_local! {
    static QUERIES: QueryStats;
}

#[derive(Default)]
struct QueryStats {
    count: Cell<usize>,
    elapsed: Cell<Duration>,
}

pub async fn scope<F>(future: F) -> F::Output
where
    F: Future,
{
    QUERIES.scope(QueryStats::default(), future).await
}

pub fn increment() {
    let _ = QUERIES.try_with(|stats| {
        stats.count.set(stats.count.get().saturating_add(1));
    });
}

pub fn current() -> usize {
    QUERIES
        .try_with(|stats| stats.count.get())
        .unwrap_or_default()
}

pub fn sql_time() -> Duration {
    QUERIES
        .try_with(|stats| stats.elapsed.get())
        .unwrap_or_default()
}

pub(super) struct QueryTimer(Instant);

pub(super) fn start_query() -> QueryTimer {
    increment();
    QueryTimer(Instant::now())
}

impl Drop for QueryTimer {
    fn drop(&mut self) {
        let _ = QUERIES.try_with(|stats| {
            stats
                .elapsed
                .set(stats.elapsed.get().saturating_add(self.0.elapsed()));
        });
    }
}
