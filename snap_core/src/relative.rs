use std::time::{SystemTime, UNIX_EPOCH};

pub fn relative_time(created_or_updated: i64, now: i64) -> String {
    let seconds = (now - created_or_updated).max(0);
    match seconds {
        0..=59 => "just now".to_owned(),
        60..=3599 => format!("{}m", seconds / 60),
        3600..=86399 => format!("{}h", seconds / 3600),
        86400..=604799 => format!("{}d", seconds / 86400),
        604800..=2419199 => format!("{}w", seconds / 604800),
        _ => format!("{}mo", seconds / 2592000),
    }
}

pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_relative_time() {
        assert_eq!(relative_time(100, 100), "just now");
        assert_eq!(relative_time(100, 400), "5m");
        assert_eq!(relative_time(100, 3700), "1h");
        assert_eq!(relative_time(100, 173800), "2d");
        assert_eq!(relative_time(100, 605200), "1w");
        assert_eq!(relative_time(100, 5_184_100), "2mo");
    }
}
