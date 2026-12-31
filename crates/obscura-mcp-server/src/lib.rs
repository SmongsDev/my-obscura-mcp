use std::sync::Arc;

use obscura_browser::{BrowserContext, Page};
use obscura_browser::lifecycle::WaitUntil;
use rmcp::{
    ServerHandler, ServiceExt,
    handler::server::wrapper::Parameters,
    tool, tool_router, tool_handler,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};

// ── JS snippets (mirrors lp.rs, self-contained) ────────────────────────────

const MARKDOWN_JS: &str = r#"
(function() {
    function toMd(el, depth) {
        if (!el) return '';
        if (el.nodeType === 3) return el.textContent || '';
        if (el.nodeType !== 1) return '';
        var tag = (el.tagName || '').toLowerCase();
        var children = '';
        var cn = el.childNodes || [];
        for (var i = 0; i < cn.length; i++) children += toMd(cn[i], depth);
        children = children.replace(/\n{3,}/g, '\n\n');
        switch(tag) {
            case 'h1': return '\n# ' + children.trim() + '\n\n';
            case 'h2': return '\n## ' + children.trim() + '\n\n';
            case 'h3': return '\n### ' + children.trim() + '\n\n';
            case 'h4': return '\n#### ' + children.trim() + '\n\n';
            case 'h5': return '\n##### ' + children.trim() + '\n\n';
            case 'h6': return '\n###### ' + children.trim() + '\n\n';
            case 'p': return '\n' + children.trim() + '\n\n';
            case 'br': return '\n';
            case 'hr': return '\n---\n\n';
            case 'strong': case 'b': return '**' + children + '**';
            case 'em': case 'i': return '*' + children + '*';
            case 'code': return '`' + children + '`';
            case 'pre': return '\n```\n' + children + '\n```\n\n';
            case 'blockquote': return '\n> ' + children.trim().replace(/\n/g, '\n> ') + '\n\n';
            case 'a':
                var href = el.getAttribute('href') || '';
                if (href && children.trim()) return '[' + children.trim() + '](' + href + ')';
                return children;
            case 'img':
                var src = el.getAttribute('src') || '';
                var alt = el.getAttribute('alt') || '';
                return '![' + alt + '](' + src + ')';
            case 'ul': case 'ol': return '\n' + children + '\n';
            case 'li':
                var parent = el.parentNode;
                var isOrdered = parent && parent.tagName && parent.tagName.toLowerCase() === 'ol';
                return (isOrdered ? '1. ' : '- ') + children.trim() + '\n';
            case 'table': return '\n' + children + '\n';
            case 'thead': case 'tbody': case 'tfoot': return children;
            case 'tr':
                var cells = [];
                var tds = el.childNodes || [];
                for (var j = 0; j < tds.length; j++) {
                    if (tds[j].nodeType === 1) cells.push(toMd(tds[j], depth).trim());
                }
                return '| ' + cells.join(' | ') + ' |\n';
            case 'th': case 'td': return children;
            case 'script': case 'style': case 'noscript': case 'link': case 'meta': return '';
            case 'div': case 'section': case 'article': case 'main': case 'aside':
            case 'nav': case 'header': case 'footer': return '\n' + children;
            default: return children;
        }
    }
    var body = document.body || document.documentElement;
    var md = toMd(body, 0);
    return md.replace(/\n{3,}/g, '\n\n').trim();
})()
"#;

const METADATA_JS: &str = r#"
(function() {
    function getMeta(n) {
        var el = document.querySelector('meta[name="'+n+'"]') || document.querySelector('meta[property="'+n+'"]');
        return el ? (el.getAttribute('content') || '') : null;
    }
    function getLink(rel) {
        var el = document.querySelector('link[rel="'+rel+'"]');
        return el ? (el.getAttribute('href') || '') : null;
    }
    var allMeta = {};
    document.querySelectorAll('meta').forEach(function(m) {
        var k = m.getAttribute('name') || m.getAttribute('property');
        var v = m.getAttribute('content');
        if (k && v) allMeta[k] = v;
    });
    return JSON.stringify({
        title: document.title || '',
        description: getMeta('description'),
        canonical: getLink('canonical'),
        url: window.location.href,
        lang: document.documentElement.getAttribute('lang'),
        charset: document.characterSet || null,
        viewport: getMeta('viewport'),
        robots: getMeta('robots'),
        ogTitle: getMeta('og:title'),
        ogDescription: getMeta('og:description'),
        ogImage: getMeta('og:image'),
        ogUrl: getMeta('og:url'),
        ogType: getMeta('og:type'),
        twitterCard: getMeta('twitter:card'),
        twitterTitle: getMeta('twitter:title'),
        twitterDescription: getMeta('twitter:description'),
        allMeta: allMeta,
    });
})()
"#;

