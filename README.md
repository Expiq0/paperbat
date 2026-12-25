<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/TargetZero1/paperbat/main/docs/wordmark.png">
    <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/TargetZero1/paperbat/main/docs/wordmark.png">
    <img src="https://raw.githubusercontent.com/TargetZero1/paperbat/main/docs/wordmark.png" alt="Paperbat — Pure-Rust Offline PDF Studio, CLI &amp; 22-Tool MCP" width="760">
  </picture>
</p>

<p align="center"><b>Free, 100% offline Adobe Acrobat alternative — Desktop PDF Studio, CLI &amp; 22-Tool MCP Server in pure Rust.</b></p>
<br>

<blockquote>
  <p><b>Expiq0 Edition (v1.1.4) Highlights:</b></p>
  <ul>
    <li><b>Local &amp; Online AI Translation:</b> Built-in translation settings, <b>inline translation</b>, and smoother text selection UX supporting both local (offline) and online AI translation workflows.</li>
    <li><b>Windows x64 Releases:</b> <a href="https://github.com/Expiq0/paperbat/releases/latest">Paperbat_1.1.4_x64-setup.exe</a> (installer), <a href="https://github.com/Expiq0/paperbat/releases/latest">Paperbat-Portable.exe</a> (portable), and <a href="https://github.com/Expiq0/paperbat/releases/latest">paperbat-cli.exe</a> (CLI).</li>
  </ul>
</blockquote>

<br>

<p align="center">
  <a href="https://github.com/TargetZero1/paperbat/releases/latest"><img src="https://img.shields.io/github/v/release/TargetZero1/paperbat?color=e5484d&amp;label=release" alt="Release"></a>
  <img src="https://img.shields.io/badge/unsafe_code-forbid-34d399" alt="forbid(unsafe_code)">
  <img src="https://img.shields.io/badge/100%25%20offline-zero%20telemetry-22c55e" alt="100% Offline, Zero Telemetry">
  <img src="https://img.shields.io/badge/Rust-2024%20Edition-e05a3a" alt="Rust 2024">
  <img src="https://img.shields.io/badge/Windows%20Installer-5.43%20MB-38bdf8" alt="5.43 MB Installer">
  <img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT License">
</p>

<p align="center">
  <a href="#why-paperbat">Why Paperbat</a> ·
  <a href="#desktop-studio">Screenshots</a> ·
  <a href="#speed--footprint">Benchmarks</a> ·
  <a href="#install">Install</a> ·
  <a href="#tools">36 Tools &amp; 22 MCP Tools</a> ·
  <a href="#security--sandboxing">Security</a> ·
  <a href="#cli-quick-reference-32-subcommands">CLI</a> ·
  <a href="#architecture">Architecture</a>
</p>

<br>

<p align="center">
  <img src="https://raw.githubusercontent.com/TargetZero1/paperbat/main/docs/images/paperbat-home.png" alt="Paperbat Home Dashboard — Coral-crimson hero banner, Suggested Tools, pure-Rust Template Gallery, and Starred Recent Files" width="100%">
  <br>
  <sub>Paperbat Home Dashboard — instant offline templates, quick tools, PDF Spaces, and recent documents.</sub>
</p>

---

<table>
<tr>
<td width="33%" valign="top">

### True In-Place Editing
Edit, re-color, bold, resize, move, or delete **existing PDF text and embedded images** directly inside the PDF content stream — never fake white-rectangle coverups. Includes document-wide Find &amp; Replace and instant live Undo/Redo.

</td>
<td width="33%" valign="top">

### Complete Production Suite
Not just a viewer: pure-Rust **Word (`.docx`), Markdown &amp; HTML export**, **0–100 Print Preflight audits**, **pixel + text visual diff**, **Bates numbering**, image-aware compression, `/SMask` signatures, AES-256 encryption, redaction, and AcroForms.

</td>
<td width="33%" valign="top">

