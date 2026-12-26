//! What the server says to each method, in the older form of the protocol and in the newer one.

use serde_json::{Value, json};

use super::out::lock;
use super::protocol::{
    CAPABILITIES_KEY, INSTRUCTIONS, LEGACY, MODERN, SUBSCRIPTION_KEY, VERSION_KEY, envelope_fault,
    server_info, stamp, unsupported,
};
use super::server::Server;
use super::tools::tools;

impl Server {
    pub(super) fn legacy(&mut self, id: &Value, method: &str, params: Option<&Value>) {
        let version = &self.config.version;
        match method {
            "initialize" => {
                let p = params.unwrap_or(&Value::Null);
                let (Some(asked), true, Some(name), true) = (
                    p["protocolVersion"].as_str(),
                    p["capabilities"].is_object(),
                    p["clientInfo"]["name"].as_str(),
                    p["clientInfo"]["version"].is_string(),
                ) else {
                    lock(&self.out).error(
                        id,
                        -32602,
                        "Invalid params for initialize: protocolVersion, capabilities and clientInfo with a name and a version are needed.",
                        None,
                    );
                    return;
                };
                let spoken = if LEGACY.contains(&asked) {
                    asked
                } else {
                    LEGACY[0]
                };
                self.client = Some(name.to_owned());
                lock(&self.out).result(
                    id,
                    json!({
                        "protocolVersion": spoken,
                        "capabilities": { "tools": { "listChanged": true } },
                        "serverInfo": server_info(version),
                        "instructions": INSTRUCTIONS,
                    }),
                );
            }
            "ping" => lock(&self.out).result(id, json!({})),
            "tools/list" => lock(&self.out).result(id, json!({ "tools": tools() })),
            "tools/call" => self.call(id, params, None),
            _ => lock(&self.out).error(id, -32601, "Method not found", None),
        }
    }

    pub(super) fn modern(
        &mut self,
        id: &Value,
        method: &str,
        params: Option<&Value>,
        meta: &Value,
    ) {
        let version = &self.config.version;
        // An older way of starting, on a connection that has settled on the newer one.
        if method == "initialize" && envelope_fault(meta).is_some() {
            let asked = params.map_or(&Value::Null, |p| &p["protocolVersion"]);
            unsupported(&mut lock(&self.out), id, asked);
            return;
        }
        if !matches!(
            method,
            "server/discover" | "tools/list" | "tools/call" | "subscriptions/listen"
        ) {
            lock(&self.out).error(id, -32601, "Method not found", None);
            return;
        }
        if meta.get(VERSION_KEY).is_none() {
            let why = format!(
                "Request is missing the required _meta envelope for protocol revision {MODERN} ({VERSION_KEY}, {CAPABILITIES_KEY})"
            );
            lock(&self.out).error(id, -32602, &why, None);
            return;
        }
        if let Some((_, problem)) = envelope_fault(meta) {
            let why = format!("Invalid _meta envelope for protocol revision {MODERN}: {problem}");
            lock(&self.out).error(id, -32602, &why, None);
            return;
        }
        let cached = |mut result: Value| {
            stamp(&mut result, version);
            result["ttlMs"] = json!(0);
            result["cacheScope"] = json!("private");
            result
        };
        match method {
            "server/discover" => lock(&self.out).result(
                id,
                cached(json!({
                    "supportedVersions": [MODERN],
                    "capabilities": { "tools": { "listChanged": true } },
                    "instructions": INSTRUCTIONS,
                })),
            ),
            "tools/list" => lock(&self.out).result(id, cached(json!({ "tools": tools() }))),
            "tools/call" => self.call(id, params, Some(meta)),
            _ => {
                let asked = params.map_or(&Value::Null, |p| &p["notifications"]);
                let mut agreed = json!({});
                if asked["toolsListChanged"] == true {
                    agreed["toolsListChanged"] = json!(true);
                }
                // Nothing else is ever sent on a subscription: the tools do not change.
                lock(&self.out).send(&json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/subscriptions/acknowledged",
                    "params": { "notifications": agreed, "_meta": { SUBSCRIPTION_KEY: id } },
                }));
            }
        }
    }
}
