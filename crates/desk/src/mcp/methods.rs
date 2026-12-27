//! What the server says to each method, in the older form of the protocol and in the newer one.

use super::{protocol, tools};
use serde_json::{Value, json};

use super::protocol::{
    CAPABILITIES_KEY, INSTRUCTIONS, LEGACY, MODERN, SUBSCRIPTION_KEY, VERSION_KEY,
};
use super::server::Server;

impl Server {
    pub(super) fn legacy(&mut self, id: &Value, method: &str, params: Option<&Value>) {
        let version = &self.config.version;
        match method {
            "initialize" => {
                let given = params.unwrap_or(&Value::Null);
                let (Some(asked), true, Some(name), true) = (
                    given["protocolVersion"].as_str(),
                    given["capabilities"].is_object(),
                    given["clientInfo"]["name"].as_str(),
                    given["clientInfo"]["version"].is_string(),
                ) else {
                    self.out.error(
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
                self.out.result(
                    id,
                    json!({
                        "protocolVersion": spoken,
                        "capabilities": { "tools": { "listChanged": true } },
                        "serverInfo": protocol::server_info(version),
                        "instructions": INSTRUCTIONS,
                    }),
                );
            }
            "ping" => self.out.result(id, json!({})),
            "tools/list" => self.out.result(id, json!({ "tools": tools::list() })),
            "tools/call" => self.call(id, params, None),
            _ => self.out.error(id, -32601, "Method not found", None),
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
        if method == "initialize" && protocol::envelope_fault(meta).is_some() {
            let asked = params.map_or(&Value::Null, |p| &p["protocolVersion"]);
            protocol::unsupported(&self.out, id, asked);
            return;
        }
        if !matches!(
            method,
            "server/discover" | "tools/list" | "tools/call" | "subscriptions/listen"
        ) {
            self.out.error(id, -32601, "Method not found", None);
            return;
        }
        if meta.get(VERSION_KEY).is_none() {
            let why = format!(
                "Request is missing the required _meta envelope for protocol revision {MODERN} ({VERSION_KEY}, {CAPABILITIES_KEY})"
            );
            self.out.error(id, -32602, &why, None);
            return;
        }
        if let Some(fault) = protocol::envelope_fault(meta) {
            let why = format!(
                "Invalid _meta envelope for protocol revision {MODERN}: {}",
                fault.problem
            );
            self.out.error(id, -32602, &why, None);
            return;
        }
        let cached = |mut result: Value| {
            protocol::stamp(&mut result, version);
            result["ttlMs"] = json!(0);
            result["cacheScope"] = json!("private");
            result
        };
        match method {
            "server/discover" => self.out.result(
                id,
                cached(json!({
                    "supportedVersions": [MODERN],
                    "capabilities": { "tools": { "listChanged": true } },
                    "instructions": INSTRUCTIONS,
                })),
            ),
            "tools/list" => self
                .out
                .result(id, cached(json!({ "tools": tools::list() }))),
            "tools/call" => self.call(id, params, Some(meta)),
            _ => {
                let asked = params.map_or(&Value::Null, |p| &p["notifications"]);
                let mut agreed = json!({});
                if asked["toolsListChanged"] == true {
                    agreed["toolsListChanged"] = json!(true);
                }
                // Nothing else is ever sent on a subscription: the tools do not change.
                self.out.send(&json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/subscriptions/acknowledged",
                    "params": { "notifications": agreed, "_meta": { SUBSCRIPTION_KEY: id } },
                }));
            }
        }
    }
}
