use crate::i18n::use_i18n;
use crate::icons::*;
use crate::tauri_api::{self, format_bytes};
use crate::types::RecentFileEntry;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

#[derive(Clone, Copy)]
struct TemplateDef {
    kind: &'static str,
    title_key: &'static str,
    title: &'static str,
    sub_key: &'static str,
    subtitle: &'static str,
    gradient: &'static str,
    accent: &'static str,
}

const TEMPLATES: &[TemplateDef] = &[
    TemplateDef {
        kind: "invoice",
        title_key: "tpl.invoice.title",
        title: "Invoice",
        sub_key: "tpl.invoice.sub",
        subtitle: "Clean billing sheet",
        gradient: "linear-gradient(135deg, #be123c, #e11d48)",
        accent: "#e11d48",
    },
    TemplateDef {
        kind: "resume",
        title_key: "tpl.resume.title",
        title: "Resume",
        sub_key: "tpl.resume.sub",
        subtitle: "Modern engineer CV",
        gradient: "linear-gradient(135deg, #1d4ed8, #0284c7)",
        accent: "#1d4ed8",
    },
    TemplateDef {
        kind: "meeting_notes",
        title_key: "tpl.meeting.title",
        title: "Meeting Notes",
        sub_key: "tpl.meeting.sub",
        subtitle: "Agenda & actions",
        gradient: "linear-gradient(135deg, #047857, #10b981)",
        accent: "#059669",
    },
    TemplateDef {
        kind: "flyer",
        title_key: "tpl.flyer.title",
        title: "Event Flyer",
        sub_key: "tpl.flyer.sub",
        subtitle: "Bold announcement",
        gradient: "linear-gradient(135deg, #6d28d9, #a855f7)",
        accent: "#7c3aed",
    },
];

