use std::fmt::Write;

pub fn percent(out: &mut String, value: f32) {
    let _ = write!(out, "{value:.1}%");
}

/// Bytes as MB or GB, the way Task Manager shows memory.
pub fn size(out: &mut String, bytes: u64) {
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1024.0 {
        let _ = write!(out, "{:.1} GB", mb / 1024.0);
    } else {
        let _ = write!(out, "{mb:.1} MB");
    }
}

pub fn rate(out: &mut String, bytes_per_sec: u64) {
    let b = bytes_per_sec as f64;
    if b >= 1_048_576.0 {
        let _ = write!(out, "{:.1} MB/s", b / 1_048_576.0);
    } else {
        let _ = write!(out, "{:.0} KB/s", b / 1024.0);
    }
}

pub fn size_string(bytes: u64) -> String {
    let mut s = String::new();
    size(&mut s, bytes);
    s
}

pub fn rate_string(bytes_per_sec: u64) -> String {
    let mut s = String::new();
    rate(&mut s, bytes_per_sec);
    s
}

pub fn duration(seconds: u64) -> String {
    format!("{}:{:02}:{:02}:{:02}", seconds / 86400, seconds / 3600 % 24, seconds / 60 % 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes_rates_and_time() {
        assert_eq!(size_string(1_572_864), "1.5 MB");
        assert_eq!(size_string(3 * 1_073_741_824), "3.0 GB");
        assert_eq!(rate_string(2048), "2 KB/s");
        assert_eq!(rate_string(5 * 1_048_576), "5.0 MB/s");
        assert_eq!(duration(90_061), "1:01:01:01");
    }
}
