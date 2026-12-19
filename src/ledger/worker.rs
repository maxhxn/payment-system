use std::time::Duration;

use sqlx::PgPool;
use tokio::time::{Instant, MissedTickBehavior, interval, interval_at};

use crate::ledger::ledger::{reconcile, snapshot};

pub async fn ledger_worker(pool: PgPool) {
    // setting timer for reconciler 1 hours
    let mut reconcile_tick = interval(Duration::from_secs(60 * 60));
    reconcile_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);

    // setting timer for snapshots
    let day = Duration::from_secs(24 * 60 * 60);
    let mut snapshot_tick = interval_at(Instant::now() + day, day);
    snapshot_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            biased; // reconcile first if both are due at the same moment

            _ = reconcile_tick.tick() => {
                match reconcile(&pool).await {
                    Ok(()) => println!("reconcile ok"),
                    Err(e) => eprintln!("reconcile FAILED: {:?}", e),
                }
            }
            _ = snapshot_tick.tick() => {
                match snapshot(&pool).await {
                    Ok(n) => println!("snapshot written, rows: {}", n),
                    Err(e) => eprintln!("snapshot failed, {:?}", e),
                }
            }
        }
    }
}
