//! A call of a tool: checked here, carried out by the app.

use super::{protocol, schema, tools};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::{Value, json};

use super::protocol::CLIENT_KEY;
use super::server::Server;
use crate::link::{self, Answer};

/// Calls waiting for the app at once.
const AT_ONCE: usize = 32;

impl Server {
    /// Checks a call, sends it to the app, and answers when the app does. `meta` is there in the newer protocol.
    pub(super) fn call(&self, id: &Value, params: Option<&Value>, meta: Option<&Value>) {
        let refuse = |why: &str| self.out.error(id, -32602, why, None);
        let Some(params) = params else {
            return refuse("Invalid tools/call request: params: expected an object.");
        };
        let Some(name) = params["name"].as_str() else {
            return refuse("Invalid tools/call request: params.name: expected text.");
        };
        let empty = json!({});
        let args = params.get("arguments").unwrap_or(&empty);
        if !args.is_object() {
            return refuse("Invalid tools/call request: params.arguments: expected an object.");
        }
        let tools = tools::list();
        let Some(tool) = tools
            .as_array()
            .and_then(|all| all.iter().find(|tool| tool["name"] == name))
        else {
            return refuse(&format!("Tool {name} not found"));
        };

        let version = meta.map(|_| self.config.version.clone());
        let finish = move |answer: Answer| {
            let mut content = vec![json!({ "type": "text", "text": answer.text })];
            if let Some(data) = answer.image {
                content.push(json!({ "type": "image", "data": data, "mimeType": "image/png" }));
            }
            let mut result = json!({ "content": content });
            if answer.error {
                result["isError"] = json!(true);
            }
            if let Some(version) = &version {
                protocol::stamp(&mut result, version);
            }
            result
        };

        let mut issues = Vec::new();
        let args = schema::check(&tool["inputSchema"], Some(args), "", &mut issues);
        if !issues.is_empty() {
            let why = format!(
                "Input validation error: Invalid arguments for tool {name}: {}",
                issues.join(", ")
            );
            self.out.result(id, finish(Answer::error(why)));
            return;
        }
        let client = meta
            .and_then(|meta| meta[CLIENT_KEY]["name"].as_str())
            .or(self.client.as_deref())
            .unwrap_or_default();
        // Sent from here, so that calls reach the app in the order they came.
        let pending = match link::open(&self.config.settings, name, &args, client) {
            Ok(pending) => pending,
            Err(answer) => {
                self.out.result(id, finish(answer));
                return;
            }
        };
        let key = id.to_string();
        let full = {
            let mut waiting = self.out.waiting();
            waiting.insert(key.clone());
            waiting.len() > AT_ONCE
        };
        let (out, id) = (Arc::clone(&self.out), id.clone());
        let wait = move || {
            let result = finish(pending.wait());
            if out.waiting().remove(&key) {
                out.result(&id, result);
            }
        };
        // With too many waiting, or no thread to be had, nothing more is read until this one is answered.
        if full {
            wait();
        } else {
            let wait = Arc::new(Mutex::new(Some(wait)));
            let there = Arc::clone(&wait);
            let run =
                move |slot: &Mutex<Option<_>>| slot.lock().ok().and_then(|mut slot| slot.take());
            let spawned = thread::Builder::new().spawn(move || {
                if let Some(wait) = run(&there) {
                    wait();
                }
            });
            if spawned.is_err()
                && let Some(wait) = wait.lock().ok().and_then(|mut slot| slot.take())
            {
                wait();
            }
        }
    }
}
