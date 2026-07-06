use jiff::Timestamp;
use my_axum::core::r#async::cron::ScheduledJob::*;

#[test]
fn jobs_follow_utc_boundaries_and_do_not_repeat_the_current_tick() {
    let now: Timestamp = "2026-12-27T19:29:59.999Z".parse().unwrap();
    let half_hour = CleanupPendingUploads.next_run(now);
    let hour = CleanupExpiredToken.next_run(now);
    assert_eq!(half_hour.to_string(), "2026-12-27T19:30:00Z");
    assert_eq!(hour.to_string(), "2026-12-27T20:00:00Z");
    assert_eq!(BackupDatabase.next_run(now), hour);
    assert_eq!(
        BackupDatabase.next_run(hour).to_string(),
        "2026-12-28T20:00:00Z"
    );
    assert_eq!(
        CleanupPendingUploads.next_run(half_hour).to_string(),
        "2026-12-27T20:30:00Z"
    );
}
