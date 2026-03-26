use std::time::{SystemTime, UNIX_EPOCH};

/// Generate a simple unique ID based on the current time.
/// Combines seconds and sub-second nanoseconds, zero-padded, to reduce
/// collision risk for calls within the same second.
pub fn new_id() -> String {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{:016x}{:09x}", duration.as_secs(), duration.subsec_nanos())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_id_not_empty() {
        let id = new_id();
        assert!(!id.is_empty());
    }

    #[test]
    fn test_new_id_unique() {
        let id1 = new_id();
        let id2 = new_id();
        assert_ne!(id1, id2);
    }
}
