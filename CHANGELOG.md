# Changelog

All notable changes to Paperbat are documented in this file.

## 1.1.4

### Redaction fix, file open, text editor, signing, updates, and localization
- **Redaction scrubbing (`crates/pdf-core/src/redact.rs`)**: Fixed redaction leaving recoverable text, orphaned content streams, shared images, nested Form XObjects, form field values/popups, and accessibility text copies in saved PDFs. Also fixed inherited page attributes (`/MediaBox`, `/CropBox`, `/Rotate`, `/Resources`), WinAnsi accented encoding, rotated/cropped placement, custom checkbox on-states, and CMYK/custom-`/Decode` image compression (ported from `joaquin98gv/paperbat`, with regression tests). Users on v1.1.2 to v1.1.3 should re-redact sensitive files with v1.1.4.
- **Direct text editing and Word-ribbon controls (`crates/pdf-core/src/fonts.rs`, `edit_in_place.rs`, `annotate.rs`)**: Fixed scaled-CTM and fractional-`Tf` font inflation, fixed zoom-out inline textarea scaling (`.pdf-edit-layer` container-query wrapper), fixed right/centered line re-anchoring so edited centered titles stay centered and dragged blocks anchor where dropped, and merged spaced TOC dot leaders (plus WinAnsi `...` and bullet glyph fixes). Added a pure-Rust OS TrueType font scanner and embedder (`/FontFile2`, WinAnsi `/Widths`) with subset-name matching (e.g. `TimesNewRomanPS-BoldMT` to system `Times New Roman`), plus pure-Rust Arabic contextual shaping, Lam-Alef ligatures, bidi run ordering, and Type0 `Identity-H` `/CIDToGIDMap` `/ToUnicode` fallback embedding so Arabic edits and replacements preserve original encodings and Arabic-Indic digits (`0x0660` to `0x0669`) when available or embed a matching OS font with zero new crates and zero lossy `'?'` glyphs. Added a resizable, edge-snap dockable (Left / Float / Right) Word-ribbon editor with font family, size + `A^`/`Av` steppers, case transform (`Aa`), clear formatting, `B`/`I`/`U`/`S`, subscript/superscript, text and highlight colors, Left/Center/Right/Justify alignment, bullets/numbering, indent, line height, and letter spacing for both Edit PDF and Add Text.
- **34-tool scaling, overlay, and resource fixes (`fonts.rs`, `edit_in_place.rs`, `annotate.rs`, `forms_bookmarks.rs`, `document_studio.rs`, `app.rs`, `all_tools_view.rs`)**: Fixed inherited `/Resources` handling in `fonts.rs` and `replace_pdf_image`, preserved PNG/WebP transparency with `/SMask` when replacing images (and dropped stale `/SMask` entries when replacing with opaque JPEG), auto-fitted long diagonal watermarks along both rotated axes, fixed `Ctrl+2`/`Ctrl+0` Fit Width and Fit Page zoom math (removing the 1.333x under-scale), scaled Freehand Draw SVG previews in PDF points (`stroke-width: 2.6`), scaled and made Sticky Note pins draggable, added live aspect-locked `<img>` previews for Insert Image (`cmd_read_image_preview`), routed tool launches to the last active document tab with a sequence counter so re-clicking the same tool works reliably, and listed all 8 templates in All Tools.
- **Page-level text alignment (`crates/pdf-core/src/edit_in_place.rs`, `document_studio.rs`)**: Computed page content column bounds from existing horizontal margins (supporting asymmetric binding margins like 4 cm left / 3 cm right). Explicit Left, Center, Right, and Justify clicks now align edited text across the full page column, and the live inline editor box expands symmetrically or to page margins as you type instead of clipping inside the old text span.
- **Android arm64 build readiness (ported from `h94687820/paperbat-android`)**: Gated desktop tray, `tauri-plugin-single-instance`, and `reqwest`/`native-tls` updater code on `target_os = "android"`, added `/system/fonts` and `/product/fonts` scanning in `pdf-core`, and added a manual `workflow_dispatch` `android-apk` job in `.github/workflows/ci.yml` without adding new crates or enabling automatic Actions runs.
- **Continuous multi-page scrolling and quiet status bar (`document_studio.rs`, `render.rs`)**: Switched normal reading mode to continuous vertical scrolling across all pages with pre-sized page boxes, eager prioritized background preloading (`MAX_CACHED_PAGES = 200`), scroll-synced page counter, and smooth jumps from thumbnails, bookmarks, and search (keeping single-slide flipping for `F11` Presentation Mode). Removed noisy "N text blocks detected" status spam.
- **Home screen redesign, real thumbnails, and 8 templates (`home_view.rs`, `pro_tools.rs`)**: Added lazy cached first-page PDF thumbnails in Recent Files (list and grid views), inline SVG illustrations on hero cards, a "For you" row (Default PDF App, Chrome/Edge/Firefox handoff guide, Offline Summary), and a PDF Spaces spotlight card. Rebuilt Invoice, Resume, Meeting Notes, and Event Flyer into print-grade vector layouts and added Cover Letter, Project Proposal, Mutual NDA, and landscape Certificate (8 total) with category filters.
- **Default PDF App integration (`nsis/hooks.nsh`, `src-tauri/src/lib.rs`, `app.rs`)**: Added per-user Windows `HKCU` ProgID (`Paperbat.PDF`), `Capabilities`, and `RegisteredApplications` registration via NSIS hook and portable-exe command, a one-click jump to `ms-settings:defaultapps?registeredAppUser=Paperbat`, Linux `xdg-mime` support, macOS Finder `RunEvent::Opened` routing, and a copyable browser setup guide for Chrome, Edge, and Firefox.
- **Multi-page signing and signature properties (`crates/pdf-core/src/sign.rs`, `apps/cli`)**: Added multi-page signature stamping (`Current page`, `All pages`, `Page range` in Desktop; `--pages` in CLI) sharing one embedded `/SMask` image XObject across pages. Added offline `/FT /Sig` inspection (`Signature Properties` drawer in Desktop; `paperbat signatures` in CLI) with certificate details (subject, issuer, serial, validity, SHA-256 fingerprint) and CMS `messageDigest` verification over `/ByteRange`.
- **Opt-in GitHub Releases updater (`apps/desktop/src-tauri/src/updater.rs`)**: Added manual "Check for Updates" (Menu, `Ctrl+K`, footer version button) and an opt-in startup check toggle (off by default). Checks `github.com/TargetZero1/paperbat/releases/latest`, verifies downloaded assets against `SHA256SUMS.txt` before launching the installer or swapping the portable binary, and keeps WebView CSP strictly offline.
- **File opening and tab lifecycle (#14)**: Fixed Explorer double-click / "Open with" event mismatch (`open-pdf-file` vs `open-file`), buffered cold-start/single-instance opens until the UI registers listeners, handled quoted / `file://` / relative paths, and stopped `DocumentStudio` from remounting when switching tabs.
- **Native OS printing and Print Preview Studio (#17)**: Replaced bare JS `window.print()` with a pure-Rust cross-platform 2-column Print Preview Studio (`apps/desktop/src-tauri/src/printing.rs`, `document_studio.rs`, `styles.css`) featuring a live sheet preview, orientation, Fit/Actual/Custom scaling, margins, grayscale output, odd/even subset filtering, reverse order, copies, 200/300 DPI, Windows `System.Drawing.Printing.PrintDocument`, and macOS/Linux `lp`. Fixed `@media print` DOM isolation (`app-main-stage`) so toolbars and app chrome never print and the System Print Dialog fallback renders only the document pages.
- **Fill & Sign and overlay WYSIWYG sizing (`signature_modal.rs`, `sign.rs`, `annotate.rs`, `forms_bookmarks.rs`, `document_studio.rs`)**: Auto-cropped transparent margins on drawn and typed signatures before exporting PNG, added proportional 4-corner resizing down to compact boxes, preserved image aspect ratio (`contain`) in both `stamp_signature_png_pages` and `insert_image_on_page`, removed the inflated minimum stamp floor so small stamps render at the exact box size, made Add Text previews draggable with click-anchored center/right alignment, fixed rotated-page dimension double-swapping, and generated sized `/AP /N` appearance streams when filling AcroForm text fields (fixing oversized `0 Tf` rendering).
- **Compact lazy-loaded JSON localization (18 languages, #13)**: Moved UI strings into compact flat JSON packs under `apps/desktop/src-ui/locales/` (`en`, `fr`, `es`, `de`, `id`, `pt`, `it`, `nl`, `pl`, `ru`, `uk`, `tr`, `vi`, `ja`, `ko`, `zh`, `hi`, `ar` with RTL support, 758 keys each), loading only the active language on demand plus custom `.json` pack import.
- **Create PDF from Scan and Insert Pages from File (#19)**: Added zero-crate hardware scanner capture (`apps/desktop/src-tauri/src/scanner.rs`) using Windows `WIA.CommonDialog` via PowerShell (`-STA`, `CREATE_NO_WINDOW`) and Linux SANE `scanimage`, with clear fallback guidance on macOS/other platforms and a tray/menu/Home/All Tools/Command Palette entry (`Create PDF from Scan`). Added `pdf_core::insert_file_pages_after` (CLI `paperbat insert-file`, Desktop Studio drawer, Organize Pages Grid toolbar, All Tools, and Command Palette) to insert pages from another PDF, Word (`.docx`), or image directly after the current or selected page. Also fixed `merge_pdfs` page ordering to preserve input order with a `Vec` instead of sorting by `ObjectId`, and switched `images_to_pdf` to content-based format sniffing (`ImageReader::with_guessed_format`) for driver-returned scan images.
- **Multi-platform packaging and tray safety**: Fixed `tauri.conf.json` (`category: "Productivity"`, `src-ui/Trunk.toml` relative path), configured Linux `.deb` + `.AppImage` and macOS `.dmg` jobs in `release.yml`, made tray icon creation non-fatal on Linux, and wired `Ctrl+Q`.
- **Render cache and encrypted PDF prompt**: Added `PdfRenderCache` (LRU parsed docs + rendered page PNGs, invalidated on file change), `PdfError::PasswordRequired` password prompt modal, inherited `/Rotate` in `inspect_pdf`, Unicode case-expansion fix in `search_text`, All Tools wiring, print CSS, and dirty-tab close confirmation.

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