const LINKS_JS: &str = r#"
(function() {
    var links = [];
    document.querySelectorAll('a[href]').forEach(function(a) {
        var href = a.getAttribute('href') || '';
        var text = (a.textContent || '').trim().replace(/\s+/g, ' ');
        var rel = a.getAttribute('rel') || '';
        var target = a.getAttribute('target') || '';
        if (href && href !== '#') {
            try {
                var abs = new URL(href, window.location.href).href;
                links.push({ href: abs, text: text.substring(0, 200), rel: rel, target: target });
            } catch(e) {
                links.push({ href: href, text: text.substring(0, 200), rel: rel, target: target });
            }
        }
    });
    return JSON.stringify(links);
})()
"#;

// Walks the live DOM read-only, so extraction never changes the page.
const READABLE_JS: &str = r#"
(function() {
    var noiseTags = ['script','style','noscript','nav','footer','header','aside'];
    var noiseRoles = ['navigation','banner','contentinfo'];
    var noiseClasses = ['nav','menu','sidebar','advertisement','ad','cookie','popup'];
    var blockTags = ['address','article','blockquote','br','dd','div','dl','dt','fieldset','figure',
        'form','h1','h2','h3','h4','h5','h6','hr','li','main','ol','p','pre','section','table','tr','ul'];
    function isNoise(el) {
        if (noiseTags.indexOf(el.tagName.toLowerCase()) !== -1) return true;
        if (noiseRoles.indexOf(el.getAttribute('role')) !== -1) return true;
        return (el.getAttribute('class') || '').split(/\s+/).some(function(c) {
            return noiseClasses.indexOf(c) !== -1;
        });
    }
    function insideNoise(el) {
        for (var n = el; n && n.nodeType === 1 && n !== document.body; n = n.parentNode) {
            if (isNoise(n)) return true;
        }
        return false;
    }
    function textOf(node) {
        if (node.nodeType === 3) return (node.textContent || '').replace(/\s+/g, ' ');
        if (node.nodeType !== 1 || (node !== root && isNoise(node))) return '';
        var out = '';
        var children = node.childNodes || [];
        for (var i = 0; i < children.length; i++) out += textOf(children[i]);
        var tag = node.tagName.toLowerCase();
        if (tag === 'td' || tag === 'th') return out + ' ';
        return blockTags.indexOf(tag) !== -1 ? '\n' + out + '\n' : out;
    }
    var root = document.body || document.documentElement;
    var candidates = ['article','[role="main"]','main','.content','#content'];
    for (var i = 0; i < candidates.length; i++) {
        var found = document.querySelector(candidates[i]);
        if (found && !insideNoise(found)) { root = found; break; }
    }
    var text = textOf(root).replace(/ *\n */g, '\n').replace(/ {2,}/g, ' ')
        .replace(/\n{3,}/g, '\n\n').trim();
    var wordCount = text.split(/\s+/).filter(Boolean).length;
    return JSON.stringify({ text: text, wordCount: wordCount, title: document.title || '', url: window.location.href });
})()
"#;

