use serde_json::{json, Value};

use crate::dispatch::CdpContext;

pub async fn handle(
    method: &str,
    params: &Value,
    ctx: &mut CdpContext,
    session_id: &Option<String>,
) -> Result<Value, String> {
    match method {
        "setDeviceMetricsOverride" => {
            let width = params.get("width").and_then(|v| v.as_u64()).unwrap_or(1280);
            let height = params.get("height").and_then(|v| v.as_u64()).unwrap_or(720);
            let mobile = params.get("mobile").and_then(|v| v.as_bool()).unwrap_or(false);
            let dpr = params.get("deviceScaleFactor").and_then(|v| v.as_f64()).unwrap_or(1.0);
            let code = format!(
                r#"(function() {{
                    Object.defineProperty(window, 'innerWidth',  {{ get: function() {{ return {w}; }}, configurable: true }});
                    Object.defineProperty(window, 'innerHeight', {{ get: function() {{ return {h}; }}, configurable: true }});
                    Object.defineProperty(window, 'outerWidth',  {{ get: function() {{ return {w}; }}, configurable: true }});
                    Object.defineProperty(window, 'outerHeight', {{ get: function() {{ return {h}; }}, configurable: true }});
                    Object.defineProperty(screen, 'width',       {{ get: function() {{ return {w}; }}, configurable: true }});
                    Object.defineProperty(screen, 'height',      {{ get: function() {{ return {h}; }}, configurable: true }});
                    Object.defineProperty(screen, 'availWidth',  {{ get: function() {{ return {w}; }}, configurable: true }});
                    Object.defineProperty(screen, 'availHeight', {{ get: function() {{ return {h}; }}, configurable: true }});
                    Object.defineProperty(window, 'devicePixelRatio', {{ get: function() {{ return {dpr}; }}, configurable: true }});
                    if ({mobile}) {{
                        Object.defineProperty(navigator, 'maxTouchPoints', {{ get: function() {{ return 5; }}, configurable: true }});
                    }}
                }})()"#,
                w = width, h = height, dpr = dpr, mobile = mobile
            );
            if let Some(page) = ctx.get_session_page_mut(session_id) {
                page.evaluate(&code);
            }
            Ok(json!({}))
        }
        "clearDeviceMetricsOverride" => Ok(json!({})),
        "setGeolocationOverride" => {
            let lat = params.get("latitude").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let lon = params.get("longitude").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let acc = params.get("accuracy").and_then(|v| v.as_f64()).unwrap_or(10.0);
            let code = format!(
                r#"(function() {{
                    var coords = {{ latitude: {lat}, longitude: {lon}, accuracy: {acc},
                                   altitude: null, altitudeAccuracy: null, heading: null, speed: null }};
                    var position = {{ coords: coords, timestamp: Date.now() }};
                    Object.defineProperty(navigator, 'geolocation', {{
                        get: function() {{
                            return {{
                                getCurrentPosition: function(s) {{ s(position); }},
                                watchPosition: function(s) {{ s(position); return 0; }},
                                clearWatch: function() {{}}
                            }};
                        }},
                        configurable: true
                    }});
                }})()"#,
                lat = lat, lon = lon, acc = acc
            );
            if let Some(page) = ctx.get_session_page_mut(session_id) {
                page.evaluate(&code);
            }
            Ok(json!({}))
        }
        "setUserAgentOverride" => {
            let ua = params.get("userAgent").and_then(|v| v.as_str()).unwrap_or("");
            let escaped = ua.replace('\\', "\\\\").replace('"', "\\\"");
            let code = format!(
                r#"Object.defineProperty(navigator, 'userAgent', {{ get: function() {{ return "{ua}"; }}, configurable: true }});"#,
                ua = escaped
            );
            if let Some(page) = ctx.get_session_page_mut(session_id) {
                page.evaluate(&code);
            }
            Ok(json!({}))
        }
        "setTimezoneOverride"
        | "setLocaleOverride"
        | "setScriptExecutionDisabled"
        | "setTouchEmulationEnabled"
        | "setFocusEmulationEnabled"
        | "setEmulatedMedia"
        | "setCPUThrottlingRate"
        | "setDefaultBackgroundColorOverride"
        | "resetPageScaleFactor"
        | "setEmulatedVisionDeficiency"
        | "setPageScaleFactor"
        | "setVisibleSize" => Ok(json!({})),
        _ => Err(format!("Unknown Emulation method: {}", method)),
    }
}
