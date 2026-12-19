use jiff::Timestamp;

pub(crate) fn format_timestamp(time: Timestamp) -> String {
    time.strftime("%Y-%m-%d %H:%M UTC").to_string()
}
