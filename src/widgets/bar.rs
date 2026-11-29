pub fn text_bar(percent: usize, width: usize) -> String {
    let filled = (percent.min(100) * width + 50) / 100;
    format!(
        "{}{}",
        "█".repeat(filled),
        "░".repeat(width.saturating_sub(filled))
    )
}
