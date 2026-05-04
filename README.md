<p align="center">
  <img src="https://raw.githubusercontent.com/h4ckf0r0day/obscura/main/assets/icon.png" alt="Obscura" width="80" />
</p>

<h2 align="center">Obscura-MCP [Rust]</h2>

<p align="center">
  <strong>CDP extensions for AI agent automation — built on top of <a href="https://github.com/h4ckf0r0day/obscura">h4ckf0r0day/obscura</a></strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/rust-1.75%2B-orange" alt="Rust 1.75+" />
  <img src="https://img.shields.io/badge/CDP-extended-blue" alt="CDP Extended" />
  <img src="https://img.shields.io/badge/version-0.2.0-green" alt="v0.2.0" />
  <img src="https://img.shields.io/badge/license-Apache--2.0-lightgrey" alt="Apache-2.0" />
</p>

---

## What This Is

[Obscura](https://github.com/h4ckf0r0day/obscura) is a lightweight headless browser written in Rust — V8-powered, CDP-compatible, and built for automation at scale. I analyzed its internals, identified gaps in CDP coverage, and implemented missing features that matter for real-world AI agent workflows.

This fork extends Obscura from v0.1.0 to **v0.2.0** with five new CDP domains/features.

---

## What I Added

### 1. `Console` domain — full console capture pipeline

Obscura had no way for a CDP client to receive `console.log` output from page JavaScript. I implemented the complete capture pipeline:

- A JS preload hook (`CONSOLE_PRELOAD`) that wraps `console.log/warn/error/info/debug` and buffers messages into `globalThis.__cdp_console_msgs__`
- `Console.enable` evaluates the preload in the V8 runtime and marks the session as console-enabled
- `drain_console_events` is called after every `Runtime.evaluate` to flush buffered messages as `Runtime.consoleAPICalled` CDP events
- The drain pattern avoids any borrow checker issues by separating the `&mut Page` borrow from the `&mut CdpContext` borrow

```typescript
// Playwright / Puppeteer
page.on('console', msg => console.log('[page]', msg.text()));
await page.evaluate(() => console.log('hello from V8'));
// → [page] hello from V8
```

### 2. `Emulation` domain — device & environment spoofing

Playwright's `page.emulate()` calls `Emulation.*` methods. Without this domain, emulation silently fails. I added:

- `setDeviceMetricsOverride` — patches `window.innerWidth/Height`, `screen.width/Height`, `devicePixelRatio` via `Object.defineProperty`
- `setGeolocationOverride` — installs a mock `navigator.geolocation` with `getCurrentPosition` returning the specified lat/lon/accuracy
- `setUserAgentOverride` — overrides `navigator.userAgent` and syncs the HTTP `User-Agent` header
- No-op stubs for `setTimezoneOverride`, `setLocaleOverride`, `setTouchEmulationEnabled`, etc. (prevents CDP dispatch errors)

```typescript
await page.setViewportSize({ width: 375, height: 812 });  // → setDeviceMetricsOverride
await context.setGeolocation({ latitude: 37.5665, longitude: 126.9780 });
```

### 3. `DOM` mutations — write-back to the live DOM tree

The original DOM domain was read-only. I wired three mutation methods into the actual `DomTree`:

- `DOM.setAttributeValue` — calls `dom.with_node_mut(NodeId::new(node_id), |node| node.set_attribute(...))`  
  `with_node_mut` uses `RefCell` interior mutability so it takes `&self` on `DomTree`, not `&mut self`
- `DOM.removeNode` — calls `dom.remove(NodeId::new(node_id))`
- `DOM.setOuterHTML` — evaluates JS to look up the cached node reference and replace its `outerHTML`

### 4. `Network.getResponseBody` — HTML body retrieval

`Network.getResponseBody` is called by Playwright after navigation to inspect the raw response. I implemented it by evaluating `document.documentElement.outerHTML` in V8 and returning it with `"base64Encoded": false`. Simple, but previously missing.

### 5. `LP` domain extensions — structured AI extraction layer

The `LP` (Language Processing) domain is Obscura's custom AI-oriented extraction surface. The original only had `getMarkdown`. I added six more extraction methods, each backed by a self-contained JS snippet evaluated in V8:

| Method | Returns |
|--------|---------|
| `LP.getMetadata` | title, description, OG tags, Twitter Card, canonical, charset, all meta |
| `LP.getLinks` | all `<a href>` with absolute URL resolution, link text, rel, target |
| `LP.getStructuredData` | JSON-LD scripts, `og:` meta, `twitter:` meta, `[itemscope]` microdata |
| `LP.getForms` | form fields, labels, select options, required/disabled flags |
| `LP.getTableData` | tables as JSON arrays keyed by header row |
| `LP.getReadableContent` | strips nav/footer/ads, finds main content, returns text + word count |

These are designed for LLM tool-use pipelines where you need clean structured data without writing JS in your agent code.

---

## Architecture

```
crates/
├── obscura-cdp/src/domains/
│   ├── console.rs        ← NEW  (Console domain + drain pipeline)
│   ├── emulation.rs      ← NEW  (Emulation domain)
│   ├── dom.rs            ← MODIFIED  (setAttributeValue, removeNode, setOuterHTML)
│   ├── network.rs        ← MODIFIED  (getResponseBody)
│   ├── lp.rs             ← MODIFIED  (+6 extraction methods)
│   ├── runtime.rs        ← MODIFIED  (console drain after evaluate)
│   └── dispatch.rs       ← MODIFIED  (console_enabled flag, new domain routing)
└── obscura-browser/      ← unchanged
omc-scraper/              ← standalone parallel scraper (tokio + reqwest + scraper)
```

---

## Build

```bash
git clone https://github.com/SmongsDev/Obscura-MCP-Rust.git
cd Obscura-MCP-Rust
cargo build --release
```

Requires Rust 1.75+. First build compiles V8 from source (~5 min, cached after).

Start the CDP server:

```bash
./target/release/obscura serve --port 9222
```

---

## Usage with Playwright

```typescript
import { chromium } from 'playwright-core';

const browser = await chromium.connectOverCDP({ endpointURL: 'ws://127.0.0.1:9222' });
const ctx = await browser.newContext();
const page = await ctx.newPage();

// Console capture (new in v0.2.0)
page.on('console', msg => console.log('[page]', msg.text()));

await page.goto('https://example.com');

// Structured extraction via LP domain
const { metadata } = await page.evaluate(() =>
  (window as any).__obscura_lp('getMetadata')
);

// Mobile emulation (new in v0.2.0)
await page.setViewportSize({ width: 390, height: 844 });

await browser.close();
```

---

## Parallel Scraper

`omc-scraper/` is a standalone Rust tool that scrapes 15 URLs concurrently (bounded at 5):

```bash
cd omc-scraper
cargo run --release
```

Uses `futures::stream::iter(urls).map(...).buffered(5).collect().await` for backpressure-safe concurrency. Outputs a JSON array of `{ url, status, title, links, elapsed_ms, error }` per page.

---

## Why This Approach

Obscura's architecture made these extensions natural to add:

- **CDP dispatch is a simple match tree** in `dispatch.rs` — adding a new domain is just adding a routing arm and a handler module
- **V8 evaluation is synchronous from Rust's perspective** — JS snippets that return `JSON.stringify(...)` can be deserialized directly with `serde_json::from_str`, no async FFI needed
- **DomTree uses `RefCell` interior mutability** — mutation methods take `&self` not `&mut self`, so they compose cleanly with immutable closures

The main borrow checker challenge was in `Runtime.evaluate`: after calling `page.evaluate_for_cdp()` (which takes `&mut Page`), calling `drain_console_events` needs `&mut CdpContext` again. Solved by scoping the page borrow inside a block so it drops before the drain call.

---

## License

Apache 2.0 — original Obscura by [h4ckf0r0day](https://github.com/h4ckf0r0day/obscura). Extensions in this fork are original work.
