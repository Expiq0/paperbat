# Changelog

All notable changes to Paperbat are documented in this file.

## 1.1.4

### Security Fix, Issue #14, Linux `.deb`, Lazy Localization & Render Cache
- **Security — True Redaction Scrubbing (`crates/pdf-core/src/redact.rs`)**: Fixed redaction leaving recoverable text, orphaned content streams, shared images, nested Form XObjects, form field values/popups, and accessibility text copies in saved PDFs. Also fixed inherited page attributes (`/MediaBox`, `/CropBox`, `/Rotate`, `/Resources`), WinAnsi accented encoding, rotated/cropped placement, custom checkbox on-states, and CMYK/custom-`/Decode` image compression (ported from `joaquin98gv/paperbat`, with 20 new tests). Users on v1.1.2–v1.1.3 should re-redact sensitive files with v1.1.4.
- **File Opening & Tab Lifecycle (#14)**: Fixed Explorer double-click / "Open with" dropping events (`open-pdf-file` vs `open-file`), buffered cold-start/single-instance file opens until the UI registers listeners, handled quoted / `file://` / relative paths cross-platform, and prevented `DocumentStudio` from tearing down when switching or opening a second tab.
- **Lazy-Loaded JSON Localization (18 Languages, #13)**: Replaced hardcoded strings with flat JSON packs under `apps/desktop/src-ui/locales/` (`en`, `fr`, `es`, `de`, `id`, `pt`, `it`, `nl`, `pl`, `ru`, `uk`, `tr`, `vi`, `ja`, `ko`, `zh`, `hi`, `ar` with RTL support). Only the active locale loads into memory (~7 KB gzip on average), plus offline custom `.json` pack import via the language selector, Menu, or Command Palette.
- **Linux `.deb` Packaging & Tray Safety**: Added `bundle.linux.deb` config in `tauri.conf.json` and a `build-desktop-linux` job in `.github/workflows/release.yml` (`ubuntu-24.04`, `--bundles deb`). Made tray icon creation non-fatal on Linux, stopped hiding windows to tray when no tray host is present, and wired `Ctrl+Q`.
- **Render Cache & Encrypted PDF Prompt**: Added thread-safe `PdfRenderCache` (LRU parsed PDF docs + rendered page PNGs, invalidated by file size/mtime) in `pdf-core` and managed it in Tauri state. Added `PdfError::PasswordRequired` and an in-app password prompt when opening encrypted PDFs.
- **Bug Fixes**: Wired all previously unhandled All Tools entries (`highlight`, `split`, `insert_blank`, `export_docx`, `export_md`, `export_html`, `export_images`, `create_template`, `insert_image`, `compare`, `sanitize`, `text`); added `@media print` CSS for clean printing; added unsaved-changes confirmation when closing dirty tabs; fixed inherited `/Rotate` in `inspect_pdf` and Unicode case-expansion byte offsets in `search_text`; replaced hardcoded footer version with `env!("CARGO_PKG_VERSION")`.

## 1.1.3

### Direct PDF Text Selection, Open Word (.docx) Files, Resizable Sidebars & UI Polish
- **Direct On-Page Text Selection**: Added a transparent 1:1 aligned `.pdf-text-layer` over every rendered PDF page in Select mode, sorted in natural reading order so users can highlight, double-click, `Ctrl+C` copy, and `Ctrl+A` select text directly on the page (and across all inspector panels).
- **Open Word (`.docx`) Documents Directly Offline**: Pure-Rust `pdf_core::docx_to_pdf` reads `word/document.xml` in memory (capped at 16 MiB, zero disk extraction) and converts Word files into multi-page selectable PDFs via File Open (`Ctrl+O`), CLI arguments, or drag-and-drop.
- **Draggable Resizable Sidebars**: Left and right sidebars across Home Dashboard and Document Studio can be smoothly dragged wider/narrower (persisted in `localStorage`, double-click divider to reset) with full word-wrapping in Extracted Text.
- **Exact `±10%` `Ctrl+Scroll` Zoom**: Calibrated discrete mouse-wheel `Ctrl+Scroll`, `Ctrl+=`/`Ctrl+-`, and right-rail buttons to exact `10%` steps (`30%–400%`) while preserving smooth proportional touchpad pinch-to-zoom.
- **Flagship UI Polish**: Fixed responsive Home grid at 125% Windows DPI, removed promotional copy from app chrome, and compacted the top bar language switcher.

## 1.1.2

### Security Patch & Hardening Release (0 CVEs across 615 locked crates)
- **Dependency Security Patches (`0 CVEs` verified via OSV.dev / RustSec)**:
  - Upgraded `zip` `2.6.1` → `9.9.0` (eliminates `CVE-2026-115905`, `CVE-2026-115909`, `CVE-2026-115906`, `RUSTSEC-2026-0367/0368/0369`).
  - Upgraded `base64` `0.22` → `0.23`.
- **True Content-Stream Redaction (`crates/pdf-core/src/annotate.rs`)**:
  - Upgraded `add_redact_rect` from visual-only masking to permanent forensic redaction: strips every underlying text (`Tj`/`TJ`/`'`/`"`) and embedded image (`Do`) operator whose bounding box intersects the redaction rectangle, removes overlapping `/Annots` annotations, and burns the opaque black box on top — verified by regression test confirming zero extractable secret leakage.
- **Hardened MCP Stdio Server (`apps/cli/src/mcp.rs`)**:
  - Blocked overwriting pre-existing symlinks inside `--write-root` in `check_write_file`.
  - Replaced unbounded `stdin.lock().lines()` with a fixed-budget `read_bounded_line` reader (`MAX_JSONRPC_LINE_BYTES = 4 MiB`) that drains oversized frames without unbounded memory allocation.
- **Atomic Saves & Key Scrubbing (`crates/pdf-core`)**:
  - Switched all `pdf-core` PDF mutations to atomic write-temp-and-rename (`save_doc_atomic`), preventing source corruption on interrupted or in-place saves.
  - Explicitly scrubbed stack 256-bit `file_key` buffers immediately after AES-256 PDF encryption.

## 1.1.1

### Acrobat Shortcuts, PowerPoint Slide Navigation, Presentation Mode & Binary Minimization
- **Full Acrobat & PowerPoint Slide Navigation**:
  - `ArrowDown` / `Enter` / `Space` scroll down smoothly and automatically flip to the next slide/page at the bottom edge (or immediately on full-viewport 16:9 PowerPoint slides); `ArrowUp` / `Shift+Space` flip back at the top edge.
  - `ArrowRight` / `PageDown` / `N` / `J` and `ArrowLeft` / `PageUp` / `P` / `K` flip slides/pages immediately; `Home` / `End` jump to first/last page.
  - Mouse wheel / trackpad scroll flips slides cleanly at viewport edges with cooldown protection.
  - **`F11` / `Ctrl+L` Fullscreen Presentation Mode**: hides sidebars and enters native fullscreen (`Esc` exits cleanly), plus dedicated right-rail button.
  - **`H` Hand Pan Tool**: click-and-drag panning on zoomed documents (with quick-rail toggle button and `V`/`Esc` return to Select).
  - **Dynamic `Ctrl+0` (Fit Page) & `Ctrl+2` (Fit Width)** calculated from live viewport and PDF page dimensions; **`Ctrl+Shift+=` / `Ctrl+Shift+-`** rotate pages CW/CCW; **`F4` / `F8`** toggle left/right panels.
  - **60 FPS Touchpad & Touchscreen Pinch-to-Zoom**: smooth CSS transform preview with 130 ms debounced `hayro` re-render and clickable live zoom `%` pill.
- **Editable Document Properties (`Ctrl+D`)**: live editing of PDF Title, Author, Subject, and Keywords directly inside the Metadata inspector drawer (`pdf_core::update_metadata`).
- **Realistic Hand-Tilted Vector Rubber Stamps**: `-6.5°` rotated double-bordered vector ink stamps with translucent wash, 5-point flanking stars, dividers, and deterministic ink micro-flecks.
- **24–26% Smaller Binaries with Zero Feature Loss**:
  - Removed unused `lopdf/embed_image` feature that pulled in `rav1e` (AV1 encoder), `exr`, `tiff`, `gif`, `qoi`, `dds`, `hdr`, `pnm`, `tga` while keeping 100% of PNG/JPEG/WebP/BMP support.
  - Hybrid release profile (`opt-level = "s"` globally with `opt-level = 3` preserved on `pdf-core`, `hayro`, `hayro-interpret`, `vello_cpu`, `image`, `flate2`), shrinking NSIS installer to **4.61 MB**, MSI to **6.22 MB**, Portable to **11.32 MB**, and CLI+MCP to **7.50 MB**.
  - Zero clippy warnings across all 4 crates (`pdf-core`, `paperbat-cli`, `paperbat-desktop`, `paperbat-ui`) and untracked auto-generated Tauri schema files.

## 1.1.0

### 100% Pure-Rust UI Rewrite & Security Hardening
- **Pure-Rust Leptos WASM Frontend (`apps/desktop/src-ui`, `#![forbid(unsafe_code)]`)**: Replaced the entire TypeScript/React/Node.js frontend with pure-Rust **Leptos 0.8 + Trunk** WebAssembly — zero TypeScript, zero Node.js, zero `node_modules`, keeping the exact Acrobat-grade visual design and all 34 tools.
- **`Ctrl+K` Command Palette**: Instant fuzzy-searchable launcher for every tool, view, and action.
- **Autosave & Crash Recovery**: Automatically saves active session tabs and offers one-click recovery after unexpected closure.
- **10-Language UI (`i18n`)**: English, Bahasa Indonesia, Español, Deutsch, Français, 日本語, 中文, Português, Русский, and Italiano.
- **Bespoke Origami-Bat Icon**: New app emblem across desktop icons, taskbar, System Tray, wordmarks, and social banner.
- **Hardened MCP Sandboxing & Release Security**:
  - Added `--read-root`, `--write-root`, `--read-only`, and `--max-file-mb` path-jail access gating to `paperbat mcp`.
  - Enforced workspace-wide `#![forbid(unsafe_code)]`, release `overflow-checks = true`, `lto = "fat"`, `strip = true`, `panic = "abort"`, strict zero-network Tauri CSP (`connect-src 'none'`), atomic `.pdf` saves, and session temp cleanup on exit.

## 1.0.0

Initial public release of **Paperbat** — a free, 100% offline Adobe Acrobat alternative built in pure Rust (`#![forbid(unsafe_code)]`), shipping as a native Desktop PDF Studio, single-binary CLI, and 22-tool MCP server.

### Highlights
- **Pure-Rust Engine (`crates/pdf-core`, `#![forbid(unsafe_code)]`)**:
  - CPU rasterization via `hayro 0.10` with embedded fonts and CMaps (`34.6 ms` for 150 DPI PNG).
  - True in-place PDF content-stream editing (`edit_in_place`): click existing text to edit, re-color, bold, move, or delete directly from the stream; Find & Replace; replace or delete embedded image XObjects.
  - Native PDF `/SMask` soft-mask transparency for drawn/typed signatures and inserted RGBA images.
  - PDF 2.0 AES-256 encryption & decryption, permanent black redaction, and `/Info` + XMP metadata sanitization.
  - Pure-Rust offline exporters: editable Word (`.docx` OOXML ZIP), Markdown (`.md`), standalone HTML5 (`.html`), PNG, and JPEG.
  - Pro tools: visual pixel + text diff (`compare`), 0–100 print preflight audit, AcroForm listing & filling, bookmarks/outlines, `/CropBox` cropping, headers/footers/page numbers/Bates numbering, burst split, 4 pure-Rust PDF templates, and offline TF extractive summary.
- **Desktop PDF Studio (`apps/desktop`, Tauri 2.0 + React 19)**:
  - Acrobat-grade 2-view workspace (Home Dashboard, Multi-Tab Studio, 34-tool All Tools Directory, Organize Pages drag-and-drop Grid, and PDF Spaces *"Work across files"*).
  - Live session Undo/Redo (`Ctrl+Z` / `Ctrl+Y`), Dark Studio & Light Paper themes + Document Paper Invert, native OS drag-and-drop, and standard Acrobat keyboard shortcuts.
  - Windows integration: **5.91 MB** NSIS installer & **8.45 MB** MSI installer with `.pdf` file association, single-instance tab forwarding, and lingering System Tray quick launcher.
- **CLI & 22-Tool MCP Server (`apps/cli`, `12.46 MB` single binary)**:
  - 30 CLI subcommands (29 PDF operations + `mcp`).
  - Built-in JSON-RPC 2.0 stdio MCP server (`paperbat mcp`) exposing 22 typed tools for Claude Code, Claude Desktop, Cursor, Codex, and Antigravity.