const FORMS_JS: &str = r#"
(function() {
    var forms = [];
    document.querySelectorAll('form').forEach(function(form, fi) {
        var fields = [];
        form.querySelectorAll('input, textarea, select, button').forEach(function(el) {
            var tag = el.tagName.toLowerCase();
            var field = {
                tag: tag,
                type: el.getAttribute('type') || (tag === 'input' ? 'text' : tag === 'button' ? 'submit' : tag),
                name: el.getAttribute('name') || null,
                id: el.getAttribute('id') || null,
                placeholder: el.getAttribute('placeholder') || null,
                required: el.hasAttribute('required'),
                disabled: el.hasAttribute('disabled'),
                value: (el.type === 'password') ? null : (el.value || null),
                label: null,
            };
            if (el.id) {
                var lbl = document.querySelector('label[for="'+el.id+'"]');
                if (lbl) field.label = lbl.textContent.trim();
            }
            if (tag === 'select') {
                field.options = Array.from(el.options || []).map(function(o) {
                    return { value: o.value, text: (o.textContent || '').trim(), selected: o.selected };
                });
            }
            fields.push(field);
        });
        forms.push({
            index: fi,
            id: form.getAttribute('id') || null,
            name: form.getAttribute('name') || null,
            action: form.getAttribute('action') || null,
            method: (form.getAttribute('method') || 'get').toUpperCase(),
            fields: fields,
        });
    });
    return JSON.stringify(forms);
})()
"#;

// ── Browser thread commands ─────────────────────────────────────────────────

pub enum BrowserCmd {
    Navigate {
        url: String,
        reply: oneshot::Sender<Result<String, String>>,
    },
    Evaluate {
        expr: String,
        reply: oneshot::Sender<String>,
    },
    GetMarkdown {
        reply: oneshot::Sender<String>,
    },
    GetMetadata {
        reply: oneshot::Sender<String>,
    },
    GetLinks {
        reply: oneshot::Sender<String>,
    },
    GetReadableContent {
        reply: oneshot::Sender<String>,
    },
    GetForms {
        reply: oneshot::Sender<String>,
    },
    GetHtml {
        reply: oneshot::Sender<String>,
    },
    Click {
        selector: String,
        reply: oneshot::Sender<String>,
    },
    TypeText {
        selector: String,
        text: String,
        reply: oneshot::Sender<String>,
    },
}

// ── Browser loop (runs in dedicated OS thread + current_thread tokio rt) ────

async fn browser_loop(mut rx: mpsc::Receiver<BrowserCmd>) {
    let ctx = Arc::new(BrowserContext::with_options("mcp".to_string(), None, false));
    let mut page = Page::new("mcp-page".to_string(), ctx);

    while let Some(cmd) = rx.recv().await {
        match cmd {
            BrowserCmd::Navigate { url, reply } => {
                let result = page
                    .navigate_with_wait(&url, WaitUntil::Load)
                    .await
                    .map(|_| page.title.clone())
                    .map_err(|e| e.to_string());
                let _ = reply.send(result);
            }
            BrowserCmd::Evaluate { expr, reply } => {
                let val = page.evaluate(&expr);
                let text = match val {
                    serde_json::Value::String(s) => s,
                    serde_json::Value::Null => "null".to_string(),
                    other => serde_json::to_string_pretty(&other).unwrap_or_default(),
                };
                let _ = reply.send(text + &follow_navigation(&mut page).await);
            }
            BrowserCmd::GetMarkdown { reply } => {
                let val = page.evaluate(MARKDOWN_JS);
                let _ = reply.send(val.as_str().unwrap_or("").to_string());
            }
            BrowserCmd::GetMetadata { reply } => {
                let raw = page.evaluate(METADATA_JS);
                let _ = reply.send(raw.as_str().unwrap_or("{}").to_string());
            }
            BrowserCmd::GetLinks { reply } => {
                let raw = page.evaluate(LINKS_JS);
                let _ = reply.send(raw.as_str().unwrap_or("[]").to_string());
            }
            BrowserCmd::GetReadableContent { reply } => {
                let raw = page.evaluate(READABLE_JS);
                let _ = reply.send(raw.as_str().unwrap_or("{}").to_string());
            }
            BrowserCmd::GetForms { reply } => {
                let raw = page.evaluate(FORMS_JS);
                let _ = reply.send(raw.as_str().unwrap_or("[]").to_string());
            }
            BrowserCmd::GetHtml { reply } => {
                let val = page.evaluate(
                    "(function(){ try { return document.documentElement.outerHTML; } catch(e) { return ''; } })()"
                );
                let _ = reply.send(val.as_str().unwrap_or("").to_string());
            }
            BrowserCmd::Click { selector, reply } => {
                let val = page.evaluate(&click_js(&selector));
                let _ = reply.send(action_result(val) + &follow_navigation(&mut page).await);
            }
            BrowserCmd::TypeText { selector, text, reply } => {
                let val = page.evaluate(&type_text_js(&selector, &text));
                let _ = reply.send(action_result(val) + &follow_navigation(&mut page).await);
            }
        }
    }
}

