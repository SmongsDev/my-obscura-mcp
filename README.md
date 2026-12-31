<h2 align="center">Obscura</h2>

<p align="center">
  <strong>Rust-native headless browser with built-in MCP server — no Chrome required</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/rust-1.75%2B-orange" alt="Rust 1.75+" />
  <img src="https://img.shields.io/badge/MCP-stdio-blue" alt="MCP stdio" />
  <img src="https://img.shields.io/badge/version-0.4.0-green" alt="v0.4.0" />
  <img src="https://img.shields.io/badge/license-Apache--2.0-lightgrey" alt="Apache-2.0" />
</p>

---

## What is Obscura?

**Obscura** is a Rust-based headless browser engine that provides both a Chrome DevTools Protocol (CDP) server and an MCP (Model Context Protocol) server. Run web automation, scraping, and AI-agent workflows without Chrome, Chromium, or Node.js — just a single native binary (~25MB download, ~78MB unpacked) with AI-optimized content extraction.

---

## Why Obscura?

| Feature | Obscura | puppeteer-mcp | playwright-mcp |
|---------|---------|---------------|----------------|
| Chrome required | ❌ No | ✅ Yes | ✅ Yes |
| Binary size | ~78MB | N/A (needs Node+Chrome) | N/A (needs Node+Chromium) |
| AI-native extraction | ✅ LP domain | ❌ No | ❌ No |
| Language | Rust | Node.js | Node.js |
| Dep. services | ❌ None | Node.js ecosystem | Node.js ecosystem |

---

## Quick Start

### Download prebuilt binary (recommended)

**Linux x86_64:**
```bash
curl -fsSL https://github.com/SmongsDev/my-obscura-mcp/releases/latest/download/obscura-x86_64-unknown-linux-gnu.tar.gz | tar xz
chmod +x obscura && sudo mv obscura /usr/local/bin/
obscura --version
```

**Linux ARM64:**
```bash
curl -fsSL https://github.com/SmongsDev/my-obscura-mcp/releases/latest/download/obscura-aarch64-unknown-linux-gnu.tar.gz | tar xz
chmod +x obscura && sudo mv obscura /usr/local/bin/
obscura --version
```

**macOS (Apple Silicon):**
```bash
curl -fsSL https://github.com/SmongsDev/my-obscura-mcp/releases/latest/download/obscura-aarch64-apple-darwin.tar.gz | tar xz
chmod +x obscura && sudo mv obscura /usr/local/bin/
obscura --version
```

**macOS (Intel):**
```bash
curl -fsSL https://github.com/SmongsDev/my-obscura-mcp/releases/latest/download/obscura-x86_64-apple-darwin.tar.gz | tar xz
chmod +x obscura && sudo mv obscura /usr/local/bin/
obscura --version
```

**Windows (PowerShell):**
```powershell
$ProgressPreference = 'SilentlyContinue'
Invoke-WebRequest -Uri "https://github.com/SmongsDev/my-obscura-mcp/releases/latest/download/obscura-x86_64-pc-windows-msvc.zip" -OutFile obscura.zip
Expand-Archive obscura.zip -DestinationPath .
.\obscura.exe --version
```

---

## Build from Source

