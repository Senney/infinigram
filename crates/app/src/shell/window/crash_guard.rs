//! Keeping the unsaved work when a panic is on its way out.

use std::thread;

/// Holds something while a panic may unwind through, and rescues it if one does.
///
/// The panic goes on afterwards, so the program still ends as a failure. A panic in `rescue` itself then aborts, which
/// is a failure too, and the panic hook has written both to the log by then.
pub(super) struct CrashGuard<'held, T> {
    pub(super) held: &'held mut T,
    pub(super) rescue: fn(&mut T),
}

impl<T> Drop for CrashGuard<'_, T> {
    fn drop(&mut self) {
        if thread::panicking() {
            (self.rescue)(self.held);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{panic, thread};

    use super::CrashGuard;

    fn guard(rescued: &mut u32) -> CrashGuard<'_, u32> {
        CrashGuard {
            held: rescued,
            rescue: |count| *count += 1,
        }
    }

    #[test]
    fn a_panic_rescues_and_goes_on() {
        let mut rescued = 0;
        let ended = thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _guard = guard(&mut rescued);
                    // As winit does with a panic in a window's callback: caught there, and sent on from here.
                    panic::resume_unwind(Box::new("a fault"));
                })
                .join()
        });
        assert!(ended.is_err());
        assert_eq!(rescued, 1);
    }

    #[test]
    fn an_ordinary_end_rescues_nothing() {
        let mut rescued = 0;
        drop(guard(&mut rescued));
        assert_eq!(rescued, 0);
    }
}
