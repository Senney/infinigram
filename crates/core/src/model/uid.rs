//! New text ids.

/// A new text id: `n`, the time, and five letters that start at a random place. Copying thousands of boxes takes less
/// than a millisecond, so the letters are counted: they only repeat after 60 million ids.
pub fn uid() -> String {
    use std::hash::{BuildHasher, RandomState};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    const ALL: u64 = 36u64.pow(5);
    /// Shares no factor with `ALL`, so that every place is visited before one comes again.
    const STEP: u64 = 25_214_903;
    static START: OnceLock<u64> = OnceLock::new();
    static MADE: AtomicU64 = AtomicU64::new(0);

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    // Each RandomState has its own keys, so this differs from launch to launch.
    let start = START.get_or_init(|| RandomState::new().hash_one(now.as_nanos()) % ALL);
    let made = MADE.fetch_add(1, Ordering::Relaxed) % ALL;
    let mut letters = (start + made * STEP) % ALL;
    let mut digits = Vec::new();
    let mut time = now.as_millis() as u64;
    loop {
        digits.push(base36(time % 36));
        time /= 36;
        if time == 0 {
            break;
        }
    }
    let mut id = String::from("n");
    id.extend(digits.into_iter().rev());
    for _ in 0..5 {
        id.push(base36(letters % 36));
        letters /= 36;
    }
    id
}

fn base36(v: u64) -> char {
    char::from_digit(v as u32, 36).unwrap_or('0')
}

#[cfg(test)]
mod tests {
    #[test]
    fn ids_made_together_all_differ() {
        let ids: std::collections::HashSet<String> = (0..200_000).map(|_| super::uid()).collect();
        assert_eq!(ids.len(), 200_000);
    }
}
