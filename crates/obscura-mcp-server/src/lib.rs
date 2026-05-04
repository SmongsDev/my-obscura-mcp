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
        lang: document.documentElement.lang || null,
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

const READABLE_JS: &str = r#"
(function() {
    var noiseSelectors = ['script','style','noscript','nav','footer','header','aside',
        '[role="navigation"]','[role="banner"]','[role="contentinfo"]',
        '.nav','.menu','.sidebar','.advertisement','.ad','.cookie','.popup'];
    var clone = document.body ? document.body.cloneNode(true) : document.documentElement.cloneNode(true);
    noiseSelectors.forEach(function(sel) {
        try { clone.querySelectorAll(sel).forEach(function(el) { el.remove(); }); } catch(e) {}
    });
    var main = clone.querySelector('article') ||
               clone.querySelector('[role="main"]') ||
               clone.querySelector('main') ||
               clone.querySelector('.content') ||
               clone.querySelector('#content') ||
               clone;
    var text = (main.textContent || '').trim().replace(/[ \t]+/g, ' ').replace(/\n{3,}/g, '\n\n');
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
                type: el.getAttribute('type') || (tag === 'textarea' ? 'textarea' : tag === 'select' ? 'select' : 'text'),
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
                    return { value: o.value, text: o.text, selected: o.selected };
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
                let _ = reply.send(text);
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
                let escaped = selector.replace('\\', "\\\\").replace('\'', "\\'");
                let js = format!(
                    "(function() {{ \
                        var el = document.querySelector('{sel}'); \
                        if (!el) return 'Error: element not found for selector: {sel}'; \
                        el.click(); \
                        return 'Clicked: ' + el.tagName.toLowerCase() + (el.id ? '#'+el.id : ''); \
                    }})()",
                    sel = escaped
                );
                let val = page.evaluate(&js);
                let _ = reply.send(val.as_str().unwrap_or("done").to_string());
            }
            BrowserCmd::TypeText { selector, text, reply } => {
                let escaped_sel = selector.replace('\\', "\\\\").replace('\'', "\\'");
                let escaped_text = text.replace('\\', "\\\\").replace('\'', "\\'");
                let js = format!(
                    "(function() {{ \
                        var el = document.querySelector('{sel}'); \
                        if (!el) return 'Error: element not found for selector: {sel}'; \
                        el.focus(); \
                        el.value = '{text}'; \
                        el.dispatchEvent(new Event('input', {{bubbles: true}})); \
                        el.dispatchEvent(new Event('change', {{bubbles: true}})); \
                        return 'Typed into: ' + el.tagName.toLowerCase() + (el.name ? '[name='+el.name+']' : ''); \
                    }})()",
                    sel = escaped_sel,
                    text = escaped_text
                );
                let val = page.evaluate(&js);
                let _ = reply.send(val.as_str().unwrap_or("done").to_string());
            }
        }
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
    #[schemars(description = "URL to navigate to (e.g. https://example.com)")]
    url: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct EvaluateParams {
    #[schemars(description = "JavaScript expression to evaluate on the current page")]
    expression: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct ClickParams {
    #[schemars(description = "CSS selector for the element to click (e.g. button#submit)")]
    selector: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
struct TypeTextParams {
    #[schemars(description = "CSS selector for the input/textarea element")]
    selector: String,
    #[schemars(description = "Text to type into the element")]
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
    #[tool(description = "Navigate the browser to a URL. Returns the page title on success. Call this before any extraction tools.")]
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
    #[tool(description = "Evaluate a JavaScript expression on the current page and return the result as a string.")]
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
    #[tool(description = "Get the current page content as Markdown. Best for reading and summarizing page text. Converts headings, links, lists, and tables.")]
    async fn browser_get_markdown(&self) -> String {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(BrowserCmd::GetMarkdown { reply: tx }).await.is_err() {
            return "Error: browser thread unavailable".to_string();
        }
        rx.await.unwrap_or_default()
    }

    /// Extract page metadata (title, OG tags, Twitter Card, canonical URL).
    #[tool(description = "Get page metadata as JSON: title, description, OpenGraph tags, Twitter Card, canonical URL, charset, viewport, and all meta tags.")]
    async fn browser_get_metadata(&self) -> String {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(BrowserCmd::GetMetadata { reply: tx }).await.is_err() {
            return "Error: browser thread unavailable".to_string();
        }
        rx.await.unwrap_or_default()
    }

    /// Extract all hyperlinks from the current page.
    #[tool(description = "Get all hyperlinks on the current page as a JSON array with href (absolute URL), text, rel, and target fields.")]
    async fn browser_get_links(&self) -> String {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(BrowserCmd::GetLinks { reply: tx }).await.is_err() {
            return "Error: browser thread unavailable".to_string();
        }
        rx.await.unwrap_or_default()
    }

    /// Extract the main readable text from the page, stripping navigation and ads.
    #[tool(description = "Get the main readable content of the page as JSON with text, wordCount, title, and url fields. Strips navigation, footers, ads, and other noise.")]
    async fn browser_get_readable_content(&self) -> String {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(BrowserCmd::GetReadableContent { reply: tx }).await.is_err() {
            return "Error: browser thread unavailable".to_string();
        }
        rx.await.unwrap_or_default()
    }

    /// Extract all forms and their fields from the page.
    #[tool(description = "Get all forms on the page as a JSON array. Each form includes its fields with type, name, id, placeholder, required, disabled, label, and options (for selects).")]
    async fn browser_get_forms(&self) -> String {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(BrowserCmd::GetForms { reply: tx }).await.is_err() {
            return "Error: browser thread unavailable".to_string();
        }
        rx.await.unwrap_or_default()
    }

    /// Get the raw HTML of the current page.
    #[tool(description = "Get the full HTML source of the current page (document.documentElement.outerHTML).")]
    async fn browser_get_html(&self) -> String {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(BrowserCmd::GetHtml { reply: tx }).await.is_err() {
            return "Error: browser thread unavailable".to_string();
        }
        rx.await.unwrap_or_default()
    }

    /// Click an element identified by a CSS selector.
    #[tool(description = "Click an element on the current page identified by a CSS selector. Returns the tag and id of the clicked element or an error if not found.")]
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
    #[tool(description = "Type text into an input or textarea element identified by a CSS selector. Fires input and change events so React/Vue/Angular state updates correctly.")]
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

#[tool_handler(name = "obscura-browser", version = "0.2.0")]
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