/// Loads the page that a script or click asked for, if any, and describes the outcome.
/// A request left pending would otherwise hijack the next browser_navigate call.
async fn follow_navigation(page: &mut Page) -> String {
    let Some((target, method, body)) = page.take_pending_navigation() else {
        return String::new();
    };
    let url = page
        .url
        .as_ref()
        .and_then(|base| base.join(&target).ok())
        .map(String::from)
        .unwrap_or(target);
    match page.navigate_with_wait_post(&url, WaitUntil::Load, &method, &body).await {
        Ok(()) => format!("\nNavigated to {}. Title: {}", page.url_string(), page.title),
        Err(e) => format!("\nNavigation failed: {}", e),
    }
}

/// Encodes a string as a JavaScript string literal, including quotes and line breaks.
fn js_string(s: &str) -> String {
    serde_json::Value::from(s).to_string()
}

fn click_js(selector: &str) -> String {
    format!(
        "(function() {{ \
            var sel = {sel}; \
            var el = document.querySelector(sel); \
            if (!el) return 'Error: element not found for selector: ' + sel; \
            el.click(); \
            return 'Clicked: ' + el.tagName.toLowerCase() + (el.id ? '#'+el.id : ''); \
        }})()",
        sel = js_string(selector)
    )
}

fn type_text_js(selector: &str, text: &str) -> String {
    format!(
        "(function() {{ \
            var sel = {sel}; \
            var el = document.querySelector(sel); \
            if (!el) return 'Error: element not found for selector: ' + sel; \
            el.focus(); \
            el.value = {text}; \
            el.dispatchEvent(new Event('input', {{bubbles: true}})); \
            el.dispatchEvent(new Event('change', {{bubbles: true}})); \
            return 'Typed into: ' + el.tagName.toLowerCase() + (el.name ? '[name='+el.name+']' : ''); \
        }})()",
        sel = js_string(selector),
        text = js_string(text)
    )
}

/// The action scripts always return a string, so anything else means the script did not run.
fn action_result(val: serde_json::Value) -> String {
    match val {
        serde_json::Value::String(s) => s,
        _ => "Error: action failed. Call browser_navigate to load a page first.".to_string(),
    }
}

/// Spawns the browser on a dedicated OS thread with its own current_thread tokio runtime.
/// Returns the sender side of the command channel.
pub fn spawn_browser_thread() -> mpsc::Sender<BrowserCmd> {
    let (tx, rx) = mpsc::channel::<BrowserCmd>(32);
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("browser thread runtime");
        rt.block_on(browser_loop(rx));
    });
    tx
}

