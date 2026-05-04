use serde_json::{json, Value};

use crate::dispatch::CdpContext;

pub async fn handle(
    method: &str,
    _params: &Value,
    ctx: &mut CdpContext,
    session_id: &Option<String>,
) -> Result<Value, String> {
    match method {
        "getMarkdown" => {
            let page = ctx.get_session_page_mut(session_id).ok_or("No page")?;
            let code = r#"
(function() {
    function toMd(el, depth) {
        if (!el) return '';
        var out = '';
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
            case 'ul': case 'ol':
                return '\n' + children + '\n';
            case 'li':
                var parent = el.parentNode;
                var isOrdered = parent && parent.tagName && parent.tagName.toLowerCase() === 'ol';
                var bullet = isOrdered ? '1. ' : '- ';
                return bullet + children.trim() + '\n';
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
            case 'div': case 'section': case 'article': case 'main': case 'aside': case 'nav': case 'header': case 'footer':
                return '\n' + children;
            case 'span': return children;
            default: return children;
        }
    }
    var body = document.body || document.documentElement;
    var md = toMd(body, 0);
    md = md.replace(/\n{3,}/g, '\n\n').trim();
    return md;
})()
"#;
            let result = page.evaluate(code);
            let markdown = result.as_str().unwrap_or("").to_string();
            Ok(json!({ "markdown": markdown }))
        }
        "getMetadata" => {
            let page = ctx.get_session_page_mut(session_id).ok_or("No page")?;
            let code = r#"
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
        ogSiteName: getMeta('og:site_name'),
        twitterCard: getMeta('twitter:card'),
        twitterTitle: getMeta('twitter:title'),
        twitterDescription: getMeta('twitter:description'),
        twitterImage: getMeta('twitter:image'),
        themeColor: getMeta('theme-color'),
        allMeta: allMeta,
    });
})()
"#;
            let raw = page.evaluate(code);
            let parsed: serde_json::Value = serde_json::from_str(raw.as_str().unwrap_or("{}")).unwrap_or(json!({}));
            Ok(json!({ "metadata": parsed }))
        }
        "getLinks" => {
            let page = ctx.get_session_page_mut(session_id).ok_or("No page")?;
            let code = r#"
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
                links.push({ href: abs, text: text.substring(0, 200), rel: rel, target: target, raw: href });
            } catch(e) {
                links.push({ href: href, text: text.substring(0, 200), rel: rel, target: target, raw: href });
            }
        }
    });
    return JSON.stringify(links);
})()
"#;
            let raw = page.evaluate(code);
            let links: serde_json::Value = serde_json::from_str(raw.as_str().unwrap_or("[]")).unwrap_or(json!([]));
            Ok(json!({ "links": links }))
        }
        "getStructuredData" => {
            let page = ctx.get_session_page_mut(session_id).ok_or("No page")?;
            let code = r#"
(function() {
    var jsonld = [];
    document.querySelectorAll('script[type="application/ld+json"]').forEach(function(s) {
        try { jsonld.push(JSON.parse(s.textContent)); } catch(e) {}
    });
    var og = {};
    document.querySelectorAll('meta[property^="og:"]').forEach(function(m) {
        og[m.getAttribute('property')] = m.getAttribute('content');
    });
    var twitter = {};
    document.querySelectorAll('meta[name^="twitter:"]').forEach(function(m) {
        twitter[m.getAttribute('name')] = m.getAttribute('content');
    });
    var microdata = [];
    document.querySelectorAll('[itemscope]').forEach(function(el) {
        var item = { type: el.getAttribute('itemtype') || null, properties: {} };
        el.querySelectorAll('[itemprop]').forEach(function(prop) {
            var name = prop.getAttribute('itemprop');
            var val = prop.getAttribute('content') || prop.getAttribute('href') || prop.getAttribute('src') || prop.textContent.trim();
            if (!item.properties[name]) item.properties[name] = [];
            item.properties[name].push(val);
        });
        microdata.push(item);
    });
    return JSON.stringify({ jsonld: jsonld, openGraph: og, twitterCard: twitter, microdata: microdata });
})()
"#;
            let raw = page.evaluate(code);
            let parsed: serde_json::Value = serde_json::from_str(raw.as_str().unwrap_or("{}")).unwrap_or(json!({}));
            Ok(json!({ "structuredData": parsed }))
        }
        "getForms" => {
            let page = ctx.get_session_page_mut(session_id).ok_or("No page")?;
            let code = r#"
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
            let raw = page.evaluate(code);
            let forms: serde_json::Value = serde_json::from_str(raw.as_str().unwrap_or("[]")).unwrap_or(json!([]));
            Ok(json!({ "forms": forms }))
        }
        "getTableData" => {
            let page = ctx.get_session_page_mut(session_id).ok_or("No page")?;
            let code = r#"
(function() {
    var tables = [];
    document.querySelectorAll('table').forEach(function(tbl, ti) {
        var headers = [];
        var rows = [];
        var headerRow = tbl.querySelector('thead tr') || tbl.querySelector('tr');
        if (headerRow) {
            headerRow.querySelectorAll('th, td').forEach(function(cell) {
                headers.push(cell.textContent.trim());
            });
        }
        var allRows = tbl.querySelectorAll('tbody tr, tr');
        allRows.forEach(function(tr, ri) {
            if (ri === 0 && tbl.querySelector('thead')) return;
            var cells = [];
            tr.querySelectorAll('td, th').forEach(function(cell) {
                cells.push(cell.textContent.trim());
            });
            if (cells.length > 0) {
                if (headers.length === cells.length) {
                    var obj = {};
                    headers.forEach(function(h, i) { obj[h || ('col'+i)] = cells[i]; });
                    rows.push(obj);
                } else {
                    rows.push(cells);
                }
            }
        });
        var caption = tbl.querySelector('caption');
        tables.push({
            index: ti,
            caption: caption ? caption.textContent.trim() : null,
            headers: headers,
            rows: rows,
            rowCount: rows.length,
            colCount: headers.length,
        });
    });
    return JSON.stringify(tables);
})()
"#;
            let raw = page.evaluate(code);
            let tables: serde_json::Value = serde_json::from_str(raw.as_str().unwrap_or("[]")).unwrap_or(json!([]));
            Ok(json!({ "tables": tables }))
        }
        "getReadableContent" => {
            let page = ctx.get_session_page_mut(session_id).ok_or("No page")?;
            let code = r#"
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
               clone.querySelector('.post-body') ||
               clone.querySelector('.entry-content') ||
               clone;
    var text = (main.textContent || '').trim().replace(/[ \t]+/g, ' ').replace(/\n{3,}/g, '\n\n');
    var wordCount = text.split(/\s+/).filter(Boolean).length;
    return JSON.stringify({
        text: text,
        wordCount: wordCount,
        title: document.title || '',
        url: window.location.href,
    });
})()
"#;
            let raw = page.evaluate(code);
            let parsed: serde_json::Value = serde_json::from_str(raw.as_str().unwrap_or("{}")).unwrap_or(json!({}));
            Ok(json!({ "content": parsed }))
        }
        _ => Err(format!("Unknown LP method: {}", method)),
    }
}
