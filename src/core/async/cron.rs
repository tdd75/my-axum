use jiff::Timestamp;
use tokio::time::{Duration, sleep};

use super::{TaskType, messaging::MessageProducer, publish_task};
use crate::config::setting::MessageType;

#[derive(Clone, Copy, Debug)]
pub enum ScheduledJob {
    CleanupExpiredToken,
    CleanupPendingUploads,
    BackupDatabase,
}

impl ScheduledJob {
    /// First UTC boundary strictly after now, independent of worker startup time.
    pub fn next_run(self, now: Timestamp) -> Timestamp {
        let (period, offset) = match self {
            Self::CleanupExpiredToken => (3600, 0),
            Self::CleanupPendingUploads => (3600, 30 * 60),
            // 03:00 Vietnam time is 20:00 UTC on the preceding day.
            Self::BackupDatabase => (24 * 3600, 20 * 3600),
        };
        let elapsed = (now.as_second() - offset).rem_euclid(period);
        Timestamp::from_second(now.as_second() - elapsed + period).unwrap()
    }

    async fn run(self, producer: &dyn MessageProducer) {
        loop {
            let next = self.next_run(Timestamp::now());
            // Recheck wall time after clock changes or suspend.
            while let Ok(delay) = Duration::try_from(next.duration_since(Timestamp::now())) {
                sleep(delay.min(Duration::from_secs(60))).await;
            }

            let task = match self {
                Self::CleanupExpiredToken => TaskType::CleanupExpiredToken,
                Self::CleanupPendingUploads => TaskType::CleanupPendingUploads,
                Self::BackupDatabase => TaskType::BackupDatabase,
            };
            if let Err(error) =
                publish_task(producer, task, Some(MessageType::Tasks.as_ref())).await
            {
                tracing::error!(?self, %error, "Failed to publish scheduled task");
            }
        }
    }
}

pub async fn run(producer: &dyn MessageProducer, backup_enabled: bool) {
    tokio::join!(
        ScheduledJob::CleanupExpiredToken.run(producer),
        ScheduledJob::CleanupPendingUploads.run(producer),
        async {
            if backup_enabled {
                ScheduledJob::BackupDatabase.run(producer).await;
            }
        }
    );
}
