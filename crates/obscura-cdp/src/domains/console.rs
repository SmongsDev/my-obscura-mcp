use serde_json::{json, Value};

use crate::dispatch::CdpContext;
use crate::types::CdpEvent;

const CONSOLE_PRELOAD: &str = r#"
(function() {
    if (globalThis.__cdp_console_hooked__) return;
    globalThis.__cdp_console_hooked__ = true;
    globalThis.__cdp_console_msgs__ = [];
    var _orig = {};
    ['log','warn','error','info','debug'].forEach(function(level) {
        _orig[level] = console[level] ? console[level].bind(console) : function(){};
        console[level] = function() {
            var args = Array.prototype.slice.call(arguments).map(function(a) {
                try { return typeof a === 'object' ? JSON.stringify(a) : String(a); } catch(e) { return String(a); }
            });
            globalThis.__cdp_console_msgs__.push({type: level, args: args, ts: Date.now()});
            _orig[level].apply(console, arguments);
        };
    });
})();
"#;

pub async fn handle(
    method: &str,
    _params: &Value,
    ctx: &mut CdpContext,
    session_id: &Option<String>,
) -> Result<Value, String> {
    match method {
        "enable" => {
            ctx.console_enabled = true;
            if let Some(page) = ctx.get_session_page_mut(session_id) {
                page.evaluate(CONSOLE_PRELOAD);
            }
            Ok(json!({}))
        }
        "disable" => {
            ctx.console_enabled = false;
            Ok(json!({}))
        }
        "clearMessages" => Ok(json!({})),
        _ => Err(format!("Unknown Console method: {}", method)),
    }
}

pub fn drain_console_events(ctx: &mut CdpContext, session_id: &Option<String>) {
    if !ctx.console_enabled {
        return;
    }
    let msgs_json = if let Some(page) = ctx.get_session_page_mut(session_id) {
        let raw = page.evaluate(
            "(function(){ var m = globalThis.__cdp_console_msgs__ || []; globalThis.__cdp_console_msgs__ = []; return JSON.stringify(m); })()"
        );
        raw.as_str().unwrap_or("[]").to_string()
    } else {
        return;
    };

    let msgs: Vec<Value> = serde_json::from_str(&msgs_json).unwrap_or_default();
    for msg in msgs {
        let msg_type = msg.get("type").and_then(|v| v.as_str()).unwrap_or("log");
        let args: Vec<Value> = msg
            .get("args")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|a| json!({ "type": "string", "value": a.as_str().unwrap_or("") }))
            .collect();
        let ts = msg.get("ts").and_then(|v| v.as_f64()).unwrap_or(0.0);
        ctx.pending_events.push(CdpEvent {
            method: "Runtime.consoleAPICalled".into(),
            params: json!({
                "type": msg_type,
                "args": args,
                "executionContextId": 1,
                "timestamp": ts,
                "stackTrace": { "callFrames": [] },
            }),
            session_id: session_id.clone(),
        });
    }
}
