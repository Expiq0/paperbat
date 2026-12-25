use crate::i18n::use_i18n;
use crate::icons::*;
use leptos::prelude::*;

#[derive(Clone, Copy)]
struct ToolDef {
    id: &'static str,
    label: &'static str,
    description: &'static str,
    color: &'static str,
    keywords: &'static [&'static str],
    icon: &'static str,
}

#[derive(Clone, Copy)]
struct ToolCategory {
    id: &'static str,
    title: &'static str,
    tools: &'static [ToolDef],
}

const ALL_TOOLS_CATEGORIES: &[ToolCategory] = &[
    ToolCategory {
        id: "edit",
        title: "Edit & Annotate",
        tools: &[
            ToolDef {
                id: "edit",
                label: "Edit PDF",
                description: "Edit existing text and images in-place directly on the page.",
                color: "#38bdf8",
                keywords: &["edit", "text", "image", "in-place", "replace", "modify"],
                icon: IC_EDIT,
            },
            ToolDef {
                id: "add_text",
                label: "Add Text Box",
                description: "Insert crisp custom text blocks anywhere on any page.",
                color: "#60a5fa",
                keywords: &["type", "text", "box", "label", "write"],
                icon: IC_TYPE,
            },
            ToolDef {
                id: "comment",
                label: "Sticky Note Comment",
                description: "Pin review comments and feedback notes to exact coordinates.",
                color: "#f59e0b",
                keywords: &["note", "sticky", "comment", "review", "annotation"],
                icon: IC_COMMENT,
            },
            ToolDef {
                id: "highlight",
                label: "Highlight",
                description: "Draw translucent marker highlights over important passages.",
                color: "#eab308",
                keywords: &["highlight", "marker", "yellow", "annotate"],
                icon: IC_HIGHLIGHT,
            },
            ToolDef {
                id: "draw",
                label: "Freehand Ink Draw",
                description: "Sketch smooth vector ink annotations with custom colors.",
                color: "#fb7185",
                keywords: &["draw", "ink", "pen", "freehand", "sketch"],
                icon: IC_PEN,
            },
            ToolDef {
                id: "stamp",
                label: "Add Stamp",
                description: "Place APPROVED, CONFIDENTIAL, DRAFT, or PAID visual stamps.",
                color: "#ef4444",
                keywords: &["stamp", "approved", "confidential", "draft", "paid"],
                icon: IC_STAMP,
            },
            ToolDef {
                id: "watermark",
                label: "Add Watermark",
                description: "Apply tiled or centered diagonal text watermarks across pages.",
                color: "#22d3ee",
                keywords: &["watermark", "branding", "diagonal", "opacity"],
                icon: IC_DROPLET,
            },
            ToolDef {
                id: "insert_image",
                label: "Insert Image",
                description: "Embed PNG or JPEG graphics and logos onto any PDF page.",
                color: "#a78bfa",
                keywords: &["image", "photo", "logo", "picture", "png", "jpeg"],
                icon: IC_IMAGE,
            },
        ],
    },
    ToolCategory {
        id: "create",
        title: "Create & Convert",
        tools: &[
            ToolDef {
                id: "export_docx",
                label: "Export to Word (.docx)",
                description: "Convert PDF content into an editable Microsoft Word document.",
                color: "#2563eb",
                keywords: &["word", "docx", "convert", "export", "document"],
                icon: IC_FILE,
            },
            ToolDef {
                id: "export_md",
                label: "Export to Markdown (.md)",
                description: "Extract structured Markdown text ready for docs and notes.",
                color: "#10b981",
                keywords: &["markdown", "md", "notes", "obsidian", "export"],
                icon: IC_EXPORT,
            },
            ToolDef {
                id: "export_html",
                label: "Export to HTML",
                description: "Export clean web-ready HTML with preserved document structure.",
                color: "#f97316",
                keywords: &["html", "web", "browser", "export"],
                icon: IC_GLOBE,
            },
            ToolDef {
                id: "export_images",
                label: "Export to PNG / JPEG",
                description: "Render every PDF page as crisp high-DPI PNG or JPEG images.",
                color: "#f43f5e",
                keywords: &["png", "jpeg", "jpg", "image", "render", "raster"],
                icon: IC_IMAGE,
            },
            ToolDef {
                id: "images_to_pdf",
                label: "Images to PDF",
                description: "Bundle multiple PNG or JPEG photos into a single clean PDF.",
                color: "#8b5cf6",
                keywords: &["create", "images", "photos", "scan", "convert"],
                icon: IC_UPLOAD,
            },
            ToolDef {
                id: "scan_to_pdf",
                label: "Create PDF from Scan",
                description: "Acquire pages from a local Windows WIA or Linux SANE scanner directly into a new PDF.",
                color: "#06b6d4",
                keywords: &["scan", "scanner", "wia", "sane", "capture", "create", "paper"],
                icon: IC_SCANNER,
            },
            ToolDef {
                id: "create_template",
                label: "Create from Template",
                description: "Generate Invoice, Resume, Meeting Notes, Event Flyer, Proposal, Letter, Syllabus, or Weekly Planner PDFs.",
                color: "#ec4899",
                keywords: &["template", "invoice", "resume", "flyer", "meeting", "proposal", "letter", "syllabus", "planner"],
                icon: IC_GRID,
            },
        ],
    },
    ToolCategory {
        id: "organize",
        title: "Organize & Assemble",
        tools: &[
            ToolDef {
                id: "combine",
                label: "Combine Files (Merge)",
                description: "Merge two or more PDFs into one unified document.",
                color: "#fb7185",
                keywords: &["merge", "combine", "join", "bind", "append"],
                icon: IC_LAYERS,
            },
            ToolDef {
                id: "organize",
                label: "Organize Pages Grid",
                description: "Visually reorder, rotate, duplicate, or delete pages in a grid.",
                color: "#38bdf8",
                keywords: &["organize", "reorder", "rotate", "delete", "grid", "pages"],
                icon: IC_GRID,
            },
            ToolDef {
                id: "split",
                label: "Split / Extract Pages",
                description: "Pull specific page ranges out into a new standalone PDF.",
                color: "#0ea5e9",
                keywords: &["split", "extract", "range", "separate"],
                icon: IC_SCISSORS,
            },
            ToolDef {
                id: "burst",
                label: "Burst Into Chunks",
                description: "Automatically split a large PDF into equal multi-page chunks.",
                color: "#14b8a6",
                keywords: &["burst", "chunk", "batch", "divide"],
                icon: IC_COPY,
            },
            ToolDef {
                id: "compress",
                label: "Compress PDF",
                description: "Reduce file size with fast, lossless, or balanced compression.",
                color: "#f97316",
                keywords: &["compress", "shrink", "optimize", "size", "reduce"],
                icon: IC_COMPRESS,
            },
            ToolDef {
                id: "crop",
                label: "Crop Pages",
                description: "Trim excess whitespace and adjust page margins cleanly.",
                color: "#84cc16",
                keywords: &["crop", "trim", "margin", "resize"],
                icon: IC_CROP,
            },
            ToolDef {
                id: "insert_blank",
                label: "Insert Blank Page",
                description: "Add a fresh blank sheet after any page in your document.",
                color: "#6366f1",
                keywords: &["blank", "insert", "add page", "new page"],
                icon: IC_PLUS,
            },
            ToolDef {
                id: "insert_from_file",
                label: "Insert Pages from File",
                description: "Insert pages from another PDF, Word (.docx), or image after the current page.",
                color: "#818cf8",
                keywords: &["insert", "append", "file", "pdf", "docx", "image", "add pages"],
                icon: IC_FILE_PLUS,
            },
            ToolDef {
                id: "bates",
                label: "Headers / Footers & Bates",
                description: "Stamp page numbers, custom headers, footers, or legal Bates IDs.",
                color: "#a855f7",
                keywords: &["header", "footer", "bates", "numbering", "legal"],
                icon: IC_HASH,
            },
        ],
    },
    ToolCategory {
        id: "sign_secure",
        title: "Sign & Secure",
        tools: &[
            ToolDef {
                id: "sign",
                label: "Fill & Sign",
                description: "Draw or type a transparent signature and place it anywhere.",
                color: "#a78bfa",
                keywords: &["sign", "signature", "draw", "type", "autograph"],
                icon: IC_PEN,
            },
            ToolDef {
                id: "forms",
                label: "Fill PDF Forms",
                description: "Inspect and fill interactive AcroForm fields and checkboxes.",
                color: "#3b82f6",
                keywords: &["form", "acroform", "fields", "fill", "checkbox"],
                icon: IC_CLIPBOARD,
            },
            ToolDef {
                id: "protect",
                label: "Protect PDF (AES-256)",
                description: "Encrypt your PDF with AES-256 password protection.",
                color: "#22c55e",
                keywords: &["protect", "encrypt", "password", "aes", "lock", "security"],
                icon: IC_LOCK,
            },
            ToolDef {
                id: "unlock",
                label: "Unlock PDF",
                description: "Remove password protection from a PDF you have access to.",
                color: "#eab308",
                keywords: &["unlock", "decrypt", "remove password"],
                icon: IC_UNLOCK,
            },
            ToolDef {
                id: "redact",
                label: "Redact PDF",
                description: "Permanently black out sensitive regions before sharing.",
                color: "#ef4444",
                keywords: &["redact", "blackout", "privacy", "censor", "sensitive"],
                icon: IC_EYE_OFF,
            },
            ToolDef {
                id: "sanitize",
                label: "Sanitize Hidden Metadata",
                description: "Strip author names, tool history, and hidden metadata tags.",
                color: "#14b8a6",
                keywords: &["sanitize", "metadata", "clean", "privacy", "strip"],
                icon: IC_SHIELD,
            },
        ],
    },
    ToolCategory {
        id: "review",
        title: "Review & Inspect",
        tools: &[
            ToolDef {
                id: "compare",
                label: "Compare Files (Visual Diff)",
                description: "Compare two PDF revisions side by side to spot every change.",
                color: "#f43f5e",
                keywords: &["compare", "diff", "changes", "revisions", "visual"],
                icon: IC_COMPARE,
            },
            ToolDef {
                id: "preflight",
                label: "Preflight Print Audit",
                description: "Inspect fonts, page sizes, color spaces, and print readiness.",
                color: "#f59e0b",
                keywords: &["preflight", "print", "audit", "fonts", "inspect"],
                icon: IC_PRINT,
            },
            ToolDef {
                id: "bookmarks",
                label: "Bookmarks & Outline",
                description: "Browse and jump through the document table of contents.",
                color: "#06b6d4",
                keywords: &["bookmarks", "outline", "toc", "chapters", "navigation"],
                icon: IC_BOOKMARK,
            },
            ToolDef {
                id: "text",
                label: "Extract All Text",
                description: "Pull clean plain text from every page for copying or analysis.",
                color: "#60a5fa",
                keywords: &["extract", "text", "plain", "copy", "ocr"],
                icon: IC_LIST,
            },
        ],
    },
    ToolCategory {
        id: "ai_offline",
        title: "Inspect & Multi-File",
        tools: &[
            ToolDef {
                id: "spaces",
                label: "PDF Spaces",
                description: "Group multiple PDFs to cross-search, summarize, and combine locally.",
                color: "#ec4899",
                keywords: &[
                    "spaces",
                    "multi-file",
                    "collection",
                    "cross-search",
                    "workspace",
                ],
                icon: IC_LAYERS,
            },
            ToolDef {
                id: "summary",
                label: "Document Summary",
                description: "Extract key sentences, word counts, and reading time.",
                color: "#a855f7",
                keywords: &["summary", "ai", "offline", "key points", "tldr", "insights"],
                icon: IC_SPARKLES,
            },
        ],
    },
];