fn render_template_wireframe(kind: &'static str, accent: &'static str) -> AnyView {
    match kind {
        "invoice" => view! {
            <div class="tpl-sheet" aria-hidden="true">
                <div class="tpl-row-between">
                    <div class="tpl-bar" style=format!("width:38%;background:{accent}") />
                    <div class="tpl-line tpl-line-dark" style="width:22%" />
                </div>
                <div class="tpl-row-between" style="margin-top:2px">
                    <div style="width:46%;display:flex;flex-direction:column;gap:3px">
                        <div class="tpl-line" style="width:85%" />
                        <div class="tpl-line tpl-line-light" style="width:65%" />
                    </div>
                    <div style="width:30%;display:flex;flex-direction:column;gap:3px;align-items:flex-end">
                        <div class="tpl-line" style="width:90%" />
                        <div class="tpl-line tpl-line-light" style="width:60%" />
                    </div>
                </div>
                <div class="tpl-table">
                    <div class="tpl-row-between">
                        <div class="tpl-line tpl-line-dark" style="width:54%" />
                        <div class="tpl-line tpl-line-dark" style="width:18%" />
                    </div>
                    <div class="tpl-row-between">
                        <div class="tpl-line tpl-line-light" style="width:48%" />
                        <div class="tpl-line" style="width:16%" />
                    </div>
                    <div class="tpl-row-between">
                        <div class="tpl-line tpl-line-light" style="width:60%" />
                        <div class="tpl-line" style="width:20%" />
                    </div>
                    <div class="tpl-row-between" style="margin-top:3px">
                        <div />
                        <div class="tpl-bar" style=format!("width:32%;height:5px;background:{accent}") />
                    </div>
                </div>
            </div>
        }
        .into_any(),
        "resume" => view! {
            <div class="tpl-sheet" aria-hidden="true">
                <div class="tpl-row" style="gap:6px">
                    <div class="tpl-avatar" style=format!("background:{accent}") />
                    <div style="flex:1;display:flex;flex-direction:column;gap:3px">
                        <div class="tpl-bar" style="width:62%;height:5px;background:#0f172a" />
                        <div class="tpl-line" style=format!("width:44%;background:{accent};opacity:0.7") />
                    </div>
                </div>
                <div style="display:grid;grid-template-columns:0.75fr 1.25fr;gap:6px;margin-top:4px;flex:1">
                    <div style="display:flex;flex-direction:column;gap:4px;border-right:1px solid #e2e8f0;padding-right:4px">
                        <div class="tpl-line tpl-line-dark" style="width:75%" />
                        <div class="tpl-line tpl-line-light" style="width:90%" />
                        <div class="tpl-line tpl-line-light" style="width:70%" />
                        <div class="tpl-line tpl-line-dark" style="width:65%;margin-top:3px" />
                        <div class="tpl-line tpl-line-light" style="width:85%" />
                    </div>
                    <div style="display:flex;flex-direction:column;gap:4px">
                        <div class="tpl-line" style=format!("width:55%;background:{accent}") />
                        <div class="tpl-line" style="width:96%" />
                        <div class="tpl-line tpl-line-light" style="width:88%" />
                        <div class="tpl-line tpl-line-dark" style="width:50%;margin-top:2px" />
                        <div class="tpl-line tpl-line-light" style="width:92%" />
                    </div>
                </div>
            </div>
        }
        .into_any(),
        "meeting_notes" => {
            let widths = [82u32, 70, 88, 62];
            view! {
                <div class="tpl-sheet" aria-hidden="true">
                    <div class="tpl-bar" style=format!("width:100%;height:7px;background:{accent}") />
                    <div class="tpl-row-between" style="margin-top:1px">
                        <div class="tpl-line tpl-line-dark" style="width:52%" />
                        <div class="tpl-line tpl-line-light" style="width:24%" />
                    </div>
                    <div style="display:flex;flex-direction:column;gap:5px;margin-top:4px">
                        {widths
                            .into_iter()
                            .enumerate()
                            .map(|(idx, w)| {
                                let dot_bg = if idx < 2 { accent } else { "#cbd5e1" };
                                view! {
                                    <div class="tpl-row" style="gap:5px">
                                        <div class="tpl-check-dot" style=format!("background:{dot_bg}") />
                                        <div class="tpl-line" style=format!("width:{w}%") />
                                    </div>
                                }
                            })
                            .collect_view()}
                    </div>
                </div>
            }
            .into_any()
        }
        _ => view! {
            <div class="tpl-sheet" aria-hidden="true">
                <div
                    class="tpl-flyer-hero"
                    style=format!("background:linear-gradient(135deg, {accent}, #c084fc)")
                >
                    <div class="tpl-line" style="width:68%;background:rgba(255,255,255,0.92)" />
                    <div class="tpl-line" style="width:46%;background:rgba(255,255,255,0.62)" />
                </div>
                <div style="display:flex;flex-direction:column;align-items:center;gap:4px;margin-top:4px">
                    <div class="tpl-line tpl-line-dark" style="width:74%" />
                    <div class="tpl-line tpl-line-light" style="width:86%" />
                    <div class="tpl-bar" style=format!("width:44%;height:5px;background:{accent};margin-top:3px") />
                </div>
            </div>
        }
        .into_any(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HomeNav {
    Recent,
    Starred,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    List,
    Grid,
}

#[component]
pub fn HomeView(
    recent_files: ReadSignal<Vec<RecentFileEntry>>,
    on_open_file: Callback<()>,
    on_open_path: Callback<String>,
    on_open_spaces: Callback<()>,
    on_open_all_tools: Callback<()>,
    on_toggle_star: Callback<String>,
    on_combine_files: Callback<()>,
    on_images_to_pdf: Callback<()>,
    on_create_sample: Callback<()>,
    on_create_template: Callback<String>,
    on_quick_action: Callback<String>,
) -> impl IntoView {
    let i18n = use_i18n();
    let (nav, set_nav) = signal(HomeNav::Recent);
    let (search, set_search) = signal(String::new());
    let (view_mode, set_view_mode) = signal(ViewMode::List);

    let init_sidebar_w = tauri_api::storage_get("paperbat.home.sidebar_w")
        .and_then(|s| s.parse::<f32>().ok())
        .map(|v| v.clamp(170.0, 360.0))
        .unwrap_or(232.0);
    let (sidebar_w, set_sidebar_w) = signal::<f32>(init_sidebar_w);
    let (resizing_sidebar, set_resizing_sidebar) = signal(false);
    let resize_anchor = StoredValue::new_local(None::<(f32, f32)>);

    let starred_count =
        Signal::derive(move || recent_files.get().iter().filter(|f| f.starred).count());

    let filtered_files = Signal::derive(move || {
        let q = search.get().trim().to_ascii_lowercase();
        let current_nav = nav.get();
        recent_files
            .get()
            .into_iter()
            .filter(|f| {
                if current_nav == HomeNav::Starred && !f.starred {
                    return false;
                }
                if !q.is_empty()
                    && !f.name.to_ascii_lowercase().contains(&q)
                    && !f.path.to_ascii_lowercase().contains(&q)
                {
                    return false;
                }
                true
            })
            .collect::<Vec<_>>()
    });

    view! {
        <div class="home-layout">
            <aside
                class="home-sidebar"
                style=move || format!("width:{}px", sidebar_w.get().round() as i32)
            >
                <div class="brand-row">
                    <img
                        src="/logo.png"
                        alt="Paperbat"
                        style="width:28px;height:28px;border-radius:7px;display:block"
                    />
                    <span>"Paperbat"</span>
                </div>

                <div class="search-box">
                    {svg_icon(IC_SEARCH, 14, "currentColor")}
                    <input
                        type="text"
                        prop:value=move || search.get()
                        on:input=move |ev| set_search.set(event_target_value(&ev))
                        placeholder=move || i18n.t("home.search_recent", "Search recent files…")
                    />
                </div>

                <div>
                    <button
                        type="button"
                        class=move || if nav.get() == HomeNav::Recent { "nav-item active" } else { "nav-item" }
                        on:click=move |_| set_nav.set(HomeNav::Recent)
                    >
                        {svg_icon(IC_CLOCK, 15, "currentColor")}
                        <span>{move || i18n.t("home.recent", "Recent")}</span>
                        <Show when=move || !recent_files.get().is_empty()>
                            <span class="nav-item-badge">{move || recent_files.get().len()}</span>
                        </Show>
                    </button>

                    <button
                        type="button"
                        class=move || if nav.get() == HomeNav::Starred { "nav-item active" } else { "nav-item" }
                        on:click=move |_| set_nav.set(HomeNav::Starred)
                    >
                        {svg_icon(IC_STAR, 15, "currentColor")}
                        <span>{move || i18n.t("home.starred", "Starred")}</span>
                        <Show when=move || { starred_count.get() > 0 }>
                            <span class="nav-item-badge">{move || starred_count.get()}</span>
                        </Show>
                    </button>

                    <button
                        type="button"
                        class="nav-item"
                        on:click=move |_| on_open_spaces.run(())
                    >
                        {svg_icon(IC_LAYERS, 15, "currentColor")}
                        <span>{move || i18n.t("nav.spaces", "Work across files")}</span>
                    </button>

                    <button
                        type="button"
                        class="nav-item"
                        on:click=move |_| on_open_all_tools.run(())
                    >
                        {svg_icon(IC_GRID, 15, "currentColor")}
                        <span>{move || i18n.t("nav.all_tools", "All tools")}</span>
                        <span class="nav-item-badge">"34"</span>
                    </button>
                </div>

                <div class="nav-section-title">{move || i18n.t("home.files_section", "Files")}</div>
                <div>
                    <button
                        type="button"
                        class="nav-item"
                        on:click=move |_| on_open_file.run(())
                    >
                        {svg_icon(IC_FOLDER, 15, "currentColor")}
                        <span>{move || i18n.t("home.my_computer", "My computer")}</span>
                    </button>
                    <button
                        type="button"
                        class="nav-item"
                        on:click=move |_| on_images_to_pdf.run(())
                    >
                        {svg_icon(IC_IMAGE, 15, "currentColor")}
                        <span>{move || i18n.t("home.images_to_pdf", "Images to PDF")}</span>
                    </button>
                    <button
                        type="button"
                        class="nav-item"
                        on:click=move |_| on_create_sample.run(())
                    >
                        {svg_icon(IC_SPARKLES, 15, "currentColor")}
                        <span>{move || i18n.t("home.sample_pdf", "Sample PDF")}</span>
                    </button>
                </div>

                <div class="nav-section-title">{move || i18n.t("home.templates_section", "Templates")}</div>
                <div>
                    {TEMPLATES
                        .iter()
                        .map(|tpl| {
                            let kind = tpl.kind;
                            let title_key = tpl.title_key;
                            let title = tpl.title;
                            view! {
                                <button
                                    type="button"
                                    class="nav-item"
                                    on:click=move |_| on_create_template.run(kind.to_string())
                                >
                                    {svg_icon(IC_FILE, 14, "currentColor")}
                                    <span>{move || i18n.t(title_key, title)}</span>
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
            </aside>

            <div
                class=move || if resizing_sidebar.get() { "sidebar-resizer dragging" } else { "sidebar-resizer" }
                title="Drag to resize sidebar · Double-click to reset"
                on:dblclick=move |_| {
                    set_sidebar_w.set(232.0);
                    tauri_api::storage_set("paperbat.home.sidebar_w", "232");
                }
                on:pointerdown=move |ev: leptos::ev::PointerEvent| {
                    ev.prevent_default();
                    if let Some(el) = ev.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                        let _ = el.set_pointer_capture(ev.pointer_id());
                    }
                    set_resizing_sidebar.set(true);
                    resize_anchor.set_value(Some((ev.client_x() as f32, sidebar_w.get_untracked())));
                }
                on:pointermove=move |ev: leptos::ev::PointerEvent| {
                    if !resizing_sidebar.get_untracked() {
                        return;
                    }
                    if let Some((start_x, start_w)) = resize_anchor.get_value() {
                        let next = (start_w + (ev.client_x() as f32 - start_x)).clamp(170.0, 360.0);
                        set_sidebar_w.set(next);
                    }
                }
                on:pointerup=move |_| {
                    if resizing_sidebar.get_untracked() {
                        set_resizing_sidebar.set(false);
                        resize_anchor.set_value(None);
                        tauri_api::storage_set("paperbat.home.sidebar_w", &(sidebar_w.get_untracked().round() as i32).to_string());
                    }
                }
                on:pointercancel=move |_| {
                    set_resizing_sidebar.set(false);
                    resize_anchor.set_value(None);
                }
            />

            <main class="home-main">
                <div class="home-inner">
                <section class="hero-banner">
                    <h1 class="hero-title">{move || i18n.t("home.hero", "What would you like to work on today?")}</h1>

                    <div class="hero-cards">
                        <div class="hero-card">
                            <div>
                                <h3>{move || i18n.t("home.card_spaces.title", "PDF Spaces")}</h3>
                                <p>{move || i18n.t("home.card_spaces.desc", "Group multiple documents to search and summarize together.")}</p>
                            </div>
                            <div class="hero-card-actions">
                                <button
                                    type="button"
                                    class="btn btn-primary"
                                    on:click=move |_| on_open_spaces.run(())
                                >
                                    {move || i18n.t("home.open_space", "Open Space")}
                                </button>
                                <button
                                    type="button"
                                    class="btn"
                                    on:click=move |_| on_create_sample.run(())
                                >
                                    {svg_icon(IC_SPARKLES, 13, "currentColor")}
                                    <span>{move || i18n.t("home.sample_pdf", "Sample PDF")}</span>
                                </button>
                            </div>
                        </div>

                        <div class="hero-card">
                            <div>
                                <h3>{move || i18n.t("home.card_compress.title", "Compress & Prepare")}</h3>
                                <p>{move || i18n.t("home.card_compress.desc", "Optimize file size, add watermarks, headers, or Bates numbers.")}</p>
                            </div>
                            <div class="hero-card-actions">
                                <button
                                    type="button"
                                    class="btn"
                                    on:click=move |_| on_quick_action.run("compress".to_string())
                                >
                                    {move || i18n.t("home.choose_file", "Choose file")}
                                </button>
                            </div>
                        </div>

                        <div class="hero-card">
                            <div>
                                <h3>{move || i18n.t("home.card_edit.title", "Edit, Sign & Redact")}</h3>
                                <p>{move || i18n.t("home.card_edit.desc", "Edit text and images in place, sign, annotate, or permanently redact.")}</p>
                            </div>
                            <div class="hero-card-actions">
                                <button
                                    type="button"
                                    class="btn"
                                    on:click=move |_| on_quick_action.run("edit".to_string())
                                >
                                    {move || i18n.t("home.choose_file", "Choose file")}
                                </button>
                            </div>
                        </div>
                    </div>
                </section>

                <div class="home-grid">
                    <div class="home-left-col">
                        <section class="home-panel">
                            <div class="home-panel-header">
                                <h2>{move || i18n.t("home.suggested_tools", "Suggested tools")}</h2>
                                <button
                                    type="button"
                                    class="btn btn-sm"
                                    on:click=move |_| on_open_all_tools.run(())
                                >
                                    <span>{move || i18n.t("nav.all_tools", "All tools")}</span>
                                    {svg_icon(IC_ARROW_RIGHT, 13, "currentColor")}
                                </button>
                            </div>

                            <div class="suggested-grid">
                                <button
                                    type="button"
                                    class="suggested-tile"
                                    on:click=move |_| on_combine_files.run(())
                                >
                                    <div class="tile-icon" style="color:#fb7185">
                                        {svg_icon(IC_LAYERS, 20, "currentColor")}
                                    </div>
                                    <span>{move || i18n.t("home.tile_combine", "Combine files")}</span>
                                </button>

                                <button
                                    type="button"
                                    class="suggested-tile"
                                    on:click=move |_| on_quick_action.run("compress".to_string())
                                >
                                    <div class="tile-icon" style="color:#f97316">
                                        {svg_icon(IC_COMPRESS, 20, "currentColor")}
                                    </div>
                                    <span>{move || i18n.t("home.tile_compress", "Compress a PDF")}</span>
                                </button>

                                <button
                                    type="button"
                                    class="suggested-tile"
                                    on:click=move |_| on_quick_action.run("export".to_string())
                                >
                                    <div class="tile-icon" style="color:#f43f5e">
                                        {svg_icon(IC_EXPORT, 20, "currentColor")}
                                    </div>
                                    <span>{move || i18n.t("home.tile_export", "Export PDF")}</span>
                                </button>

                                <button
                                    type="button"
                                    class="suggested-tile"
                                    on:click=move |_| on_quick_action.run("sign".to_string())
                                >
                                    <div class="tile-icon" style="color:#a78bfa">
                                        {svg_icon(IC_PEN, 20, "currentColor")}
                                    </div>
                                    <span>{move || i18n.t("home.tile_sign", "Fill & Sign")}</span>
                                </button>

                                <button
                                    type="button"
                                    class="suggested-tile"
                                    on:click=move |_| on_quick_action.run("organize".to_string())
                                >
                                    <div class="tile-icon" style="color:#38bdf8">
                                        {svg_icon(IC_SCISSORS, 20, "currentColor")}
                                    </div>
                                    <span>{move || i18n.t("home.tile_organize", "Organize pages")}</span>
                                </button>

                                <button
                                    type="button"
                                    class="suggested-tile"
                                    on:click=move |_| on_quick_action.run("protect".to_string())
                                >
                                    <div class="tile-icon" style="color:#4ade80">
                                        {svg_icon(IC_LOCK, 20, "currentColor")}
                                    </div>
                                    <span>{move || i18n.t("home.tile_protect", "Protect PDF")}</span>
                                </button>
                            </div>
                        </section>

                        <section class="home-panel">
                            <div class="home-panel-header">
                                <h2>{move || i18n.t("home.create_template", "Create from a template")}</h2>
                            </div>
                            <div class="template-grid">
                                {TEMPLATES
                                    .iter()
                                    .map(|tpl| {
                                        let kind = tpl.kind;
                                        let title_key = tpl.title_key;
                                        let title = tpl.title;
                                        let sub_key = tpl.sub_key;
                                        let subtitle = tpl.subtitle;
                                        let gradient = tpl.gradient;
                                        let accent = tpl.accent;
                                        view! {
                                            <button
                                                type="button"
                                                class="template-card"
                                                on:click=move |_| on_create_template.run(kind.to_string())
                                            >
                                                <div class="tpl-preview" style=format!("background:{gradient}")>
                                                    {render_template_wireframe(kind, accent)}
                                                </div>
                                                <div class="tpl-meta">
                                                    <strong>{move || i18n.t(title_key, title)}</strong>
                                                    <span>{move || i18n.t(sub_key, subtitle)}</span>
                                                </div>
                                            </button>
                                        }
                                    })
                                    .collect_view()}
                            </div>
                        </section>
                    </div>

                    <section class="home-panel recent-card">
                        <div class="home-panel-header">
                            <div>
                                <h2>
                                    {move || {
                                        if nav.get() == HomeNav::Starred {
                                            i18n.t("home.starred_files", "Starred files")
                                        } else {
                                            i18n.t("home.recent_files", "Recent files")
                                        }
                                    }}
                                </h2>
                                <p class="home-panel-sub">
                                    {move || {
                                        let len = filtered_files.get().len();
                                        if len == 0 {
                                            i18n.t("home.drop_hint", "Drag & drop any PDF into the window to open instantly")
                                        } else if len == 1 {
                                            i18n.t("home.one_doc", "1 document")
                                        } else {
                                            i18n.tf("home.n_docs", "{count} documents", &[("count", &len.to_string())])
                                        }
                                    }}
                                </p>
                            </div>
                            <div style="display:flex;align-items:center;gap:6px">
                                <button
                                    type="button"
                                    class="btn btn-sm"
                                    on:click=move |_| on_open_file.run(())
                                >
                                    {svg_icon(IC_FOLDER, 14, "currentColor")}
                                    <span>{move || i18n.t("home.open_file", "Open file")}</span>
                                </button>
                                <button
                                    type="button"
                                    class=move || if view_mode.get() == ViewMode::List { "rail-btn active" } else { "rail-btn" }
                                    on:click=move |_| set_view_mode.set(ViewMode::List)
                                    title=move || i18n.t("home.list_view", "List view")
                                    aria-label=move || i18n.t("home.list_view", "List view")
                                >
                                    {svg_icon(IC_LIST, 15, "currentColor")}
                                </button>
                                <button
                                    type="button"
                                    class=move || if view_mode.get() == ViewMode::Grid { "rail-btn active" } else { "rail-btn" }
                                    on:click=move |_| set_view_mode.set(ViewMode::Grid)
                                    title=move || i18n.t("home.grid_view", "Grid view")
                                    aria-label=move || i18n.t("home.grid_view", "Grid view")
                                >
                                    {svg_icon(IC_GRID, 15, "currentColor")}
                                </button>
                            </div>
                        </div>

                        {move || {
                            let files = filtered_files.get();
                            let is_starred_tab = nav.get() == HomeNav::Starred;
                            let has_query = !search.get().trim().is_empty();

                            if files.is_empty() {
                                let title = if is_starred_tab {
                                    i18n.t("home.empty_starred_title", "No starred PDFs yet")
                                } else if has_query {
                                    i18n.t("home.empty_search_title", "No matching PDFs found")
                                } else {
                                    i18n.t("home.empty_title", "Drop a PDF file anywhere to begin")
                                };
                                let subtitle = if is_starred_tab {
                                    i18n.t("home.empty_starred_sub", "Click the star icon on any recent document to pin it here for instant access.")
                                } else {
                                    i18n.t("home.empty_sub", "Open a local PDF with Ctrl+O, drag and drop files onto Paperbat, or try our built-in sample PDF.")
                                };
                                return view! {
                                    <div class="recent-empty-drop">
                                        <div class="recent-empty-icon">
                                            {svg_icon(IC_UPLOAD, 24, "currentColor")}
                                        </div>
                                        <strong style="font-size:14px;color:var(--text)">{title}</strong>
                                        <p style="font-size:12px;max-width:320px;line-height:1.45">{subtitle}</p>
                                        <div style="display:flex;gap:8px;margin-top:4px;flex-wrap:wrap;justify-content:center">
                                            <button
                                                type="button"
                                                class="btn btn-primary"
                                                on:click=move |_| on_open_file.run(())
                                            >
                                                {svg_icon(IC_FOLDER, 14, "currentColor")}
                                                <span>{move || i18n.t("home.open_pdf", "Open PDF")}</span>
                                                <kbd>"Ctrl+O"</kbd>
                                            </button>
                                            <button
                                                type="button"
                                                class="btn"
                                                on:click=move |_| on_create_sample.run(())
                                            >
                                                {svg_icon(IC_SPARKLES, 14, "currentColor")}
                                                <span>{move || i18n.t("home.try_sample", "Try Sample PDF")}</span>
                                            </button>
                                        </div>
                                    </div>
                                }
                                .into_any();
                            }

                            if view_mode.get() == ViewMode::List {
                                view! {
                                    <div class="recent-list">
                                        <div class="recent-header-row">
                                            <span>{move || i18n.t("home.col_name", "NAME")}</span>
                                            <span>{move || i18n.t("home.col_actions", "PAGES · SIZE · ACTIONS")}</span>
                                        </div>
                                        {files
                                            .into_iter()
                                            .map(|f| {
                                                let path_row = f.path.clone();
                                                let path_btn = f.path.clone();
                                                let path_star = f.path.clone();
                                                let sub_text = format!("Opened {} · {}", f.opened_at, f.path);
                                                let meta_text = format!("{}p · {}", f.pages, format_bytes(f.size_bytes));
                                                let starred = f.starred;
                                                let star_title = if starred { "Remove star" } else { "Star file" };
                                                view! {
                                                    <div
                                                        class="recent-row"
                                                        on:click=move |_| on_open_path.run(path_row.clone())
                                                    >
                                                        <div class="recent-row-left">
                                                            <div class="pdf-file-badge">"PDF"</div>
                                                            <div style="min-width:0;flex:1">
                                                                <div class="recent-title-row">
                                                                    <span class="recent-title">{f.name}</span>
                                                                    {starred.then(|| view! {
                                                                        <span class="starred-pill">
                                                                            {svg_icon(IC_STAR, 10, "currentColor")}
                                                                            <span>"Starred"</span>
                                                                        </span>
                                                                    })}
                                                                </div>
                                                                <div class="recent-sub" title=f.path>{sub_text}</div>
                                                            </div>
                                                        </div>

                                                        <div class="recent-row-right">
                                                            <span class="recent-meta-col">{meta_text}</span>
                                                            <div class=if starred { "recent-quick-actions has-star" } else { "recent-quick-actions" }>
                                                                <button
                                                                    type="button"
                                                                    class="mini-btn"
                                                                    title="Open in tab"
                                                                    on:click=move |ev| {
                                                                        ev.stop_propagation();
                                                                        on_open_path.run(path_btn.clone());
                                                                    }
                                                                >
                                                                    {svg_icon(IC_ARROW_RIGHT, 14, "currentColor")}
                                                                </button>
                                                                <button
                                                                    type="button"
                                                                    class=if starred { "star-btn starred" } else { "star-btn" }
                                                                    title=star_title
                                                                    aria-label=star_title
                                                                    on:click=move |ev| {
                                                                        ev.stop_propagation();
                                                                        on_toggle_star.run(path_star.clone());
                                                                    }
                                                                >
                                                                    {svg_icon(IC_STAR, 15, if starred { "#f59e0b" } else { "currentColor" })}
                                                                </button>
                                                            </div>
                                                        </div>
                                                    </div>
                                                }
                                            })
                                            .collect_view()}
                                    </div>
                                }
                                .into_any()
                            } else {
                                view! {
                                    <div class="suggested-grid">
                                        {files
                                            .into_iter()
                                            .map(|f| {
                                                let path_tile = f.path.clone();
                                                let path_key = f.path.clone();
                                                let path_star = f.path.clone();
                                                let name_title = f.name.clone();
                                                let meta_text = format!("{}p · {}", f.pages, format_bytes(f.size_bytes));
                                                let starred = f.starred;
                                                let star_title = if starred { "Remove star" } else { "Star file" };
                                                view! {
                                                    <div
                                                        role="button"
                                                        tabindex="0"
                                                        class="suggested-tile"
                                                        style="position:relative"
                                                        on:click=move |_| on_open_path.run(path_tile.clone())
                                                        on:keydown=move |ev| {
                                                            let k = ev.key();
                                                            if k == "Enter" || k == " " {
                                                                ev.prevent_default();
                                                                on_open_path.run(path_key.clone());
                                                            }
                                                        }
                                                    >
                                                        <button
                                                            type="button"
                                                            class=if starred { "star-btn starred" } else { "star-btn" }
                                                            style="position:absolute;top:6px;right:6px"
                                                            title=star_title
                                                            aria-label=star_title
                                                            on:click=move |ev| {
                                                                ev.stop_propagation();
                                                                on_toggle_star.run(path_star.clone());
                                                            }
                                                        >
                                                            {svg_icon(IC_STAR, 13, if starred { "#f59e0b" } else { "currentColor" })}
                                                        </button>
                                                        <div class="pdf-file-badge">"PDF"</div>
                                                        <span
                                                            style="max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap"
                                                            title=name_title
                                                        >
                                                            {f.name}
                                                        </span>
                                                        <span style="font-size:11px;color:var(--text-muted)">
                                                            {meta_text}
                                                        </span>
                                                    </div>
                                                }
                                            })
                                            .collect_view()}
                                    </div>
                                }
                                .into_any()
                            }
                        }}
                    </section>
                </div>
                </div>
            </main>
        </div>
    }
}