// ── Tool parameter structs ──────────────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct NavigateParams {
    #[schemars(description = "Absolute URL including the scheme, e.g. https://example.com/docs. Supported schemes: http, https, file. localhost and private IP addresses are rejected.")]
    url: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct EvaluateParams {
    #[schemars(description = "JavaScript expression, e.g. document.title. For several statements, use an explicit return: var x = 1; return x + 1;")]
    expression: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct ClickParams {
    #[schemars(description = "CSS selector of the element to click, e.g. button#submit. If several elements match, the first one is clicked.")]
    selector: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct TypeTextParams {
    #[schemars(description = "CSS selector of the input or textarea, e.g. input[name=q]. If several elements match, the first one is used.")]
    selector: String,
    #[schemars(description = "Text that replaces the current value of the field. Pass an empty string to clear it.")]
    text: String,
}

// ── MCP server ───────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct ObscuraMcpServer {
    tx: mpsc::Sender<BrowserCmd>,
}

impl ObscuraMcpServer {
    pub fn new(tx: mpsc::Sender<BrowserCmd>) -> Self {
        Self { tx }
    }
}

#[tool_router]
impl ObscuraMcpServer {
    /// Navigate to a URL. Must be called before any extraction tools.
    #[tool(
        description = "Load a URL in the headless browser, run its scripts, and make it the current page for every other tool. Call this first: the other tools return empty results or errors until a page is loaded. Replaces the current page, discarding its state such as typed form values. Returns the page title, or a message starting with 'Navigation failed:' for an invalid or unreachable URL. HTTP error pages such as 404 still count as loaded.",
        annotations(title = "Navigate to URL", read_only_hint = false, destructive_hint = false, idempotent_hint = true, open_world_hint = true)
    )]
    async fn browser_navigate(
        &self,
        Parameters(NavigateParams { url }): Parameters<NavigateParams>,
    ) -> String {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(BrowserCmd::Navigate { url, reply: tx }).await.is_err() {
            return "Error: browser thread unavailable".to_string();
        }
        match rx.await.unwrap_or(Err("channel closed".to_string())) {
            Ok(title) => format!("Navigated. Title: {}", title),
            Err(e) => format!("Navigation failed: {}", e),
        }
    }

    /// Evaluate a JavaScript expression and return the result.
    #[tool(
        description = "Run a JavaScript expression in the current page and return its value as text (objects as JSON). Use it only when no dedicated tool fits, for example to read one element's text or scroll. The code can change the page and send network requests. Returns 'null' both for a null value and when the expression throws or has a syntax error. Promises are not awaited. If the code starts a page load, the new page is opened and a 'Navigated to' line is appended.",
        annotations(title = "Evaluate JavaScript", read_only_hint = false, destructive_hint = true, idempotent_hint = false, open_world_hint = true)
    )]
    async fn browser_evaluate(
        &self,
        Parameters(EvaluateParams { expression }): Parameters<EvaluateParams>,
    ) -> String {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(BrowserCmd::Evaluate { expr: expression, reply: tx }).await.is_err() {
            return "Error: browser thread unavailable".to_string();
        }
        rx.await.unwrap_or_default()
    }

    /// Convert the current page DOM to Markdown.
    #[tool(
        description = "Return the whole current page as Markdown, keeping headings, links, lists, and table rows. Use it to read a page when structure or links matter. It includes navigation and footers; use browser_get_readable_content for just the main text, or browser_get_html for exact markup. Long pages are not truncated. Returns an empty string if no page is loaded.",
        annotations(title = "Get Page as Markdown", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn browser_get_markdown(&self) -> String {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(BrowserCmd::GetMarkdown { reply: tx }).await.is_err() {
            return "Error: browser thread unavailable".to_string();
        }
        rx.await.unwrap_or_default()
    }

    /// Extract page metadata (title, OG tags, Twitter Card, canonical URL).
    #[tool(
        description = "Return metadata of the current page as JSON: title, description, canonical URL, language, charset, robots, OpenGraph and Twitter Card fields, plus every named meta tag under allMeta. Use it to identify or preview a page without reading its body. Missing fields are null. Returns '{}' if no page is loaded.",
        annotations(title = "Get Page Metadata", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn browser_get_metadata(&self) -> String {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(BrowserCmd::GetMetadata { reply: tx }).await.is_err() {
            return "Error: browser thread unavailable".to_string();
        }
        rx.await.unwrap_or_default()
    }

    /// Extract all hyperlinks from the current page.
    #[tool(
        description = "Return every link on the current page as a JSON array of {href, text, rel, target}. Use it to find the next URL to pass to browser_navigate. On http and https pages relative links are resolved to absolute URLs. Link text is cut at 200 characters, and duplicates are kept. Returns '[]' if there are no links or no page is loaded.",
        annotations(title = "Get Page Links", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn browser_get_links(&self) -> String {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(BrowserCmd::GetLinks { reply: tx }).await.is_err() {
            return "Error: browser thread unavailable".to_string();
        }
        rx.await.unwrap_or_default()
    }

    /// Extract the main readable text from the page, stripping navigation and ads.
    #[tool(
        description = "Return the main text of the current page as JSON {text, wordCount, title, url}, skipping navigation, headers, footers, sidebars, and ads. Use it to summarize or answer questions about an article. Links and formatting are dropped; use browser_get_markdown to keep them or when the text comes back too short. Returns '{}' if no page is loaded.",
        annotations(title = "Get Readable Content", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn browser_get_readable_content(&self) -> String {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(BrowserCmd::GetReadableContent { reply: tx }).await.is_err() {
            return "Error: browser thread unavailable".to_string();
        }
        rx.await.unwrap_or_default()
    }

    /// Extract all forms and their fields from the page.
    #[tool(
        description = "Return the forms on the current page as a JSON array with each form's action, method, and fields (type, name, id, label, current value, required, disabled, select options). Call it before browser_type_text to find field names and ids for selectors. Password values are returned as null. Inputs outside a form element are not listed. Returns '[]' if there are no forms or no page is loaded.",
        annotations(title = "Get Page Forms", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn browser_get_forms(&self) -> String {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(BrowserCmd::GetForms { reply: tx }).await.is_err() {
            return "Error: browser thread unavailable".to_string();
        }
        rx.await.unwrap_or_default()
    }

    /// Get the raw HTML of the current page.
    #[tool(
        description = "Return the full HTML of the current page as it is now, after scripts have run. Use it when you need exact markup, attributes, or to work out a CSS selector. Output can be very large; prefer browser_get_markdown or browser_get_readable_content for reading. Returns an empty string if no page is loaded.",
        annotations(title = "Get Page HTML", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn browser_get_html(&self) -> String {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(BrowserCmd::GetHtml { reply: tx }).await.is_err() {
            return "Error: browser thread unavailable".to_string();
        }
        rx.await.unwrap_or_default()
    }

    /// Click an element identified by a CSS selector.
    #[tool(
        description = "Click the first element matching a CSS selector. Runs its addEventListener click handlers, follows links, and submits forms, loading the new page before returning. Inline onclick attributes are not run. Clicking can have lasting effects such as sending a form. To open a known URL, use browser_navigate instead. Returns 'Clicked: ' with the element's tag and id, plus a 'Navigated to' or 'Navigation failed:' line if a page load was triggered, or a message starting with 'Error:' if nothing matches or no page is loaded.",
        annotations(title = "Click Element", read_only_hint = false, destructive_hint = true, idempotent_hint = false, open_world_hint = true)
    )]
    async fn browser_click(
        &self,
        Parameters(ClickParams { selector }): Parameters<ClickParams>,
    ) -> String {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(BrowserCmd::Click { selector, reply: tx }).await.is_err() {
            return "Error: browser thread unavailable".to_string();
        }
        rx.await.unwrap_or_default()
    }

    /// Type text into an input or textarea element.
    #[tool(
        description = "Set the value of the first input or textarea matching a CSS selector, replacing its current text, then fire input and change events so page scripts react. Use browser_get_forms first to find the field. It does not send individual key presses or submit the form; use browser_click on the submit button for that. Returns 'Typed into: ' with the element, or a message starting with 'Error:' if nothing matches or no page is loaded.",
        annotations(title = "Type Text", read_only_hint = false, destructive_hint = false, idempotent_hint = true, open_world_hint = true)
    )]
    async fn browser_type_text(
        &self,
        Parameters(TypeTextParams { selector, text }): Parameters<TypeTextParams>,
    ) -> String {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(BrowserCmd::TypeText { selector, text, reply: tx }).await.is_err() {
            return "Error: browser thread unavailable".to_string();
        }
        rx.await.unwrap_or_default()
    }
}

#[tool_handler(
    name = "obscura-browser",
    instructions = "Headless browser with one current page. Call browser_navigate first, then read the page with the browser_get_* tools or interact with browser_click and browser_type_text."
)]
impl ServerHandler for ObscuraMcpServer {}

