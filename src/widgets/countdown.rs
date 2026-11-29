pub fn format_countdown(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    let seconds = seconds % 60;
    format!("{days:02}d {hours:02}:{minutes:02}:{seconds:02}")
}

#[cfg(test)]
mod tests {
    use super::format_countdown;

    #[test]
    fn formats_days_and_clamps_past_targets() {
        assert_eq!(format_countdown(176_461), "02d 01:01:01");
        assert_eq!(format_countdown(-3), "00d 00:00:00");
    }
}