**Prerequisites**: Rust 1.75+ (install via [rustup.rs](https://rustup.rs))

```bash
cargo build --release
```

**Note**: First build takes ~5 minutes due to V8 compilation. Subsequent builds use cached artifacts.

The binary will be at `target/release/obscura`.

---

## MCP Setup

### Claude Desktop (macOS / Linux / Windows)

Edit `~/.config/Claude/claude_desktop_config.json` (or `%APPDATA%\Claude\claude_desktop_config.json` on Windows):

```json
{
  "mcpServers": {
    "obscura": {
      "command": "~/.cargo/bin/obscura",
      "args": ["mcp"]
    }
  }
}
```

**Note**: Replace `~/.cargo/bin/obscura` with the full path to your binary if it's not in the default Cargo installation directory.

Restart Claude Desktop. Obscura tools will appear in the Tools panel.

### Cursor

Edit `.cursor/mcp.json`:

```json
{
  "mcpServers": {
    "obscura": {
      "command": "~/.cargo/bin/obscura",
      "args": ["mcp"]
    }
  }
}
```

Restart Cursor.

### Claude Code (CLI)

Add to your Claude Code settings:

```bash
# ~/.claude/settings.json or ~/.claude/settings.local.json
{
  "mcpServers": {
    "obscura": {
      "command": "~/.cargo/bin/obscura",
      "args": ["mcp"]
    }
  }
}
```

Then restart the Claude Code CLI.

---

## Available Tools

Obscura keeps one current page. Call `browser_navigate` first, then use the other tools on that page.

| Tool | Description |
|------|-------------|
| `browser_navigate` | Load a URL and make it the current page. |
| `browser_get_markdown` | Whole page as Markdown, keeping headings, links, and lists. |
| `browser_get_readable_content` | Main text only, without navigation or ads, plus a word count. |
| `browser_get_html` | Full page HTML after scripts have run. |
| `browser_get_metadata` | Title, description, canonical URL, OpenGraph, Twitter Card, and all meta tags. |
| `browser_get_links` | All links as `{ href, text, rel, target }`. |
| `browser_get_forms` | Forms and their fields, labels, and select options. |
| `browser_click` | Click an element by CSS selector. Follows links and submits forms. |
| `browser_type_text` | Set the value of an input or textarea and fire input/change events. |
| `browser_select_option` | Choose an option in a select dropdown by value or visible text. |
| `browser_press_key` | Press a key, e.g. Enter to submit a search box. |
| `browser_wait_for_selector` | Wait until an element appears, for content that loads late. |
| `browser_evaluate` | Evaluate a JavaScript expression on the page. |

**Limitations**

- `browser_click` runs handlers added with `addEventListener`, but not inline `onclick` attributes.
- `browser_press_key` reaches handlers on the element and its ancestors, but not ones on `document` or `window`.
- `localhost` and private IP addresses are blocked. `file://` URLs are allowed, so the server can read local files its user can read.

### Docker

```bash
docker build -t obscura-mcp .
docker run -i --rm obscura-mcp
```

The image is x86_64 only and installs the release binary pinned in the [Dockerfile](Dockerfile).

### Stealth Mode

`obscura serve --stealth` and `obscura fetch --stealth` block known trackers. TLS fingerprint impersonation also needs a build with `--features stealth`; the prebuilt binaries do not include it. The MCP server has no stealth option.

---

## License

Apache 2.0 — see [LICENSE](LICENSE)

---

<details>
<summary>한국어</summary>

## 개요

**Obscura**는 Chrome 없이 웹 자동화, 스크래핑, AI 에이전트 워크플로우를 실행할 수 있는 Rust 기반 헤드리스 브라우저 엔진입니다. CDP(Chrome DevTools Protocol) 서버와 MCP(Model Context Protocol) 서버를 제공하며, 단일 네이티브 바이너리(다운로드 ~25MB, 압축 해제 ~78MB)로 구동되며 AI 최적화 콘텐츠 추출 기능을 갖추고 있습니다.

---

## 제공 도구

현재 페이지는 하나입니다. `browser_navigate`를 먼저 호출한 뒤 나머지 도구를 사용합니다.

| 도구 | 설명 |
|------|------|
| `browser_navigate` | URL을 열어 현재 페이지로 설정 |
| `browser_get_markdown` | 페이지 전체를 Markdown으로 변환 (제목·링크·목록 유지) |
| `browser_get_readable_content` | 네비게이션·광고를 뺀 본문 텍스트와 단어 수 |
| `browser_get_html` | 스크립트 실행 후의 전체 HTML |
| `browser_get_metadata` | 제목, 설명, 카노니컬 URL, OpenGraph, Twitter Card, 전체 meta 태그 |
| `browser_get_links` | 전체 링크 `{ href, text, rel, target }` |
| `browser_get_forms` | 폼과 필드, 레이블, select 옵션 |
| `browser_click` | CSS 셀렉터로 요소 클릭. 링크 이동과 폼 제출 포함 |
| `browser_type_text` | input·textarea 값을 설정하고 input/change 이벤트 발생 |
| `browser_select_option` | select 드롭다운에서 값 또는 표시 텍스트로 옵션 선택 |
| `browser_press_key` | 키 입력. 예: Enter로 검색창 제출 |
| `browser_wait_for_selector` | 늦게 로드되는 요소가 나타날 때까지 대기 |
| `browser_evaluate` | 현재 페이지에서 JavaScript 표현식 평가 |

**제한 사항**

- `browser_click`은 `addEventListener`로 등록한 핸들러만 실행하며, 인라인 `onclick` 속성은 실행하지 않습니다.
- `browser_press_key`는 요소와 상위 요소의 핸들러만 실행하며, `document`나 `window`의 핸들러는 실행하지 않습니다.
- `localhost`와 사설 IP는 차단됩니다. `file://` URL은 허용되므로 실행 사용자가 읽을 수 있는 로컬 파일을 읽을 수 있습니다.

---

## 스택

- **언어**: Rust 1.75+ · Tokio `current_thread`
- **JS 엔진**: Deno Core / V8
- **HTML 파싱**: html5ever
- **MCP 프레임워크**: rmcp

---

## 라이선스

Apache 2.0 — [LICENSE](LICENSE) 참고

</details>