### Humans &amp; AI Agents
One `#![forbid(unsafe_code)]` Rust engine powers the **5.43 MB** Tauri 2 + pure-Rust Leptos WASM Desktop Studio (with Windows System Tray, native OS printing, zero-crate WIA/SANE scanning, continuous multi-page scroll, Word-ribbon text editor, system TTF font embedding, Default PDF App settings, pinch-to-zoom, Presentation Mode, and PDF Spaces), a **32-command CLI**, and a built-in **22-tool stdio MCP server**, 100% offline with zero accounts and zero telemetry.

</td>
</tr>
</table>

---

## Why Paperbat

Most free PDF apps stop at viewing, merging, and simple annotations — leaving real document editing, office conversion, print preflight, visual redlining, and legal Bates workflows locked behind $20+/month subscriptions or risky cloud upload websites. **Paperbat ships the entire production workflow offline on day one:**

- **Direct content-stream text &amp; image editing**: click existing text spans on any page to modify copy, font weight, color, size, or position directly in the PDF operators, or click embedded image XObjects to swap or remove them cleanly.
- **Zero-dependency Office &amp; Web export (`15–17 ms`)**: convert PDFs directly to valid Office Open XML **Word (`.docx`)**, clean page-headed **Markdown (`.md`)**, standalone **HTML5 (`.html`)**, or **150 DPI PNG/JPEG** in pure Rust — no LibreOffice, no Python, no cloud API.
- **Automated Print &amp; Archival Preflight (`0–100` score)**: audit unembedded fonts, low-resolution images, metadata leaks, encryption flags, and page-size mismatches from the Desktop UI, CI scripts (`--json`), or AI agents (`pdf_preflight`).
- **Visual Pixel + Text Compare (Redline Diff)**: compare two revisions side-by-side to get an exact `% pixels changed` metric, added/removed text lines, and a magenta visual-diff PNG overlay — natively inspectable by vision-capable AI models over MCP.
- **Legal, Office &amp; Multi-Document Workflows**: sequential **Bates numbering** (`EXH-000001`), headers/footers/page numbers, `/CropBox` margin cropping, image-downsampling compression (`light` / `balanced` / `extreme`), **PDF Spaces** (*"Work across files"* with cross-file search), 8 built-in pure-Rust templates, and **14.6 ms offline extractive summaries** with zero API keys.
- **Strict memory safety (`#![forbid(unsafe_code)]`)**: `crates/pdf-core` forbids `unsafe` at compile time, combining pure-Rust `hayro` rasterization (embedded fonts &amp; CMaps) and `lopdf` structural editing with zero C/C++ PDFium or Poppler DLLs.

---

## Desktop Studio

Every screenshot below is captured directly from Paperbat's real **Tauri 2 + pure-Rust Leptos WASM** UI (zero TypeScript, zero Node.js) rendering PDFs with the pure-Rust `hayro` engine (reproducible via [`docs/capture_screenshots.py`](docs/capture_screenshots.py)).

<p align="center">
  <img src="https://raw.githubusercontent.com/TargetZero1/paperbat/main/docs/images/paperbat-studio.png" alt="Paperbat Document Studio showing a rendered PDF page, All Tools sidebar, floating Quick Action rail, and live 95/100 Print Preflight Audit" width="100%">
  <br>
  <sub>Multi-tab Document Studio with pure-Rust rendering, floating Quick Action rail, and live 0–100 Print &amp; Archival Preflight Audit.</sub>
</p>

<table>
<tr>
<td width="50%"><img src="https://raw.githubusercontent.com/TargetZero1/paperbat/main/docs/images/paperbat-organize.png" alt="Organize Pages Grid showing 6 page cards, multi-select glow, inline blank page insertion, and bulk actions"></td>
<td width="50%"><img src="https://raw.githubusercontent.com/TargetZero1/paperbat/main/docs/images/paperbat-alltools-light.png" alt="All Tools directory in Light Paper theme showing 34 categorized offline PDF tools with instant search"></td>
</tr>
<tr>
<td align="center"><sub>Organize Pages Grid — multi-select, drag-to-reorder, rotate, duplicate &amp; extract</sub></td>
<td align="center"><sub>Light Paper Theme — searchable 34-tool directory (100% free &amp; offline)</sub></td>
</tr>
</table>

