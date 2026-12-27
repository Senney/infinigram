//! Standard output, shared by the threads that answer.

use std::collections::HashSet;
use std::io::Write;
use std::sync::{Mutex, MutexGuard};

use serde_json::{Value, json};

pub(super) struct Out {
    /// `None` once nothing more is to be written. A writer is the caller's own code and could panic while it is held,
    /// which poisons the lock. That counts as the output being gone, as a failed write does: half a line may be out.
    to: Mutex<Option<Box<dyn Write + Send>>>,
    /// Requests being worked on. One that is cancelled is taken out, and then not answered.
    waiting: Mutex<HashSet<String>>,
}

impl Out {
    pub(super) fn new(to: impl Write + Send + 'static) -> Self {
        Self {
            to: Mutex::new(Some(Box::new(to))),
            waiting: Mutex::default(),
        }
    }

    pub(super) fn waiting(&self) -> MutexGuard<'_, HashSet<String>> {
        self.waiting
            .lock()
            .expect("nothing that can panic runs while the set is held")
    }

    /// Nothing is written after this. Waits for a line that is being written.
    pub(super) fn close(&self) {
        if let Ok(mut to) = self.to.lock() {
            *to = None;
        }
    }

    pub(super) fn send(&self, message: &Value) {
        let Ok(mut guard) = self.to.lock() else {
            return;
        };
        if let Some(to) = guard.as_mut() {
            let line = format!("{message}\n");
            if to
                .write_all(line.as_bytes())
                .and_then(|()| to.flush())
                .is_err()
            {
                *guard = None;
            }
        }
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "every caller builds the value for this call"
    )]
    pub(super) fn result(&self, id: &Value, result: Value) {
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    pub(super) fn error(&self, id: &Value, code: i32, message: &str, data: Option<Value>) {
        let mut error = json!({ "code": code, "message": message });
        if let Some(data) = data {
            error["data"] = data;
        }
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "error": error }));
    }
}
