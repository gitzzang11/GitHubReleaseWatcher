//! Short Korean texts for times and settings.

use chrono::{DateTime, FixedOffset, Local};

pub fn relative_time(now: DateTime<FixedOffset>, at: DateTime<FixedOffset>) -> String {
    let elapsed = now - at;
    if elapsed.num_seconds() < 45 {
        "방금 전".to_owned()
    } else if elapsed.num_minutes() < 60 {
        format!("{}분 전", elapsed.num_minutes().max(1))
    } else if elapsed.num_hours() < 24 {
        format!("{}시간 전", elapsed.num_hours())
    } else {
        at.with_timezone(&Local)
            .format("%-m월 %-d일 %H:%M")
            .to_string()
    }
}

pub fn interval(minutes: u32) -> String {
    if minutes >= 60 && minutes.is_multiple_of(60) {
        format!("{}시간", minutes / 60)
    } else {
        format!("{minutes}분")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeDelta;

    #[test]
    fn describes_how_long_ago() {
        let now = Local::now().fixed_offset();
        let ago = |seconds| relative_time(now, now - TimeDelta::seconds(seconds));
        assert_eq!(ago(44), "방금 전");
        assert_eq!(ago(50), "1분 전");
        assert_eq!(ago(59 * 60 + 59), "59분 전");
        assert_eq!(ago(3 * 3600), "3시간 전");
        assert!(ago(25 * 3600).contains("월 "));
        assert_eq!(
            (interval(30), interval(180)),
            ("30분".into(), "3시간".into())
        );
    }
}