---

## Speed &amp; Footprint

<p align="center">
  <img src="https://raw.githubusercontent.com/TargetZero1/paperbat/main/docs/speed.gif" width="760" alt="Paperbat pure-Rust PDF benchmarks: 14.6 ms summary, 15.9 ms Markdown export, 16.5 ms inspect and preflight, 17.3 ms Word docx export, 18.4 ms compress, 20.6 ms AES-256 encrypt, 22.1 ms merge, 34.6 ms 150 DPI PNG render">
</p>

Measured end-to-end (full CLI process launch + PDF parse + output write, median of 3 runs after 1 warm-up) on Windows 11 x64 (`--release`, `lto = "thin"`, `strip = "symbols"`). Reproduce on your own machine with [`docs/bench.ps1`](docs/bench.ps1); the chart is drawn by [`docs/speed_chart.py`](docs/speed_chart.py).

| Artifact / Operation | Paperbat v1.1.2 (Measured) | Notes |
| :--- | :---: | :--- |
| **Windows NSIS Installer (`.exe`)** | **5.43 MB** (v1.1.4) | Includes `.pdf` Default Apps registration, System Tray, 18 languages, opt-in updater |
| **Windows MSI Installer (`.msi`)** | **7.00 MB** (v1.1.4) | Standard Windows Installer package |
| **Standalone CLI + 22-Tool MCP (`.exe`)** | **7.79 MB** (v1.1.4) | Single binary with embedded fonts &amp; CMaps |
| **Portable Desktop App (`.exe`)** | **12.92 MB** (v1.1.4) | Zero-install standalone Tauri 2 + Leptos WASM executable |
| **Offline extractive summary (10 pages)** | **14.6 ms** | Pure-Rust TF scoring, zero API keys |
| **Export 10-page PDF → Markdown (`.md`)** | **15.9 ms** | Clean page-headed Markdown |
| **Inspect / Preflight print audit (10 pages)** | **16.5 ms** | Fonts, low-res images, encryption, 0–100 score |
| **Export 10-page PDF → Word (`.docx`)** | **17.3 ms** | Pure-Rust OOXML ZIP generator |
| **Compress / AES-256 Encrypt (10 pages)** | **18.4 / 20.6 ms** | JPEG downsampling + `save_modern` / PDF 2.0 AES-256 |
| **Merge 15 pages (10 + 5 PDFs)** | **22.1 ms** | Full page-tree &amp; resource preservation |
| **Render page to 150 DPI PNG (`hayro`)** | **34.6 ms** | 100% pure-Rust CPU rasterizer |

---

## Install

### Desktop App &amp; CLI (Windows x64)