#[component]
pub fn AllToolsView(
    active_doc_name: Signal<Option<String>>,
    on_select_tool: Callback<String>,
    on_back: Callback<()>,
) -> impl IntoView {
    let i18n = use_i18n();
    let (query, set_query) = signal(String::new());
    let (active_category, set_active_category) = signal::<&'static str>("all");

    let total_count: usize = ALL_TOOLS_CATEGORIES.iter().map(|c| c.tools.len()).sum();

    let filtered_categories = Signal::derive(move || {
        let q = query.get().trim().to_ascii_lowercase();
        let cat_filter = active_category.get();

        ALL_TOOLS_CATEGORIES
            .iter()
            .filter(|cat| cat_filter == "all" || cat.id == cat_filter)
            .filter_map(|cat| {
                let cat_title = i18n.t(&format!("tools.cat.{}", cat.id), cat.title);
                let matched: Vec<(ToolDef, String, String)> = cat
                    .tools
                    .iter()
                    .copied()
                    .filter_map(|tool| {
                        let label = i18n.t(&format!("tools.{}.label", tool.id), tool.label);
                        let desc = i18n.t(&format!("tools.{}.desc", tool.id), tool.description);
                        let hit = q.is_empty()
                            || label.to_ascii_lowercase().contains(&q)
                            || desc.to_ascii_lowercase().contains(&q)
                            || cat_title.to_ascii_lowercase().contains(&q)
                            || tool.label.to_ascii_lowercase().contains(&q)
                            || tool.description.to_ascii_lowercase().contains(&q)
                            || tool.keywords.iter().any(|kw| kw.contains(q.as_str()));
                        hit.then_some((tool, label, desc))
                    })
                    .collect();
                if matched.is_empty() {
                    None
                } else {
                    Some((cat.id, cat_title, matched))
                }
            })
            .collect::<Vec<_>>()
    });

    let match_count = Signal::derive(move || {
        filtered_categories
            .get()
            .iter()
            .map(|(_, _, tools)| tools.len())
            .sum::<usize>()
    });

    view! {
        <div class="all-tools-page">
            <div class="all-tools-container">
                <header class="all-tools-header">
                    <div>
                        <div style="display:flex;align-items:center;gap:10px;flex-wrap:wrap">
                            <button
                                type="button"
                                class="btn btn-sm"
                                on:click=move |_| on_back.run(())
                                title=move || i18n.t("common.back", "Back")
                            >
                                {svg_icon(IC_ARROW_LEFT, 14, "currentColor")}
                                <span>{move || i18n.t("common.back", "Back")}</span>
                            </button>
                            <h1 class="all-tools-title">{move || i18n.t("nav.all_tools", "All tools")}</h1>
                            {move || {
                                active_doc_name.get().map(|doc| {
                                    view! {
                                        <span class="organize-badge accent" title=move || i18n.t("tools.active_doc_hint", "Tools will open directly on this PDF")>
                                            {svg_icon(IC_FILE, 12, "currentColor")}
                                            <span>{format!(" {doc}")}</span>
                                        </span>
                                    }
                                })
                            }}
                        </div>
                        <p class="all-tools-subtitle">
                            {move || i18n.tf("tools.subtitle", "{count} tools for editing, converting, organizing, and securing PDFs.", &[("count", &total_count.to_string())])}
                        </p>
                    </div>

                    <button
                        type="button"
                        class="rail-btn"
                        on:click=move |_| on_back.run(())
                        title=move || i18n.t("tools.close", "Close All Tools")
                        aria-label=move || i18n.t("tools.close", "Close All Tools")
                    >
                        {svg_icon(IC_X, 16, "currentColor")}
                    </button>
                </header>

                <div class="all-tools-controls">
                    <div class="all-tools-search">
                        {svg_icon(IC_SEARCH, 15, "currentColor")}
                        <input
                            type="text"
                            autofocus=true
                            prop:value=move || query.get()
                            on:input=move |ev| set_query.set(event_target_value(&ev))
                            placeholder=move || i18n.t("tools.search_placeholder", "Search tools (e.g. sign, merge, docx, redact, bates)…")
                        />
                        <Show when=move || !query.get().is_empty()>
                            <button
                                type="button"
                                class="all-tools-clear-btn"
                                on:click=move |_| set_query.set(String::new())
                                aria-label=move || i18n.t("tools.clear_search", "Clear search")
                            >
                                {svg_icon(IC_X, 14, "currentColor")}
                            </button>
                        </Show>
                    </div>

                    <div class="all-tools-pills" role="tablist" aria-label=move || i18n.t("tools.categories_aria", "Tool categories")>
                        <button
                            type="button"
                            role="tab"
                            aria-selected=move || if active_category.get() == "all" { "true" } else { "false" }
                            class=move || if active_category.get() == "all" { "all-tools-pill active" } else { "all-tools-pill" }
                            on:click=move |_| set_active_category.set("all")
                        >
                            {move || i18n.tf("tools.all_pill", "All ({count})", &[("count", &total_count.to_string())])}
                        </button>
                        {ALL_TOOLS_CATEGORIES
                            .iter()
                            .map(|cat| {
                                let cid = cat.id;
                                let title = cat.title;
                                let key = format!("tools.cat.{cid}");
                                view! {
                                    <button
                                        type="button"
                                        role="tab"
                                        aria-selected=move || if active_category.get() == cid { "true" } else { "false" }
                                        class=move || if active_category.get() == cid { "all-tools-pill active" } else { "all-tools-pill" }
                                        on:click=move |_| set_active_category.set(cid)
                                    >
                                        {move || i18n.t(&key, title)}
                                    </button>
                                }
                            })
                            .collect_view()}
                    </div>
                </div>

                <Show when=move || !query.get().trim().is_empty()>
                    <div style="font-size:12px;color:var(--text-muted)">
                        {move || {
                            let c = match_count.get().to_string();
                            let trimmed = query.get().trim().to_string();
                            i18n.tf("tools.showing_matches", "Showing {count} tool(s) matching “{query}”", &[("count", &c), ("query", &trimmed)])
                        }}
                    </div>
                </Show>

                {move || {
                    let cats = filtered_categories.get();
                    if cats.is_empty() {
                        let q_display = query.get();
                        view! {
                            <div class="all-tools-empty">
                                <div style="opacity:0.5">{svg_icon(IC_SEARCH, 26, "currentColor")}</div>
                                <strong style="color:var(--text);font-size:14px">
                                    {i18n.tf("tools.empty_title", "No tools match “{query}”", &[("query", &q_display)])}
                                </strong>
                                <p style="font-size:12.5px">
                                    {move || i18n.t("tools.empty_hint", "Try searching for “merge”, “sign”, “word”, “compress”, or “redact”.")}
                                </p>
                                <button
                                    type="button"
                                    class="btn btn-sm"
                                    on:click=move |_| {
                                        set_query.set(String::new());
                                        set_active_category.set("all");
                                    }
                                >
                                    {move || i18n.t("tools.reset_filters", "Reset filters")}
                                </button>
                            </div>
                        }
                        .into_any()
                    } else {
                        cats.into_iter()
                            .map(|(_cat_id, cat_title, tools)| {
                                let count = tools.len();
                                view! {
                                    <section class="all-tools-category">
                                        <div class="all-tools-category-header">
                                            <h2>{cat_title}</h2>
                                            <span class="all-tools-category-count">{count}</span>
                                        </div>
                                        <div class="all-tools-grid">
                                            {tools
                                                .into_iter()
                                                .map(|(tool, label, desc)| {
                                                    let tid = tool.id;
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class="all-tools-card"
                                                            on:click=move |_| on_select_tool.run(tid.to_string())
                                                        >
                                                            <div
                                                                class="all-tools-card-icon"
                                                                style=format!("color:{}", tool.color)
                                                            >
                                                                {svg_icon(tool.icon, 19, "currentColor")}
                                                            </div>
                                                            <div class="all-tools-card-body">
                                                                <span class="all-tools-card-title">{label}</span>
                                                                <span class="all-tools-card-desc">{desc}</span>
                                                            </div>
                                                        </button>
                                                    }
                                                })
                                                .collect_view()}
                                        </div>
                                    </section>
                                }
                            })
                            .collect_view()
                            .into_any()
                    }
                }}
            </div>
        </div>
    }
}
