//! Standard output, shared by the threads that answer.

use std::collections::HashSet;
use std::io::Write;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::{Value, json};

pub(super) struct Out {
    pub(super) to: Option<Box<dyn Write + Send>>,
    /// Requests being worked on. One that is cancelled is taken out, and then not answered.
    pub(super) waiting: HashSet<String>,
}

pub(super) fn lock(out: &Mutex<Out>) -> MutexGuard<'_, Out> {
    out.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Out {
    pub(super) fn send(&mut self, message: &Value) {
        if let Some(to) = &mut self.to {
            let line = format!("{message}\n");
            if to
                .write_all(line.as_bytes())
                .and_then(|()| to.flush())
                .is_err()
            {
                self.to = None;
            }
        }
    }

    pub(super) fn result(&mut self, id: &Value, result: Value) {
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    pub(super) fn error(&mut self, id: &Value, code: i32, message: &str, data: Option<Value>) {
        let mut error = json!({ "code": code, "message": message });
        if let Some(data) = data {
            error["data"] = data;
        }
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "error": error }));
    }
}
