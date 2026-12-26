//! Times and counts, for measuring.

use std::time::Instant;

/// Times and counts, printed when `INFINIGRAM_TRACE` is set, for measuring how fast the app starts and that it
/// is still while nothing moves.
#[derive(Clone, Copy)]
pub(super) struct Trace(pub(super) Option<Instant>);

impl Trace {
    pub(super) fn mark(self, what: &str) {
        if let Some(started) = self.0 {
            eprintln!(
                "trace: {:8.1} ms {what}",
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
    }
}
