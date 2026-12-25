use crate::i18n::use_i18n;
use crate::icons::*;
use crate::tauri_api::{
    self, PdfMetadata, PdfSummary, SearchHit, format_bytes, storage_get, storage_set,
};
use crate::types::StatusKind;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

const SPACES_STORAGE_KEY: &str = "paperbat.spaces.v1";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct SpaceFile {
    meta: PdfMetadata,
    summary: Option<PdfSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct PdfSpace {
    id: String,
    name: String,
    files: Vec<SpaceFile>,
}

#[derive(Debug, Clone, PartialEq)]
struct CrossFileHit {
    file: String,
    path: String,
    hits: Vec<SearchHit>,
}

fn default_space() -> PdfSpace {
    PdfSpace {
        id: "default-space".to_string(),
        name: "Default Space".to_string(),
        files: Vec::new(),
    }
}

fn load_spaces() -> Vec<PdfSpace> {
    let loaded: Vec<PdfSpace> = storage_get(SPACES_STORAGE_KEY)
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    if loaded.is_empty() {
        vec![default_space()]
    } else {
        loaded
    }
}

fn save_spaces(spaces: &[PdfSpace]) {
    if let Ok(json) = serde_json::to_string(spaces) {
        storage_set(SPACES_STORAGE_KEY, &json);
    }
}

#[component]
pub fn PdfSpacesView(
    on_open_pdf: Callback<String>,
    on_status: Callback<(StatusKind, String)>,
) -> impl IntoView {
    let i18n = use_i18n();
    let initial = load_spaces();
    let initial_id = initial
        .first()
        .map(|s| s.id.clone())
        .unwrap_or_else(|| "default-space".to_string());

    let (spaces, set_spaces) = signal::<Vec<PdfSpace>>(initial);
    let (active_space_id, set_active_space_id) = signal::<String>(initial_id);
    let (new_space_name, set_new_space_name) = signal(String::new());
    let (query, set_query) = signal(String::new());
    let (cross_hits, set_cross_hits) = signal::<Vec<CrossFileHit>>(Vec::new());
    let (busy, set_busy) = signal(false);

    // Persist spaces to localStorage whenever they change
    Effect::new(move |_| {
        let current = spaces.get();
        save_spaces(&current);
    });

    let active_space = Signal::derive(move || {
        let id = active_space_id.get();
        let all = spaces.get();
        all.iter()
            .find(|s| s.id == id)
            .cloned()
            .or_else(|| all.into_iter().next())
            .unwrap_or_else(default_space)
    });

    let active_files = Signal::derive(move || active_space.get().files);

    let stats = Signal::derive(move || {
        let files = active_files.get();
        let total_files = files.len();
        let mut total_pages: u32 = 0;
        let mut total_bytes: u64 = 0;
        let mut summarized_count: usize = 0;
        for f in &files {
            total_pages = total_pages.saturating_add(f.meta.page_count);
            total_bytes = total_bytes.saturating_add(f.meta.file_size_bytes);
            if f.summary.is_some() {
                summarized_count += 1;
            }
        }
        (total_files, total_pages, total_bytes, summarized_count)
    });

    let handle_create_space = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let trimmed = new_space_name.get_untracked().trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        let id = format!(
            "space-{}-{}",
            js_sys::Date::now() as u64,
            (js_sys::Math::random() * 10_000.0) as u32
        );
        let name_for_status = trimmed.clone();
        let new_space = PdfSpace {
            id: id.clone(),
            name: trimmed,
            files: Vec::new(),
        };
        set_spaces.update(|list| list.push(new_space));
        set_active_space_id.set(id);
        set_new_space_name.set(String::new());
        set_cross_hits.set(Vec::new());
        on_status.run((
            StatusKind::Ok,
            i18n.tf(
                "spaces.status_created",
                "Created PDF Space \"{name}\".",
                &[("name", &name_for_status)],
            ),
        ));
    };

    let handle_delete_space = move |space_id: String| {
        let mut removed_name = None;
        set_spaces.update(|list| {
            if list.len() <= 1 {
                return;
            }
            if let Some(pos) = list.iter().position(|s| s.id == space_id) {
                removed_name = Some(list[pos].name.clone());
                list.remove(pos);
            }
        });
        if let Some(name) = removed_name {
            if active_space_id.get_untracked() == space_id {
                let fallback = spaces
                    .with_untracked(|list| list.first().map(|s| s.id.clone()))
                    .unwrap_or_else(|| "default-space".to_string());
                set_active_space_id.set(fallback);
            }
            set_cross_hits.set(Vec::new());
            on_status.run((
                StatusKind::Ok,
                i18n.tf(
                    "spaces.status_deleted",
                    "Deleted PDF Space \"{name}\".",
                    &[("name", &name)],
                ),
            ));
        }
    };

    let handle_add_files = move |_| {
        let target_space_id = active_space_id.get_untracked();
        let existing_paths: Vec<String> = active_files
            .get_untracked()
            .into_iter()
            .map(|f| f.meta.file_path)
            .collect();

        wasm_bindgen_futures::spawn_local(async move {
            let picked = tauri_api::pick_multiple_pdfs().await;
            if picked.is_empty() {
                return;
            }
            set_busy.set(true);
            let mut added: Vec<SpaceFile> = Vec::new();
            let mut first_err: Option<String> = None;

            for path in picked {
                if existing_paths.iter().any(|p| p == &path)
                    || added.iter().any(|f| f.meta.file_path == path)
                {
                    continue;
                }
                match tauri_api::inspect_pdf(&path).await {
                    Ok(meta) => added.push(SpaceFile {
                        meta,
                        summary: None,
                    }),
                    Err(err) => {
                        if first_err.is_none() {
                            first_err = Some(err);
                        }
                    }
                }
            }

            let added_len = added.len();
            if added_len > 0 {
                set_spaces.update(|list| {
                    if let Some(space) = list.iter_mut().find(|s| s.id == target_space_id) {
                        space.files.extend(added);
                    }
                });
                on_status.run((
                    StatusKind::Ok,
                    i18n.tf(
                        "spaces.status_added",
                        "Added {count} PDF(s) to your local PDF Space.",
                        &[("count", &added_len.to_string())],
                    ),
                ));
            } else if let Some(err) = first_err {
                on_status.run((StatusKind::Err, err));
            }
            set_busy.set(false);
        });
    };

    let handle_summarize_one = move |file_path: String, file_name: String| {
        let target_space_id = active_space_id.get_untracked();
        set_busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::summarize_pdf(&file_path, 3).await {
                Ok(summary) => {
                    set_spaces.update(|list| {
                        if let Some(space) = list.iter_mut().find(|s| s.id == target_space_id)
                            && let Some(entry) = space
                                .files
                                .iter_mut()
                                .find(|f| f.meta.file_path == file_path)
                        {
                            entry.summary = Some(summary);
                        }
                    });
                    on_status.run((
                        StatusKind::Ok,
                        i18n.tf(
                            "spaces.status_summary_one",
                            "Generated summary for {name}.",
                            &[("name", &file_name)],
                        ),
                    ));
                }
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.set(false);
        });
    };

    let handle_summarize_all = move |_| {
        let target_space_id = active_space_id.get_untracked();
        let current_files = active_files.get_untracked();
        if current_files.is_empty() {
            return;
        }
        set_busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            let mut updated: Vec<(String, PdfSummary)> = Vec::new();
            let mut failed: Option<String> = None;

            for f in &current_files {
                match tauri_api::summarize_pdf(&f.meta.file_path, 3).await {
                    Ok(summary) => updated.push((f.meta.file_path.clone(), summary)),
                    Err(err) => {
                        if failed.is_none() {
                            failed = Some(err);
                        }
                    }
                }
            }

            let count = updated.len();
            if count > 0 {
                set_spaces.update(|list| {
                    if let Some(space) = list.iter_mut().find(|s| s.id == target_space_id) {
                        for (path, summary) in updated {
                            if let Some(entry) =
                                space.files.iter_mut().find(|f| f.meta.file_path == path)
                            {
                                entry.summary = Some(summary);
                            }
                        }
                    }
                });
                on_status.run((
                    StatusKind::Ok,
                    i18n.tf(
                        "spaces.status_summary_all",
                        "Generated summaries across {count} file(s).",
                        &[("count", &count.to_string())],
                    ),
                ));
            } else if let Some(err) = failed {
                on_status.run((StatusKind::Err, err));
            }
            set_busy.set(false);
        });
    };

    let handle_cross_search = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = query.get_untracked().trim().to_string();
        let current_files = active_files.get_untracked();
        if q.is_empty() || current_files.is_empty() {
            return;
        }
        set_busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            let mut results: Vec<CrossFileHit> = Vec::new();
            let mut first_err: Option<String> = None;
            let total = current_files.len();

            for f in current_files {
                match tauri_api::search_text(&f.meta.file_path, &q).await {
                    Ok(hits) => {
                        if !hits.is_empty() {
                            results.push(CrossFileHit {
                                file: f.meta.file_name,
                                path: f.meta.file_path,
                                hits,
                            });
                        }
                    }
                    Err(err) => {
                        if first_err.is_none() {
                            first_err = Some(err);
                        }
                    }
                }
            }

            let matched_docs = results.len();
            set_cross_hits.set(results);
            if let Some(err) = first_err
                && matched_docs == 0
            {
                on_status.run((StatusKind::Err, err));
            } else {
                on_status.run((
                    StatusKind::Ok,
                    i18n.tf(
                        "spaces.status_search_hits",
                        "Found matches across {matched} of {total} document(s).",
                        &[
                            ("matched", &matched_docs.to_string()),
                            ("total", &total.to_string()),
                        ],
                    ),
                ));
            }
            set_busy.set(false);
        });
    };

    let handle_combine_space = move |_| {
        let current_files = active_files.get_untracked();
        if current_files.len() < 2 {
            on_status.run((
                StatusKind::Err,
                i18n.t(
                    "spaces.err_need_two",
                    "Add at least 2 PDFs to combine this PDF Space.",
                ),
            ));
            return;
        }
        let inputs: Vec<String> = current_files
            .into_iter()
            .map(|f| f.meta.file_path)
            .collect();

        wasm_bindgen_futures::spawn_local(async move {
            let Some(out) = tauri_api::pick_save_pdf("paperbat-space-combined.pdf").await else {
                return;
            };
            set_busy.set(true);
            match tauri_api::merge_pdfs(&inputs, &out).await {
                Ok(count) => {
                    on_status.run((
                        StatusKind::Ok,
                        i18n.tf(
                            "spaces.status_combined",
                            "Combined PDF Space ({pages} pages) -> {out}",
                            &[("pages", &count.to_string()), ("out", &out)],
                        ),
                    ));
                    on_open_pdf.run(out);
                }
                Err(err) => on_status.run((StatusKind::Err, err)),
            }
            set_busy.set(false);
        });
    };

    view! {
        <div class="home-main" style="padding:20px 28px 36px">
            <div class="hero-banner" style="padding:24px 26px">
                <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:14px">
                    <div>
                        <h1 style="font-size:22px;font-weight:750;color:#ffffff;letter-spacing:-0.02em">
                            {move || i18n.t("spaces.title", "PDF Spaces")}
                        </h1>
                        <p style="color:rgba(255,255,255,0.84);margin-top:5px;font-size:13px;max-width:620px;line-height:1.45">
                            {move || i18n.t("spaces.subtitle", "Group multiple PDFs to search across documents, extract key points, or combine into one file.")}
                        </p>
                    </div>
                    <div style="display:flex;gap:8px;flex-wrap:wrap">
                        <button
                            type="button"
                            class="btn btn-primary"
                            disabled=move || busy.get()
                            on:click=handle_add_files
                        >
                            {svg_icon(IC_FOLDER, 14, "currentColor")}
                            <span>{move || i18n.t("spaces.add_pdfs", "Add PDFs to Space")}</span>
                        </button>
                        <button
                            type="button"
                            class="btn"
                            disabled=move || busy.get() || active_files.get().is_empty()
                            on:click=handle_summarize_all
                            style="background:rgba(255,255,255,0.14);border-color:rgba(255,255,255,0.28);color:#ffffff"
                        >
                            {svg_icon(IC_SPARKLES, 14, "currentColor")}
                            <span>{move || i18n.t("spaces.summarize_all", "Summarize All")}</span>
                        </button>
                        <button
                            type="button"
                            class="btn"
                            disabled=move || { busy.get() || active_files.get().len() < 2 }
                            on:click=handle_combine_space
                            style="background:rgba(255,255,255,0.14);border-color:rgba(255,255,255,0.28);color:#ffffff"
                        >
                            {svg_icon(IC_LAYERS, 14, "currentColor")}
                            <span>{move || i18n.t("spaces.combine_all", "Combine All")}</span>
                        </button>
                    </div>
                </div>

                // Space switcher + create new Space
                <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap">
                    <div class="all-tools-pills" role="tablist" aria-label=move || i18n.t("spaces.title", "PDF Spaces")>
                        {move || {
                            let list = spaces.get();
                            let multi = list.len() > 1;
                            let current_id = active_space_id.get();
                            list.into_iter()
                                .map(|space| {
                                    let is_active = space.id == current_id;
                                    let sid_select = space.id.clone();
                                    let sid_delete = space.id.clone();
                                    let count = space.files.len();
                                    let display_name = if space.id == "default-space" && space.name == "Default Space" {
                                        i18n.t("spaces.default_name", "Default Space")
                                    } else {
                                        space.name.clone()
                                    };
                                    let del_aria = i18n.tf("spaces.delete_aria", "Delete space {name}", &[("name", &display_name)]);
                                    view! {
                                        <div style="display:inline-flex;align-items:center;gap:4px">
                                            <button
                                                type="button"
                                                role="tab"
                                                aria-selected=if is_active { "true" } else { "false" }
                                                class=if is_active { "all-tools-pill active" } else { "all-tools-pill" }
                                                on:click=move |_| {
                                                    set_active_space_id.set(sid_select.clone());
                                                    set_cross_hits.set(Vec::new());
                                                }
                                            >
                                                {format!("{display_name} ({count})")}
                                            </button>
                                            {multi.then(|| view! {
                                                <button
                                                    type="button"
                                                    class="mini-btn danger"
                                                    title=move || i18n.t("spaces.delete_space", "Delete Space")
                                                    aria-label=del_aria
                                                    style="color:rgba(255,255,255,0.75)"
                                                    on:click=move |_| handle_delete_space(sid_delete.clone())
                                                >
                                                    {svg_icon(IC_X, 12, "currentColor")}
                                                </button>
                                            })}
                                        </div>
                                    }
                                })
                                .collect_view()
                        }}
                    </div>

                    <form
                        on:submit=handle_create_space
                        style="display:flex;align-items:center;gap:6px"
                    >
                        <input
                            type="text"
                            class="input"
                            prop:value=move || new_space_name.get()
                            on:input=move |ev| set_new_space_name.set(event_target_value(&ev))
                            placeholder=move || i18n.t("spaces.new_placeholder", "New space name…")
                            style="width:170px;background:rgba(16,12,18,0.65);border-color:rgba(255,255,255,0.24);color:#ffffff"
                        />
                        <button
                            type="submit"
                            class="btn btn-sm"
                            disabled=move || new_space_name.get().trim().is_empty()
                            style="background:rgba(255,255,255,0.14);border-color:rgba(255,255,255,0.28);color:#ffffff"
                        >
                            {svg_icon(IC_PLUS, 13, "currentColor")}
                            <span>{move || i18n.t("spaces.new_space", "New Space")}</span>
                        </button>
                    </form>
                </div>

                <form
                    on:submit=handle_cross_search
                    style="display:flex;gap:8px;align-items:center"
                >
                    <input
                        type="text"
                        class="input"
                        prop:value=move || query.get()
                        on:input=move |ev| set_query.set(event_target_value(&ev))
                        placeholder=move || i18n.t("spaces.search_placeholder", "Search a keyword across all PDFs in this Space…")
                        style="background:rgba(16,12,18,0.72);border-color:rgba(255,255,255,0.24);color:#ffffff"
                    />
                    <button
                        type="submit"
                        class="btn btn-primary"
                        disabled=move || busy.get() || active_files.get().is_empty() || query.get().trim().is_empty()
                    >
                        {svg_icon(IC_SEARCH, 14, "currentColor")}
                        <span>{move || i18n.t("spaces.search_btn", "Search Space")}</span>
                    </button>
                </form>
            </div>

            // Quick Stats Header
            <div class="spaces-stats-grid" aria-label=move || i18n.t("spaces.stats_aria", "PDF Space statistics")>
                <div class="spaces-stat-card">
                    <div
                        class="spaces-stat-icon"
                        style="background:var(--crimson-soft);color:var(--crimson-text)"
                    >
                        {svg_icon(IC_LAYERS, 18, "currentColor")}
                    </div>
                    <div>
                        <div class="spaces-stat-value">{move || stats.get().0}</div>
                        <div class="spaces-stat-label">{move || i18n.t("spaces.stat_files", "Total Files")}</div>
                    </div>
                </div>

                <div class="spaces-stat-card">
                    <div
                        class="spaces-stat-icon"
                        style="background:var(--blue-soft);color:var(--blue)"
                    >
                        {svg_icon(IC_FILE, 18, "currentColor")}
                    </div>
                    <div>
                        <div class="spaces-stat-value">{move || stats.get().1}</div>
                        <div class="spaces-stat-label">{move || i18n.t("spaces.stat_pages", "Total Pages")}</div>
                    </div>
                </div>

                <div class="spaces-stat-card">
                    <div
                        class="spaces-stat-icon"
                        style="background:var(--purple-soft);color:var(--purple)"
                    >
                        {svg_icon(IC_FOLDER, 18, "currentColor")}
                    </div>
                    <div>
                        <div class="spaces-stat-value">{move || format_bytes(stats.get().2)}</div>
                        <div class="spaces-stat-label">{move || i18n.t("spaces.stat_size", "Total Size")}</div>
                    </div>
                </div>

                <div class="spaces-stat-card">
                    <div
                        class="spaces-stat-icon"
                        style="background:var(--green-soft);color:var(--green-text)"
                    >
                        {svg_icon(IC_CHECK, 18, "currentColor")}
                    </div>
                    <div>
                        <div class="spaces-stat-value">
                            {move || {
                                let (total, _, _, summarized) = stats.get();
                                format!("{summarized} / {total}")
                            }}
                        </div>
                        <div class="spaces-stat-label">{move || i18n.t("spaces.stat_summarized", "Summarized")}</div>
                    </div>
                </div>
            </div>

            <Show when=move || !cross_hits.get().is_empty()>
                <section class="home-panel" style="margin-top:16px">
                    <div class="home-panel-header">
                        <div>
                            <h2>{move || i18n.t("spaces.results_title", "Cross-File Search Results")}</h2>
                            <p class="home-panel-sub">
                                {move || {
                                    let matched = cross_hits.get().len();
                                    let total = active_files.get().len();
                                    i18n.tf(
                                        "spaces.results_sub",
                                        "Matched in {matched} of {total} document(s)",
                                        &[("matched", &matched.to_string()), ("total", &total.to_string())],
                                    )
                                }}
                            </p>
                        </div>
                        <button
                            type="button"
                            class="btn btn-sm"
                            on:click=move |_| set_cross_hits.set(Vec::new())
                        >
                            {move || i18n.t("spaces.clear_results", "Clear results")}
                        </button>
                    </div>
                    <div>
                        {move || {
                            cross_hits
                                .get()
                                .into_iter()
                                .map(|res| {
                                    let open_path = res.path.clone();
                                    let hit_len = res.hits.len();
                                    view! {
                                        <div class="space-hit-row">
                                            <div style="display:flex;justify-content:space-between;align-items:center;gap:10px">
                                                <div style="display:flex;align-items:center;gap:8px;min-width:0">
                                                    {svg_icon(IC_FILE, 15, "var(--crimson-text)")}
                                                    <strong style="color:var(--text)">{res.file}</strong>
                                                    <span class="all-tools-category-count">
                                                        {move || i18n.tf("spaces.hit_count", "{count} hit(s)", &[("count", &hit_len.to_string())])}
                                                    </span>
                                                </div>
                                                <button
                                                    type="button"
                                                    class="btn btn-sm"
                                                    on:click=move |_| on_open_pdf.run(open_path.clone())
                                                >
                                                    {svg_icon(IC_ARROW_RIGHT, 12, "currentColor")}
                                                    <span>{move || i18n.t("common.open", "Open")}</span>
                                                </button>
                                            </div>
                                            {res.hits
                                                .into_iter()
                                                .take(4)
                                                .map(|h| {
                                                    view! {
                                                        <div class="space-hit-snippet">
                                                            <strong style="color:var(--text)">
                                                                {move || i18n.tf("common.page_n_colon", "Page {page}:", &[("page", &h.page_number.to_string())])}
                                                            </strong>
                                                            {format!(" \u{2026}{}\u{2026}", h.snippet)}
                                                        </div>
                                                    }
                                                })
                                                .collect_view()}
                                        </div>
                                    }
                                })
                                .collect_view()
                        }}
                    </div>
                </section>
            </Show>

            <section class="home-panel" style="margin-top:16px">
                <div class="home-panel-header">
                    <div>
                        <h2>
                            {move || {
                                let space = active_space.get();
                                let display_name = if space.id == "default-space" && space.name == "Default Space" {
                                    i18n.t("spaces.default_name", "Default Space")
                                } else {
                                    space.name
                                };
                                i18n.tf(
                                    "spaces.files_in",
                                    "Files in {name} ({count})",
                                    &[("name", &display_name), ("count", &space.files.len().to_string())],
                                )
                            }}
                        </h2>
                    </div>
                    <Show when=move || !active_files.get().is_empty()>
                        <button
                            type="button"
                            class="btn btn-sm btn-danger"
                            disabled=move || busy.get()
                            on:click=move |_| {
                                let sid = active_space_id.get_untracked();
                                set_spaces.update(|list| {
                                    if let Some(space) = list.iter_mut().find(|s| s.id == sid) {
                                        space.files.clear();
                                    }
                                });
                                set_cross_hits.set(Vec::new());
                            }
                        >
                            {svg_icon(IC_TRASH, 13, "currentColor")}
                            <span>{move || i18n.t("spaces.clear_space", "Clear Space")}</span>
                        </button>
                    </Show>
                </div>

                {move || {
                    let files = active_files.get();
                    if files.is_empty() {
                        view! {
                            <div class="recent-empty-drop">
                                <div class="recent-empty-icon">
                                    {svg_icon(IC_FOLDER, 22, "currentColor")}
                                </div>
                                <strong style="font-size:14px;color:var(--text)">
                                    {move || i18n.t("spaces.empty_title", "Your PDF Space is empty")}
                                </strong>
                                <p style="font-size:12.5px;max-width:380px;line-height:1.5">
                                    {move || i18n.t("spaces.empty_desc", "Add two or more PDFs to search across documents, extract key points, or merge them into one file.")}
                                </p>
                                <button
                                    type="button"
                                    class="btn btn-primary"
                                    disabled=move || busy.get()
                                    on:click=handle_add_files
                                >
                                    {svg_icon(IC_FOLDER, 14, "currentColor")}
                                    <span>{move || i18n.t("spaces.add_pdfs", "Add PDFs to Space")}</span>
                                </button>
                            </div>
                        }
                        .into_any()
                    } else {
                        view! {
                            <div class="spaces-file-grid">
                                {files
                                    .into_iter()
                                    .map(|f| {
                                        let path_open = f.meta.file_path.clone();
                                        let path_sum = f.meta.file_path.clone();
                                        let path_rm = f.meta.file_path.clone();
                                        let name_sum = f.meta.file_name.clone();
                                        let name_title = f.meta.file_name.clone();
                                        let name_open_aria = i18n.tf("spaces.open_aria", "Open {name}", &[("name", &f.meta.file_name)]);
                                        let name_rm_aria = i18n.tf("spaces.remove_aria", "Remove {name}", &[("name", &f.meta.file_name)]);
                                        let page_count_s = f.meta.page_count.to_string();
                                        let size_s = format_bytes(f.meta.file_size_bytes);
                                        let summary = f.summary;

                                        view! {
                                            <div class="space-file-card">
                                                <div style="display:flex;justify-content:space-between;align-items:flex-start;gap:8px">
                                                    <div style="display:flex;align-items:center;gap:10px;min-width:0;flex:1">
                                                        <div class="pdf-file-badge">"PDF"</div>
                                                        <div style="min-width:0;flex:1">
                                                            <div class="recent-title" title=name_title>
                                                                {f.meta.file_name}
                                                            </div>
                                                            <div class="recent-sub">
                                                                {move || i18n.tf(
                                                                    "spaces.file_meta",
                                                                    "{pages} page(s) · {size}",
                                                                    &[("pages", &page_count_s), ("size", &size_s)],
                                                                )}
                                                            </div>
                                                        </div>
                                                    </div>
                                                    <div style="display:flex;gap:3px;flex-shrink:0">
                                                        <button
                                                            type="button"
                                                            class="mini-btn"
                                                            title=move || i18n.t("spaces.summarize_one", "Summarize")
                                                            disabled=move || busy.get()
                                                            on:click=move |_| {
                                                                handle_summarize_one(path_sum.clone(), name_sum.clone());
                                                            }
                                                        >
                                                            {svg_icon(IC_SPARKLES, 14, "#a78bfa")}
                                                        </button>
                                                        <button
                                                            type="button"
                                                            class="mini-btn"
                                                            title=move || i18n.t("home.open_in_tab", "Open in tab")
                                                            aria-label=name_open_aria
                                                            on:click=move |_| on_open_pdf.run(path_open.clone())
                                                        >
                                                            {svg_icon(IC_ARROW_RIGHT, 14, "currentColor")}
                                                        </button>
                                                        <button
                                                            type="button"
                                                            class="mini-btn danger"
                                                            title=move || i18n.t("spaces.remove_from_space", "Remove from space")
                                                            aria-label=name_rm_aria
                                                            on:click=move |_| {
                                                                let sid = active_space_id.get_untracked();
                                                                let target = path_rm.clone();
                                                                set_spaces.update(|list| {
                                                                    if let Some(space) = list.iter_mut().find(|s| s.id == sid) {
                                                                        space.files.retain(|x| x.meta.file_path != target);
                                                                    }
                                                                });
                                                            }
                                                        >
                                                            {svg_icon(IC_TRASH, 14, "currentColor")}
                                                        </button>
                                                    </div>
                                                </div>

                                                {match summary {
                                                    Some(sum) => {
                                                        let words_s = sum.word_count.to_string();
                                                        let mins_s = sum.estimated_read_minutes.to_string();
                                                        view! {
                                                        <div class="space-summary-box">
                                                            <div class="space-summary-meta">
                                                                {move || i18n.tf(
                                                                    "spaces.read_meta",
                                                                    "{words} words · ~{mins} min read",
                                                                    &[("words", &words_s), ("mins", &mins_s)],
                                                                )}
                                                            </div>
                                                            <ul class="space-summary-list">
                                                                {sum.key_points
                                                                    .into_iter()
                                                                    .map(|pt| view! { <li>{pt}</li> })
                                                                    .collect_view()}
                                                            </ul>
                                                        </div>
                                                    }
                                                    .into_any()
                                                    },
                                                    None => view! {
                                                        <div style="font-size:11.5px;color:var(--text-faint);padding-top:4px;border-top:1px solid var(--border-subtle)">
                                                            {move || i18n.tf(
                                                                "spaces.empty_summary_hint",
                                                                "Click the sparkle icon or {action} above to extract key points.",
                                                                &[("action", &i18n.t("spaces.summarize_all", "Summarize All"))],
                                                            )}
                                                        </div>
                                                    }
                                                    .into_any(),
                                                }}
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
    }
}