// ── Public entry point ───────────────────────────────────────────────────────

/// Start the MCP server over stdio. Blocks until the client disconnects.
pub async fn run_mcp_server() -> anyhow::Result<()> {
    let browser_tx = spawn_browser_thread();
    let server = ObscuraMcpServer::new(browser_tx);
    let service = server.serve(rmcp::transport::io::stdio()).await?;
    service.waiting().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "<!DOCTYPE html><html><head><title>T</title></head><body>\
        <nav>NAV</nav><main><h1>Head</h1><p>Hello <b>world</b></p>\
        <div class='ad'>AD</div><textarea id='q'>old</textarea></main></body></html>";

    const FORMS_PAGE: &str = "<!DOCTYPE html><html lang='en'><head><title>F</title></head><body>\
        <form><input name='a'><select name='s'><option value='1'>One</option></select><button>Go</button></form>\
        <form><input name='b'></form><button id='outside'>X</button></body></html>";

    fn eval_json(page: &mut Page, js: &str) -> serde_json::Value {
        serde_json::from_str(page.evaluate(js).as_str().unwrap()).unwrap()
    }

    /// Loads `html` from a temporary file and runs `check` against it.
    fn with_html(name: &str, html: &str, check: impl AsyncFnOnce(&mut Page, &str)) {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(with_html_async(name, html, check));
    }

    async fn with_html_async(name: &str, html: &str, check: impl AsyncFnOnce(&mut Page, &str)) {
        let path = std::env::temp_dir().join(format!("obscura-mcp-{}-{}.html", name, std::process::id()));
        std::fs::write(&path, html).unwrap();
        let ctx = Arc::new(BrowserContext::with_options("test".to_string(), None, false));
        let mut page = Page::new("test-page".to_string(), ctx);
        let url = format!("file://{}", path.display());
        page.navigate_with_wait(&url, WaitUntil::Load).await.unwrap();
        check(&mut page, &url).await;
        let _ = std::fs::remove_file(&path);
    }

    fn with_page(name: &str, check: impl FnOnce(&mut Page)) {
        with_html(name, PAGE, async |page, _| check(page));
    }

    #[test]
    fn forms_list_only_their_own_fields() {
        with_html("forms", FORMS_PAGE, async |page, _| {
            let forms = eval_json(page, FORMS_JS);
            assert_eq!(forms.as_array().unwrap().len(), 2);
            let first = forms[0]["fields"].as_array().unwrap();
            assert_eq!(first.len(), 3);
            assert_eq!(first[1]["options"][0]["text"], "One");
            assert_eq!(first[2]["type"], "submit");
            assert_eq!(forms[1]["fields"].as_array().unwrap().len(), 1);
            assert_eq!(eval_json(page, METADATA_JS)["lang"], "en");
        });
    }

    #[test]
    fn click_follows_links_and_leaves_no_pending_navigation() {
        with_html("target", FORMS_PAGE, async |_, target| {
            let html = format!("<title>L</title><a id='l' href='{target}'>go</a>");
            with_html_async("link", &html, async |page, start| {
                assert_eq!(page.evaluate(&click_js("#l")), "Clicked: a#l");
                let note = follow_navigation(page).await;
                assert_eq!(note, format!("\nNavigated to {target}. Title: F"));
                page.navigate_with_wait(start, WaitUntil::Load).await.unwrap();
                assert_eq!(page.title, "L");
                assert_eq!(follow_navigation(page).await, "");
            }).await;
        });
    }

    #[test]
    fn readable_content_skips_noise_and_leaves_page_unchanged() {
        with_page("readable", |page| {
            let before = page.evaluate("document.documentElement.outerHTML");
            let raw = page.evaluate(READABLE_JS);
            let got: serde_json::Value = serde_json::from_str(raw.as_str().unwrap()).unwrap();
            assert_eq!(got["text"], "Head\n\nHello world\nold");
            assert_eq!(got["wordCount"], 4);
            assert_eq!(page.evaluate("document.documentElement.outerHTML"), before);
        });
    }

    #[test]
    fn type_text_handles_quotes_and_line_breaks() {
        with_page("type", |page| {
            let text = "a'b\"c\\d\ne";
            let result = action_result(page.evaluate(&type_text_js("#q", text)));
            assert!(result.starts_with("Typed into: textarea"), "{result}");
            assert_eq!(page.evaluate("document.querySelector('#q').value"), text);
        });
    }

    #[test]
    fn actions_report_errors() {
        with_page("errors", |page| {
            let missing = action_result(page.evaluate(&click_js("#none")));
            assert_eq!(missing, "Error: element not found for selector: #none");
        });
        assert!(action_result(serde_json::Value::Null).starts_with("Error:"));
    }

    #[test]
    fn every_tool_has_annotations() {
        let tools = ObscuraMcpServer::tool_router().list_all();
        assert_eq!(tools.len(), 10);
        for tool in tools {
            let a = tool.annotations.unwrap_or_else(|| panic!("{} has no annotations", tool.name));
            assert!(a.title.is_some() && a.read_only_hint.is_some());
        }
    }
}
