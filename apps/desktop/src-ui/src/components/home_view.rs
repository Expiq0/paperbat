use crate::i18n::use_i18n;
use crate::icons::*;
use crate::tauri_api::{self, format_bytes};
use crate::types::RecentFileEntry;
use leptos::prelude::*;
use std::collections::HashMap;
use wasm_bindgen::JsCast;

#[derive(Clone, Copy)]
struct TemplateDef {
    kind: &'static str,
    category: &'static str,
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
        category: "business",
        title_key: "tpl.invoice.title",
        title: "Invoice",
        sub_key: "tpl.invoice.sub",
        subtitle: "Clean billing sheet",
        gradient: "linear-gradient(135deg, #be123c, #e11d48)",
        accent: "#e11d48",
    },
    TemplateDef {
        kind: "resume",
        category: "career",
        title_key: "tpl.resume.title",
        title: "Resume",
        sub_key: "tpl.resume.sub",
        subtitle: "Modern engineer CV",
        gradient: "linear-gradient(135deg, #1d4ed8, #0284c7)",
        accent: "#1d4ed8",
    },
    TemplateDef {
        kind: "meeting_notes",
        category: "business",
        title_key: "tpl.meeting.title",
        title: "Meeting Notes",
        sub_key: "tpl.meeting.sub",
        subtitle: "Agenda & actions",
        gradient: "linear-gradient(135deg, #047857, #10b981)",
        accent: "#059669",
    },
    TemplateDef {
        kind: "flyer",
        category: "events",
        title_key: "tpl.flyer.title",
        title: "Event Flyer",
        sub_key: "tpl.flyer.sub",
        subtitle: "Bold announcement",
        gradient: "linear-gradient(135deg, #6d28d9, #a855f7)",
        accent: "#7c3aed",
    },
    TemplateDef {
        kind: "cover_letter",
        category: "career",
        title_key: "tpl.cover_letter.title",
        title: "Cover Letter",
        sub_key: "tpl.cover_letter.sub",
        subtitle: "Letterhead & pitch",
        gradient: "linear-gradient(135deg, #1e40af, #3b82f6)",
        accent: "#2563eb",
    },
    TemplateDef {
        kind: "proposal",
        category: "business",
        title_key: "tpl.proposal.title",
        title: "Proposal",
        sub_key: "tpl.proposal.sub",
        subtitle: "Scope & timeline",
        gradient: "linear-gradient(135deg, #312e81, #0284c7)",
        accent: "#0284c7",
    },
    TemplateDef {
        kind: "contract",
        category: "legal",
        title_key: "tpl.contract.title",
        title: "Mutual NDA",
        sub_key: "tpl.contract.sub",
        subtitle: "Formal agreement",
        gradient: "linear-gradient(135deg, #334155, #64748b)",
        accent: "#334155",
    },
    TemplateDef {
        kind: "certificate",
        category: "events",
        title_key: "tpl.certificate.title",
        title: "Certificate",
        sub_key: "tpl.certificate.sub",
        subtitle: "Landscape award",
        gradient: "linear-gradient(135deg, #0f2942, #b4882e)",
        accent: "#b4882e",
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
        "cover_letter" => view! {
            <div class="tpl-sheet" aria-hidden="true">
                <div class="tpl-row-between">
                    <div class="tpl-bar" style="width:45%;height:5px;background:#0f172a" />
                    <div class="tpl-line tpl-line-light" style="width:24%" />
                </div>
                <div class="tpl-bar" style=format!("width:100%;height:2px;background:{accent}") />
                <div style="display:flex;flex-direction:column;gap:3.5px;margin-top:3px">
                    <div class="tpl-line" style="width:92%" />
                    <div class="tpl-line tpl-line-light" style="width:86%" />
                    <div class="tpl-line" style="width:94%" />
                </div>
                <div style=format!("border-left:2px solid {accent};background:#eff6ff;padding:4px 5px;display:flex;flex-direction:column;gap:2.5px;margin-top:2px")>
                    <div class="tpl-line" style="width:76%" />
                    <div class="tpl-line tpl-line-light" style="width:62%" />
                </div>
                <div class="tpl-line tpl-line-dark" style="width:32%;margin-top:auto" />
            </div>
        }
        .into_any(),
        "proposal" => view! {
            <div class="tpl-sheet" aria-hidden="true">
                <div style="background:#312e81;border-radius:3px;padding:5px;display:flex;flex-direction:column;gap:2.5px">
                    <div class="tpl-line" style="width:48%;background:#7dd3fc" />
                    <div class="tpl-line" style="width:78%;background:#fff" />
                </div>
                <div style="display:grid;grid-template-columns:1fr 1fr;gap:4px;margin-top:3px">
                    <div style="border:1px solid #e2e8f0;border-radius:2px;height:20px;padding:3px"><div class="tpl-line" style="width:70%" /></div>
                    <div style="border:1px solid #e2e8f0;border-radius:2px;height:20px;padding:3px"><div class="tpl-line" style="width:60%" /></div>
                </div>
                <div class="tpl-row-between" style="margin-top:3px;padding:0 4px">
                    <div style=format!("width:6px;height:6px;border-radius:50%;background:{accent}") />
                    <div style="flex:1;height:1px;background:#cbd5e1" />
                    <div style="width:6px;height:6px;border-radius:50%;background:#312e81" />
                    <div style="flex:1;height:1px;background:#cbd5e1" />
                    <div style=format!("width:6px;height:6px;border-radius:50%;background:{accent}") />
                </div>
                <div class="tpl-bar" style="width:100%;height:6px;background:#e0e7ff;margin-top:auto" />
            </div>
        }
        .into_any(),
        "contract" => view! {
            <div class="tpl-sheet" aria-hidden="true">
                <div class="tpl-bar" style="width:100%;height:2px;background:#0f172a" />
                <div class="tpl-line tpl-line-dark" style="width:72%;margin:2px auto" />
                <div class="tpl-bar" style="width:100%;height:1px;background:#94a3b8" />
                <div style="display:flex;flex-direction:column;gap:3px;margin-top:3px">
                    <div class="tpl-line" style="width:94%" />
                    <div class="tpl-line tpl-line-light" style="width:88%" />
                    <div class="tpl-line" style="width:92%" />
                    <div class="tpl-line tpl-line-light" style="width:70%" />
                </div>
                <div style="display:grid;grid-template-columns:1fr 1fr;gap:8px;margin-top:auto">
                    <div style="border-top:1px solid #475569;padding-top:2px"><div class="tpl-line tpl-line-light" style="width:65%" /></div>
                    <div style="border-top:1px solid #475569;padding-top:2px"><div class="tpl-line tpl-line-light" style="width:65%" /></div>
                </div>
            </div>
        }
        .into_any(),
        "certificate" => view! {
            <div class="tpl-sheet tpl-sheet-landscape" aria-hidden="true">
                <div style="border:2px solid #0f2942;padding:3px;flex:1;display:flex;flex-direction:column;align-items:center;justify-content:space-between;background:#fdfbf7">
                    <div style="border:1px solid #b4882e;width:100%;height:100%;padding:5px;display:flex;flex-direction:column;align-items:center;justify-content:space-between">
                        <div class="tpl-line" style="width:46%;background:#b4882e" />
                        <div class="tpl-bar" style="width:64%;height:5px;background:#0f2942" />
                        <div class="tpl-line" style="width:52%;background:#334155" />
                        <div class="tpl-row-between" style="width:86%;align-items:center">
                            <div class="tpl-line tpl-line-light" style="width:28%" />
                            <div style="width:12px;height:12px;border-radius:50%;background:#b4882e;border:2px solid #0f2942" />
                            <div class="tpl-line tpl-line-light" style="width:28%" />
                        </div>
                    </div>
                </div>
            </div>
        }
        .into_any(),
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
    recent_thumbs: ReadSignal<HashMap<String, String>>,
    is_default_pdf_app: ReadSignal<bool>,
    on_open_file: Callback<()>,
    on_open_path: Callback<String>,
    on_open_spaces: Callback<()>,
    on_open_all_tools: Callback<()>,
    on_toggle_star: Callback<String>,
    on_combine_files: Callback<()>,
    on_images_to_pdf: Callback<()>,
    on_scan_to_pdf: Callback<()>,
    on_create_sample: Callback<()>,
    on_create_template: Callback<String>,
    on_quick_action: Callback<String>,
    on_set_default_app: Callback<()>,
    on_open_browser_guide: Callback<()>,
) -> impl IntoView {
    let i18n = use_i18n();
    let (nav, set_nav) = signal(HomeNav::Recent);
    let (search, set_search) = signal(String::new());
    let (view_mode, set_view_mode) = signal(ViewMode::List);
    let (tpl_cat, set_tpl_cat) = signal("all");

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
                        <span class="nav-item-badge">"36"</span>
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
                        on:click=move |_| on_scan_to_pdf.run(())
                    >
                        {svg_icon(IC_SCANNER, 15, "currentColor")}
                        <span>{move || i18n.t("home.scan_to_pdf", "Create from Scan")}</span>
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
                title=move || i18n.t("ui.resize_sidebar", "Drag to resize sidebar · Double-click to reset")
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
                            <div class="hero-card-copy">
                                <h3>{move || i18n.t("home.card_spaces.title", "PDF Spaces")}</h3>
                                <p>{move || i18n.t("home.card_spaces.desc", "Group multiple documents to search and summarize together.")}</p>
                            </div>
                            <svg class="hero-card-art" viewBox="0 0 92 72" fill="none" aria-hidden="true">
                                <rect x="10" y="14" width="44" height="50" rx="6" fill="rgba(255,255,255,0.16)" stroke="rgba(255,255,255,0.35)"/>
                                <rect x="24" y="8" width="44" height="50" rx="6" fill="rgba(244,114,182,0.35)" stroke="rgba(255,255,255,0.5)"/>
                                <rect x="38" y="16" width="44" height="48" rx="6" fill="#ffffff"/>
                                <rect x="46" y="26" width="26" height="4" rx="2" fill="#e11d48"/>
                                <rect x="46" y="36" width="28" height="3" rx="1.5" fill="#cbd5e1"/>
                                <rect x="46" y="44" width="20" height="3" rx="1.5" fill="#cbd5e1"/>
                                <circle cx="51" cy="54" r="3" fill="#8b5cf6"/>
                            </svg>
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
                            <div class="hero-card-copy">
                                <h3>{move || i18n.t("home.card_compress.title", "Compress & Prepare")}</h3>
                                <p>{move || i18n.t("home.card_compress.desc", "Optimize file size, add watermarks, headers, or Bates numbers.")}</p>
                            </div>
                            <svg class="hero-card-art" viewBox="0 0 92 72" fill="none" aria-hidden="true">
                                <rect x="20" y="10" width="52" height="54" rx="7" fill="#ffffff"/>
                                <rect x="28" y="19" width="24" height="5" rx="2.5" fill="#f97316"/>
                                <rect x="28" y="29" width="36" height="3" rx="1.5" fill="#cbd5e1"/>
                                <rect x="28" y="36" width="28" height="3" rx="1.5" fill="#e2e8f0"/>
                                <rect x="28" y="46" width="36" height="8" rx="4" fill="#ffedd5"/>
                                <rect x="28" y="46" width="20" height="8" rx="4" fill="#f97316"/>
                                <circle cx="18" cy="24" r="10" fill="#1e1b4b" stroke="rgba(255,255,255,0.65)" stroke-width="1.5"/>
                                <path d="M18 19v10m-3-3 3 3 3-3" stroke="#fff" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>
                            </svg>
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
                            <div class="hero-card-copy">
                                <h3>{move || i18n.t("home.card_edit.title", "Edit, Sign & Redact")}</h3>
                                <p>{move || i18n.t("home.card_edit.desc", "Edit text and images in place, sign, annotate, or permanently redact.")}</p>
                            </div>
                            <svg class="hero-card-art" viewBox="0 0 92 72" fill="none" aria-hidden="true">
                                <rect x="16" y="10" width="52" height="54" rx="7" fill="#ffffff"/>
                                <rect x="24" y="20" width="36" height="10" rx="2" fill="#dbeafe" stroke="#2563eb" stroke-dasharray="2 2"/>
                                <rect x="28" y="24" width="22" height="2.5" rx="1.2" fill="#1d4ed8"/>
                                <rect x="24" y="36" width="28" height="3" rx="1.5" fill="#cbd5e1"/>
                                <rect x="24" y="44" width="34" height="7" rx="2" fill="#111827"/>
                                <path d="M58 50l17-17 5 5-17 17-7 2 2-7z" fill="#38bdf8" stroke="#0f172a" stroke-width="1.4" stroke-linejoin="round"/>
                            </svg>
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
                            <div class="tpl-cat-tabs">
                                {[
                                    ("all", "tpl.cat.all", "All"),
                                    ("business", "tpl.cat.business", "Business"),
                                    ("career", "tpl.cat.career", "Career"),
                                    ("legal", "tpl.cat.legal", "Legal"),
                                    ("events", "tpl.cat.events", "Events"),
                                ]
                                .into_iter()
                                .map(|(cat, key, fallback)| {
                                    view! {
                                        <button
                                            type="button"
                                            class=move || if tpl_cat.get() == cat { "tpl-cat-pill active" } else { "tpl-cat-pill" }
                                            on:click=move |_| set_tpl_cat.set(cat)
                                        >
                                            {move || i18n.t(key, fallback)}
                                        </button>
                                    }
                                })
                                .collect_view()}
                            </div>
                            <div class="template-grid">
                                {move || {
                                    let active_cat = tpl_cat.get();
                                    TEMPLATES
                                        .iter()
                                        .filter(|tpl| active_cat == "all" || tpl.category == active_cat)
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
                                        .collect_view()
                                }}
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
                                                let opened_at = f.opened_at.clone();
                                                let file_path = f.path.clone();
                                                let file_path_title = f.path.clone();
                                                let pages_str = f.pages.to_string();
                                                let size_str = format_bytes(f.size_bytes);
                                                let starred = f.starred;
                                                let file_path_thumb = f.path.clone();
                                                view! {
                                                    <div
                                                        class="recent-row"
                                                        on:click=move |_| on_open_path.run(path_row.clone())
                                                    >
                                                        <div class="recent-row-left">
                                                            {move || match recent_thumbs.with(|m| m.get(&file_path_thumb).cloned()) {
                                                                Some(url) => view! {
                                                                    <div class="recent-thumb-sm">
                                                                        <img src=url alt="PDF" draggable="false" />
                                                                    </div>
                                                                }.into_any(),
                                                                None => view! {
                                                                    <div class="pdf-file-badge">"PDF"</div>
                                                                }.into_any(),
                                                            }}
                                                            <div style="min-width:0;flex:1">
                                                                <div class="recent-title-row">
                                                                    <span class="recent-title">{f.name}</span>
                                                                    {starred.then(|| view! {
                                                                        <span class="starred-pill">
                                                                            {svg_icon(IC_STAR, 10, "currentColor")}
                                                                            <span>{move || i18n.t("home.starred", "Starred")}</span>
                                                                        </span>
                                                                    })}
                                                                </div>
                                                                <div class="recent-sub" title=file_path_title>
                                                                    {move || i18n.tf(
                                                                        "home.opened_at",
                                                                        "Opened {time} · {path}",
                                                                        &[("time", &opened_at), ("path", &file_path)],
                                                                    )}
                                                                </div>
                                                            </div>
                                                        </div>

                                                        <div class="recent-row-right">
                                                            <span class="recent-meta-col">
                                                                {move || i18n.tf(
                                                                    "home.page_meta",
                                                                    "{pages}p · {size}",
                                                                    &[("pages", &pages_str), ("size", &size_str)],
                                                                )}
                                                            </span>
                                                            <div class=if starred { "recent-quick-actions has-star" } else { "recent-quick-actions" }>
                                                                <button
                                                                    type="button"
                                                                    class="mini-btn"
                                                                    title=move || i18n.t("home.open_in_tab", "Open in tab")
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
                                                                    title=move || if starred { i18n.t("home.unstar", "Remove star") } else { i18n.t("home.star", "Star file") }
                                                                    aria-label=move || if starred { i18n.t("home.unstar", "Remove star") } else { i18n.t("home.star", "Star file") }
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
                                                let pages_str = f.pages.to_string();
                                                let size_str = format_bytes(f.size_bytes);
                                                let starred = f.starred;
                                                let path_thumb = f.path.clone();
                                                view! {
                                                    <div
                                                        role="button"
                                                        tabindex="0"
                                                        class="recent-grid-card"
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
                                                            style="position:absolute;top:8px;right:8px;z-index:2;background:rgba(15,23,42,0.55);border-radius:50%"
                                                            title=move || if starred { i18n.t("home.unstar", "Remove star") } else { i18n.t("home.star", "Star file") }
                                                            aria-label=move || if starred { i18n.t("home.unstar", "Remove star") } else { i18n.t("home.star", "Star file") }
                                                            on:click=move |ev| {
                                                                ev.stop_propagation();
                                                                on_toggle_star.run(path_star.clone());
                                                            }
                                                        >
                                                            {svg_icon(IC_STAR, 13, if starred { "#f59e0b" } else { "#ffffff" })}
                                                        </button>
                                                        <div class="recent-thumb-lg">
                                                            {move || match recent_thumbs.with(|m| m.get(&path_thumb).cloned()) {
                                                                Some(url) => view! { <img src=url alt="PDF" draggable="false" /> }.into_any(),
                                                                None => view! { <div class="pdf-file-badge">"PDF"</div> }.into_any(),
                                                            }}
                                                        </div>
                                                        <span
                                                            class="recent-grid-name"
                                                            title=name_title
                                                        >
                                                            {f.name}
                                                        </span>
                                                        <span style="font-size:11px;color:var(--text-muted)">
                                                            {move || i18n.tf(
                                                                "home.page_meta",
                                                                "{pages}p · {size}",
                                                                &[("pages", &pages_str), ("size", &size_str)],
                                                            )}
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

                // Acrobat-inspired "For you" cards & Spotlight Banner (100% inline SVG, zero raster bloat)
                <section class="home-panel" style="margin-top:16px">
                    <div class="home-panel-header">
                        <h2>{move || i18n.t("home.for_you", "For you")}</h2>
                    </div>
                    <div class="for-you-grid">
                        <div class="for-you-card">
                            <div class="for-you-art" style="background:linear-gradient(135deg,#064e3b,#0d9488)">
                                <svg viewBox="0 0 180 78" fill="none" aria-hidden="true">
                                    <rect x="44" y="12" width="92" height="54" rx="8" fill="#ffffff"/>
                                    <rect x="56" y="23" width="38" height="6" rx="3" fill="#0d9488"/>
                                    <rect x="56" y="34" width="68" height="4" rx="2" fill="#cbd5e1"/>
                                    <rect x="56" y="43" width="52" height="4" rx="2" fill="#e2e8f0"/>
                                    <circle cx="132" cy="56" r="13" fill="#10b981" stroke="#fff" stroke-width="2"/>
                                    <path d="M126 56l4 4 8-8" stroke="#fff" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>
                                </svg>
                            </div>
                            <div class="for-you-body">
                                <div style="display:flex;align-items:center;gap:8px">
                                    <strong>{move || i18n.t("home.default_app.title", "Default PDF App")}</strong>
                                    <Show when=move || is_default_pdf_app.get()>
                                        <span class="sig-badge ok">{move || i18n.t("home.default_app.active", "Active")}</span>
                                    </Show>
                                </div>
                                <p>{move || i18n.t("home.default_app.desc", "Double-click any PDF on your computer to open straight in Paperbat.")}</p>
                                <button type="button" class="btn btn-sm" on:click=move |_| on_set_default_app.run(())>
                                    {move || if is_default_pdf_app.get() {
                                        i18n.t("home.default_app.manage", "Open Settings")
                                    } else {
                                        i18n.t("home.default_app.btn", "Set as Default PDF App")
                                    }}
                                </button>
                            </div>
                        </div>

                        <div class="for-you-card">
                            <div class="for-you-art" style="background:linear-gradient(135deg,#1e3a8a,#2563eb)">
                                <svg viewBox="0 0 180 78" fill="none" aria-hidden="true">
                                    <rect x="28" y="12" width="124" height="54" rx="7" fill="#0f172a"/>
                                    <rect x="34" y="24" width="112" height="36" rx="4" fill="#ffffff"/>
                                    <circle cx="38" cy="18" r="2.2" fill="#f87171"/>
                                    <circle cx="46" cy="18" r="2.2" fill="#fbbf24"/>
                                    <circle cx="54" cy="18" r="2.2" fill="#4ade80"/>
                                    <rect x="44" y="32" width="44" height="20" rx="3" fill="#dbeafe"/>
                                    <rect x="96" y="32" width="40" height="4" rx="2" fill="#cbd5e1"/>
                                    <rect x="96" y="40" width="32" height="4" rx="2" fill="#e2e8f0"/>
                                </svg>
                            </div>
                            <div class="for-you-body">
                                <strong>{move || i18n.t("home.browser_pdfs.title", "Work with PDFs in Chrome & Edge")}</strong>
                                <p>{move || i18n.t("home.browser_pdfs.desc", "Route browser-downloaded PDFs into Paperbat without heavy extensions.")}</p>
                                <button type="button" class="btn btn-sm" on:click=move |_| on_open_browser_guide.run(())>
                                    {move || i18n.t("home.browser_pdfs.btn", "Setup guide")}
                                </button>
                            </div>
                        </div>

                        <div class="for-you-card">
                            <div class="for-you-art" style="background:linear-gradient(135deg,#4c1d95,#6366f1)">
                                <svg viewBox="0 0 180 78" fill="none" aria-hidden="true">
                                    <rect x="34" y="12" width="54" height="56" rx="6" fill="#ffffff"/>
                                    <rect x="42" y="22" width="24" height="6" rx="3" fill="#6366f1"/>
                                    <rect x="42" y="34" width="38" height="3.5" rx="1.7" fill="#cbd5e1"/>
                                    <rect x="42" y="42" width="30" height="3.5" rx="1.7" fill="#e2e8f0"/>
                                    <rect x="78" y="24" width="70" height="30" rx="7" fill="#0f172a" stroke="#a78bfa" stroke-width="1.2"/>
                                    <rect x="88" y="33" width="46" height="4" rx="2" fill="#e9d5ff"/>
                                    <rect x="88" y="41" width="32" height="4" rx="2" fill="#94a3b8"/>
                                </svg>
                            </div>
                            <div class="for-you-body">
                                <strong>{move || i18n.t("home.summary_card.title", "Instant Offline Summary")}</strong>
                                <p>{move || i18n.t("home.summary_card.desc", "Extract key points, word count, and reading time completely offline.")}</p>
                                <button type="button" class="btn btn-sm" on:click=move |_| on_quick_action.run("summary".to_string())>
                                    {move || i18n.t("home.choose_file", "Choose file")}
                                </button>
                            </div>
                        </div>
                    </div>
                </section>

                <section class="home-spotlight">
                    <div class="home-spotlight-copy">
                        <h2>{move || i18n.t("home.spotlight.title", "Turn insights into action")}</h2>
                        <p>{move || i18n.t("home.spotlight.desc", "Group related PDFs in one offline workspace to search, compare, and summarize together.")}</p>
                        <button type="button" class="btn btn-primary" on:click=move |_| on_open_spaces.run(())>
                            {svg_icon(IC_LAYERS, 14, "currentColor")}
                            <span>{move || i18n.t("home.open_space", "Open Space")}</span>
                        </button>
                    </div>
                    <svg class="home-spotlight-art" viewBox="0 0 260 120" fill="none" aria-hidden="true">
                        <rect x="88" y="14" width="90" height="92" rx="8" fill="#ffffff"/>
                        <rect x="102" y="26" width="42" height="6" rx="3" fill="#0f172a"/>
                        <rect x="102" y="38" width="62" height="4" rx="2" fill="#cbd5e1"/>
                        <rect x="102" y="48" width="52" height="4" rx="2" fill="#e2e8f0"/>
                        <rect x="102" y="60" width="26" height="32" rx="4" fill="#e0e7ff"/>
                        <rect x="134" y="60" width="30" height="14" rx="4" fill="#fce7f3"/>
                        <rect x="134" y="78" width="30" height="14" rx="4" fill="#dcfce7"/>
                        <rect x="18" y="46" width="96" height="26" rx="7" fill="#6366f1"/>
                        <rect x="28" y="57" width="64" height="4" rx="2" fill="#ffffff"/>
                        <rect x="156" y="66" width="84" height="26" rx="7" fill="#1e293b" stroke="rgba(255,255,255,0.2)"/>
                        <rect x="168" y="77" width="50" height="4" rx="2" fill="#e2e8f0"/>
                        <rect x="52" y="80" width="76" height="24" rx="7" fill="#4f46e5"/>
                        <rect x="64" y="90" width="48" height="4" rx="2" fill="#e0e7ff"/>
                    </svg>
                </section>
                </div>
            </main>
        </div>
    }
}