Download directly from [**GitHub Releases (`v1.1.4`)**](https://github.com/TargetZero1/paperbat/releases/latest) (every release includes `SHA256SUMS.txt`):

| Package | Size | Best For |
| :--- | :---: | :--- |
| **`Paperbat_1.1.4_x64-setup.exe`** | **5.43 MB** | Windows installer (`.pdf` Default Apps registration, Start Menu, System Tray) |
| **`Paperbat_1.1.4_x64_en-US.msi`** | **7.00 MB** | Enterprise / standard MSI deployment |
| **`Paperbat-Portable.exe`** | **12.92 MB** | Standalone desktop executable (run from USB or any folder) |
| **`paperbat-cli.exe`** | **7.79 MB** | Standalone CLI + 22-tool MCP server for terminals, CI, and AI agents |

Verify your download against `SHA256SUMS.txt` in PowerShell:

```powershell
Get-FileHash .\Paperbat_1.1.4_x64-setup.exe -Algorithm SHA256
```

### Linux (x86_64, Ubuntu 24.04+)

| Package | Size | Best For |
| :--- | :---: | :--- |
| **`Paperbat_1.1.4_amd64.AppImage`** | **82.71 MB** | Portable desktop app (`chmod +x` and run) |
| **`Paperbat_1.1.4_amd64.deb`** | **7.70 MB** | Debian / Ubuntu package (`sudo apt install ./Paperbat_1.1.4_amd64.deb`) |
| **`paperbat-cli-x86_64-unknown-linux-gnu.tar.gz`** | **4.35 MB** | Standalone CLI + 22-tool MCP server |

Verify on Linux with `sha256sum -c SHA256SUMS.txt --ignore-missing`. Prebuilt macOS `.dmg` packages (Apple Silicon and Intel) are tracked in [#15](https://github.com/TargetZero1/paperbat/issues/15); Mac users can build from source in the meantime using the commands under [Build &amp; Test](#build--test).

### AI Agents (22-Tool Stdio MCP Server)

Paperbat's MCP server is strictly **opt-in**, binds **no network ports**, and runs over stdin/stdout only while invoked by your agent.

**Claude Code (sandboxed to specific folders):**

```sh
claude mcp add --scope user paperbat -- /path/to/paperbat-cli.exe mcp --read-root /path/to/pdfs --write-root /path/to/pdfs/out
```

**Claude Desktop, Cursor, Codex, or Antigravity (sandboxed):**

```json
{
  "mcpServers": {
    "paperbat": {
      "command": "/path/to/paperbat-cli.exe",
      "args": [
        "mcp",
        "--read-root", "/path/to/pdfs",
        "--write-root", "/path/to/pdfs/out"
      ]
    }
  }
}
```

---

## Security &amp; Sandboxing

Paperbat is engineered for sensitive documents — contracts, tax filings, medical forms, and IDs. See [`SECURITY.md`](SECURITY.md) for the full security policy.

- **Workspace-wide `#![forbid(unsafe_code)]`**: enforced at compile time across `pdf-core`, `paperbat-cli`, and `paperbat-desktop`, with zero C/C++ PDFium or Poppler DLLs.
- **Hardened release builds**: compiled with `overflow-checks = true`, `lto = "fat"`, `strip = true`, `panic = "abort"`, and `--remap-path-prefix` so local build paths, debug symbols, and unwind tables are stripped from shipped binaries.
- **Zero-network Desktop CSP &amp; session hygiene**: strict offline Tauri 2 Content Security Policy (`connect-src 'self' ipc: http://ipc.localhost`, `script-src 'self' 'wasm-unsafe-eval'`, `object-src 'none'` — blocks 100% of external network hosts while loading the local bundled WASM UI), pure-Rust WebAssembly UI (zero npm/JS dependencies), atomic `.pdf` saves (write temp + rename), and automatic cleanup of per-PID session temp directories on exit.
- **Opt-in MCP Access Gating**: `paperbat mcp` opens zero network ports and supports strict agent containment:

| Flag | Default | Purpose |
| :--- | :---: | :--- |
| `--read-root <DIR>` | *(optional, repeatable)* | Canonicalizes and jails every input read inside approved directories (blocks `../` and symlink escapes) |
| `--write-root <DIR>` | *(optional, repeatable)* | Canonicalizes and jails every output write inside approved directories |
| `--read-only` | `false` | Hides and blocks all 14 mutating/exporting tools (inspection only) |
| `--max-file-mb <N>` | `100` | Rejects oversized hostile files before parsing into memory |

### Build CLI from Source (Windows / macOS / Linux)

```sh
git clone https://github.com/TargetZero1/paperbat.git
cd paperbat
cargo build --release -p paperbat-cli
```

---

## Tools

### Desktop Studio (36 Free Offline Tools)

| Category | Capabilities |
| :--- | :--- |
| **In-Place Editing** | Click existing PDF text to edit, re-color, bold, resize, move, or delete directly in the content stream · Find &amp; Replace across PDF · Click embedded images to replace or delete in place · Insert new PNG/JPEG/WebP image onto page |
| **Annotations &amp; Markup** | Sticky Note comments (`/Annot /Subtype /Text`) · Translucent Highlights (`/ExtGState`) · Freehand Vector Ink drawing · Add Text · Bordered Stamps (`APPROVED`, `CONFIDENTIAL`, `DRAFT`, `PAID`) · Diagonal Watermarks |
| **Create &amp; Convert** | Export PDF → Editable **Word (`.docx`)**, **Markdown (`.md`)**, **HTML (`.html`)**, **PNG (150 DPI)**, **JPEG (150 DPI)**, Plain Text · Images → PDF · **Create PDF from Scan** (Windows WIA / Linux SANE, zero extra crates) · 8 pure-Rust offline Templates (`Invoice`, `Resume`, `Meeting Notes`, `Event Flyer`, `Cover Letter`, `Proposal`, `Mutual NDA`, `Certificate`) |
| **Organize &amp; Assemble** | Full-screen drag-and-drop **Organize Pages Grid** (multi-select, bulk rotate CCW/CW, duplicate, delete, insert blank A4, **insert pages from PDF/Word/image**, **scan page into PDF**, extract selected) · Combine/Merge PDFs · Split ranges (`1-3, 5`) · Burst every N pages · Compress (`light` / `balanced` / `extreme`) · Crop margins (`/CropBox`) · Headers, Footers, Page Numbers &amp; **Bates Numbering** |
| **Sign &amp; Secure** | **Draw + Type Signature Studio** (native PDF `/SMask` soft-mask transparency) · Interactive **AcroForm Field Filler** · **PDF 2.0 AES-256 Encryption** · Unlock PDF · **True Content-Stream Redaction** (permanently strips underlying text, images &amp; annotations) · **Sanitize Metadata** (`/Info` + XMP) |
| **Review &amp; Inspect** | **Visual Compare** (pixel-by-pixel magenta diff + text line diff) · **Preflight Print Audit** (0–100 score, font embedding &amp; low-res image checks) · **Bookmarks / Outline** viewer · Cross-file **PDF Spaces** search · **Offline Quick Summary** |

### 22 MCP Tools (`paperbat mcp`)

| Group | Tool Names |
| :--- | :--- |
| **Read &amp; Inspect** | `pdf_inspect` `pdf_extract_text` `pdf_render_page` *(returns base64 PNG)* `pdf_bookmarks` `pdf_summary` `pdf_preflight` `pdf_compare` *(returns diff JSON + visual diff PNG)* |
| **Organize &amp; Edit** | `pdf_merge` `pdf_split` `pdf_burst` `pdf_compress` `pdf_crop` `pdf_bates` `pdf_insert_blank` `pdf_insert_image` |
| **Forms &amp; Privacy** | `pdf_list_forms` `pdf_fill_forms` `pdf_sanitize` |
| **Create &amp; Export** | `pdf_from_images` `pdf_export_docx` `pdf_export_md` `pdf_export_html` |

### CLI Quick Reference (32 Subcommands)

```sh
paperbat sample -o demo.pdf --pages 10                     # Generate a test PDF
paperbat inspect demo.pdf --json                           # Metadata, pages, dimensions, encryption
paperbat text demo.pdf --pages "1-3, 5"                    # Extract text
paperbat search demo.pdf "invoice"                         # Search text across pages
paperbat preflight demo.pdf --json                         # 0-100 print & font preflight audit
paperbat summary demo.pdf --max-points 5                   # Offline extractive summary
paperbat export-docx demo.pdf -o demo.docx                 # PDF -> Word (.docx)
paperbat export-md demo.pdf -o demo.md                     # PDF -> Markdown (.md)
paperbat export-html demo.pdf -o demo.html                 # PDF -> standalone HTML5
paperbat to-images demo.pdf -o ./pages --dpi 150           # PDF -> PNG / JPEG (hayro)
paperbat from-images -o album.pdf a.png b.jpg              # Images -> PDF
paperbat merge -o combined.pdf a.pdf b.pdf                 # Merge multiple PDFs
paperbat split demo.pdf --pages "1-2, 5" -o subset.pdf     # Extract page ranges
paperbat burst demo.pdf --pages-per-chunk 2 -o ./chunks    # Split into N-page chunks
paperbat rotate demo.pdf --degrees 90 -o rotated.pdf       # Rotate pages
paperbat compress heavy.pdf -o small.pdf --preset balanced # Recompress images & streams
paperbat crop demo.pdf --top 0.05 --bottom 0.05 -o c.pdf   # Crop margins (/CropBox)
paperbat bates demo.pdf --prefix "EXH-" --page-numbers -o b.pdf
paperbat watermark demo.pdf -t "CONFIDENTIAL" -o wm.pdf    # Diagonal watermark
paperbat sign demo.pdf --signature sig.png -o signed.pdf   # Transparent /SMask PNG signature
paperbat insert-blank demo.pdf --after 1 -o plus.pdf       # Insert blank A4 page
paperbat insert-file demo.pdf --file add.docx --after 1 -o merged.pdf # Insert PDF, Word, or image
paperbat insert-image demo.pdf --image logo.png -o img.pdf # Insert image onto page
paperbat protect demo.pdf -p secret -o locked.pdf          # PDF 2.0 AES-256 encrypt
paperbat unlock locked.pdf -p secret -o unlocked.pdf       # Decrypt PDF
paperbat sanitize demo.pdf -o clean.pdf                    # Strip /Info & XMP metadata
paperbat compare v1.pdf v2.pdf --page 1 --diff-output d.png
paperbat bookmarks demo.pdf --json                         # List outline bookmarks
paperbat forms demo.pdf --json                             # List AcroForm fields
paperbat fill-forms form.pdf --field Name=Alice -o out.pdf # Fill AcroForm fields
paperbat mcp                                               # Start JSON-RPC 2.0 stdio MCP server
```

---

## Acrobat Keyboard Shortcuts &amp; Windows Integration

Paperbat mirrors standard Adobe Acrobat navigation and native Windows desktop ergonomics:

| Shortcut | Action | Shortcut | Action |
| :--- | :--- | :--- | :--- |
| `Ctrl+K` | Command Palette (36 tools) | `Ctrl+Z` / `Ctrl+Y` | Live Undo / Redo |
| `Ctrl+O` | Open PDF | `Ctrl+F` | Search text in document |
| `Ctrl+S` / `Ctrl+Shift+S` | Save / Save As | `Ctrl+F` | Search text in document |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Zoom In / Out / Fit | `Ctrl+Shift+Plus` / `Minus` | Rotate page CW / CCW |
| `V` / `H` | Select / Hand Pan | `T` / `U` / `S` / `D` | Text / Highlight / Sticky Note / Draw |
| `←` / `→` or `PgUp` / `PgDn` | Previous / Next page | `Home` / `End` | First / Last page |
| `Ctrl+W` | Close active tab | `?` | Open Shortcuts Cheat Sheet |

- **Pure-Rust UI + 18 Languages + Crash Recovery**: built with Leptos WASM and Tauri 2 (no TypeScript, no Node.js). Translations load lazily from compact JSON files (`en`, `fr`, `es`, `de`, `id`, `pt`, `it`, `nl`, `pl`, `ru`, `uk`, `tr`, `vi`, `ja`, `ko`, `zh`, `hi`, `ar` with RTL), plus custom `.json` pack import offline. Includes opt-in GitHub Releases update checking (off by default, SHA-256 verified) and automatic session recovery after unexpected close.
- **Lingering Windows System Tray**: closing the window minimizes Paperbat to the system tray for instant relaunch, with right-click quick actions (**Open Paperbat**, **Open PDF...**, **New Sample PDF**, **Quit**).
- **Single-instance `.pdf` file association**: double-clicking any `.pdf` in Windows Explorer opens it directly as a new tab inside your running Paperbat window.
- **Dual Themes + Night Paper Mode**: instant toggle between **Dark Studio** and **Light Paper** themes, plus one-click Document Paper Invert for late-night reading.
- **Native OS Drag-and-Drop**: drop any `.pdf` to open it, or drop `.png`/`.jpg`/`.webp` images to convert them straight into a PDF.

---

## Architecture

One shared `#![forbid(unsafe_code)]` Rust crate powers every surface — Desktop, CLI, and MCP — so rendering, edits, and exports stay 100% consistent across human and agent workflows.

```mermaid
flowchart LR
    subgraph Surfaces
        UI["Desktop Studio<br/>(Tauri 2 + Pure-Rust Leptos WASM)"]
        CLI["paperbat CLI<br/>(32 subcommands)"]
        MCP["MCP Server<br/>(22 stdio JSON-RPC tools)"]
    end

    subgraph Core["crates/pdf-core — #![forbid(unsafe_code)]"]
        R["hayro 0.10<br/>Pure-Rust Rasterizer<br/>(embedded fonts + CMaps)"]
        E["lopdf 0.48<br/>In-Place Content Stream,<br/>AES-256, Forms, /SMask"]
        X["Exporters &amp; Pro Tools<br/>OOXML .docx, .md, .html,<br/>Visual Diff, Preflight, Summary"]
    end

    UI --> Core
    CLI --> Core
    MCP --> Core
```

```text
paperbat/
├── crates/pdf-core/           # Shared pure-Rust PDF engine (#![forbid(unsafe_code)])
├── apps/cli/                  # Single-binary `paperbat` CLI + 22-tool stdio MCP server
├── apps/desktop/src-ui/       # 100% Pure-Rust Leptos WASM frontend (zero TypeScript/Node)
├── apps/desktop/src-tauri/    # Tauri 2.0 native Windows/macOS/Linux shell + System Tray
├── docs/                      # Reproducible bench.ps1, speed_chart.py, brand assets
└── .github/workflows/         # CI & multi-OS Release workflow
```

---

## Build &amp; Test

Requires **Rust 1.92+** (Edition 2024) — **zero Node.js or npm required**.

```sh
# Format, lint, and run all pure-Rust engine + CLI integration tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p pdf-core -p paperbat-cli

# Build or run the pure-Rust Tauri 2 + Leptos WASM desktop studio
rustup target add wasm32-unknown-unknown
cargo install trunk tauri-cli
cd apps/desktop/src-tauri
cargo tauri dev       # Live desktop development (Trunk + Tauri 2)
cargo tauri build     # Build native release installers (.exe / .msi / .dmg / .AppImage)
```

---

## Roadmap

- **v1.1**: Offline OCR for scanned PDFs (`ocrs` / optional Tesseract engine), automated macOS `.dmg` &amp; Linux `.AppImage` / `.deb` release builds, PKCS#7 / X.509 cryptographic digital signatures, and Windows Explorer right-click context menu integration.
- **v1.2**: Table-aware Excel (`.xlsx`) export, batch multi-document CLI pipeline mode, and custom vector stamp templates.

See [`CONTRIBUTING.md`](CONTRIBUTING.md) and [`CHANGELOG.md`](CHANGELOG.md) to get involved.

---

## Star History

<a href="https://star-history.com/#TargetZero1/paperbat&Date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=TargetZero1/paperbat&type=Date&theme=dark">
    <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=TargetZero1/paperbat&type=Date">
    <img alt="Star history chart" src="https://api.star-history.com/svg?repos=TargetZero1/paperbat&type=Date" width="600">
  </picture>
</a>

---

## License

MIT — see [LICENSE](LICENSE).

Not affiliated with Adobe Inc. Adobe and Acrobat are registered trademarks of Adobe Inc.
