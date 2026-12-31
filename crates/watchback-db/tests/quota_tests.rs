use chrono::{TimeZone, Utc};
use watchback_core::schema::VoiceKind;
use watchback_db::quota::{
    check_and_count, count_live_minutes, pick_voice_kind, Limits, QuotaWindow, VoiceFlags,
};
use watchback_db::TempWatchbackDb;

#[test]
fn hourly_and_pacific_daily_quota_counters() {
    let tmp = TempWatchbackDb::new().unwrap();
    let db = tmp.db();

    let t1 = Utc.with_ymd_and_hms(2027, 1, 2, 18, 15, 0).unwrap();
    for i in 1..=10 {
        let res = check_and_count(db, "sessions:ip:h1", 10, QuotaWindow::Hour, t1, 1).unwrap();
        assert!(res.ok);
        assert_eq!(res.count, i);
    }
    let eleventh = check_and_count(db, "sessions:ip:h1", 10, QuotaWindow::Hour, t1, 1).unwrap();
    assert!(!eleventh.ok);
    assert_eq!(eleventh.count, 10);

    // Next hour resets
    let t2 = Utc.with_ymd_and_hms(2027, 1, 2, 19, 0, 1).unwrap();
    let next_hour = check_and_count(db, "sessions:ip:h1", 10, QuotaWindow::Hour, t2, 1).unwrap();
    assert!(next_hour.ok);
    assert_eq!(next_hour.count, 1);

    // Pacific-time day boundary: 07:59 UTC in January (PST = UTC-8) is still 23:59 previous PT day;
    // 08:00 UTC is 00:00 next PT day.
    let before_pt_midnight = Utc.with_ymd_and_hms(2027, 1, 3, 7, 59, 0).unwrap();
    let after_pt_midnight = Utc.with_ymd_and_hms(2027, 1, 3, 8, 0, 0).unwrap();
    assert!(
        check_and_count(db, "teach:ip:h1", 1, QuotaWindow::Day, before_pt_midnight, 1)
            .unwrap()
            .ok
    );
    assert!(
        !check_and_count(db, "teach:ip:h1", 1, QuotaWindow::Day, before_pt_midnight, 1)
            .unwrap()
            .ok
    );
    assert!(
        check_and_count(db, "teach:ip:h1", 1, QuotaWindow::Day, after_pt_midnight, 1)
            .unwrap()
            .ok
    );
}

#[test]
fn pick_voice_kind_enforces_flags_daily_minutes_and_per_ip_live_cap() {
    let tmp = TempWatchbackDb::new().unwrap();
    let db = tmp.db();
    let limits = Limits::default();
    let now = Utc.with_ymd_and_hms(2027, 1, 2, 20, 0, 0).unwrap();

    // LIVE_ENABLED=false -> clips
    let disabled = VoiceFlags {
        live: false,
        duplex: false,
    };
    assert_eq!(
        pick_voice_kind(db, VoiceKind::Live, "ip_a", &disabled, &limits, now).unwrap(),
        VoiceKind::Clips
    );

    // want=duplex with DUPLEX_ENABLED=false & LIVE_ENABLED=true -> live
    let live_only = VoiceFlags {
        live: true,
        duplex: false,
    };
    assert_eq!(
        pick_voice_kind(db, VoiceKind::Duplex, "ip_a", &live_only, &limits, now).unwrap(),
        VoiceKind::Live
    );

    // 4 live sessions per IP/hour succeed (ip_a already used 1 above), 5th degrades to clips
    for _ in 0..3 {
        assert_eq!(
            pick_voice_kind(db, VoiceKind::Live, "ip_a", &live_only, &limits, now).unwrap(),
            VoiceKind::Live
        );
    }
    assert_eq!(
        pick_voice_kind(db, VoiceKind::Live, "ip_a", &live_only, &limits, now).unwrap(),
        VoiceKind::Clips
    );

    // Daily live minutes reaching 180 degrades a fresh IP to clips
    count_live_minutes(db, 180, now).unwrap();
    assert_eq!(
        pick_voice_kind(db, VoiceKind::Live, "ip_b", &live_only, &limits, now).unwrap(),
        VoiceKind::Clips
    );
}
