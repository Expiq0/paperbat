use crate::components::all_tools_view::AllToolsView;
use crate::components::document_studio::DocumentStudio;
use crate::components::home_view::HomeView;
use crate::components::pdf_spaces_view::PdfSpacesView;
use crate::components::translation_settings::TranslationSettings;
use crate::i18n::{CUSTOM_CODE, I18n};
use crate::icons::*;
use crate::tauri_api::{
    self, format_bytes, listen_tauri_event, now_hhmm, set_document_theme, storage_get,
    storage_remove, storage_set,
};
use crate::types::{OpenTab, RecentFileEntry, SavedSessionTab, StatusKind, StatusMsg};
use leptos::prelude::*;
use std::collections::HashMap;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

const RECENT_STORAGE_KEY: &str = "paperbat.recent.v1";
const THEME_STORAGE_KEY: &str = "paperbat.theme.v1";
const AUTO_UPDATE_KEY: &str = "paperbat.autocheck_updates.v1";

fn load_auto_update() -> bool {
    matches!(storage_get(AUTO_UPDATE_KEY).as_deref(), Some("true"))
}
fn normalize_path_key(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.len() >= 2 && trimmed.as_bytes()[1] == b':' {
        trimmed.replace('/', "\\").to_ascii_lowercase()
    } else {
        trimmed.to_string()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveView {
    Home,
    AllTools,
    Spaces,
    Doc,
}

const SESSION_STORAGE_KEY: &str = "paperbat.session.v1";

fn load_recents() -> Vec<RecentFileEntry> {
    storage_get(RECENT_STORAGE_KEY)
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn load_theme() -> String {
    match storage_get(THEME_STORAGE_KEY).as_deref() {
        Some("light") => "light".to_string(),
        _ => "dark".to_string(),
    }
}

fn load_saved_session() -> Vec<SavedSessionTab> {
    storage_get(SESSION_STORAGE_KEY)
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_session_tabs(tabs: &[OpenTab]) {
    if tabs.is_empty() {
        storage_remove(SESSION_STORAGE_KEY);
        return;
    }
    let snapshot: Vec<SavedSessionTab> = tabs
        .iter()
        .map(|t| SavedSessionTab {
            original_path: t.original_path.clone(),
            working_path: t.meta.file_path.clone(),
            file_name: t.meta.file_name.clone(),
            dirty: t.dirty,
        })
        .collect();
    if let Ok(json) = serde_json::to_string(&snapshot) {
        storage_set(SESSION_STORAGE_KEY, &json);
    }
}

struct PaletteItem {
    id: &'static str,
    title_key: &'static str,
    title: &'static str,
    sub_key: &'static str,
    subtitle: &'static str,
    badge_key: &'static str,
    badge: &'static str,
}

const PALETTE_ITEMS: &[PaletteItem] = &[
    PaletteItem {
        id: "open",
        title_key: "palette.open.title",
        title: "Open PDF File...",
        sub_key: "palette.open.sub",
        subtitle: "Browse local disk (Ctrl+O)",
        badge_key: "palette.badge.file",
        badge: "File",
    },
    PaletteItem {
        id: "sample",
        title_key: "palette.sample.title",
        title: "New Sample PDF",
        sub_key: "palette.sample.sub",
        subtitle: "Generate a clean multi-page test document",
        badge_key: "palette.badge.create",
        badge: "Create",
    },
    PaletteItem {
        id: "all_tools",
        title_key: "palette.all_tools.title",
        title: "All Tools Directory (36 Tools)",
        sub_key: "palette.all_tools.sub",
        subtitle: "Browse all 36 PDF tools",
        badge_key: "palette.badge.view",
        badge: "View",
    },
    PaletteItem {
        id: "scan_to_pdf",
        title_key: "palette.scan_to_pdf.title",
        title: "Create PDF from Scan",
        sub_key: "palette.scan_to_pdf.sub",
        subtitle: "Capture from a local WIA or SANE scanner",
        badge_key: "palette.badge.create",
        badge: "Create",
    },
    PaletteItem {
        id: "insert_from_file",
        title_key: "palette.insert_from_file.title",
        title: "Insert Pages from File",
        sub_key: "palette.insert_from_file.sub",
        subtitle: "Insert a PDF, Word (.docx), or image after current page",
        badge_key: "palette.badge.pages",
        badge: "Pages",
    },
    PaletteItem {
        id: "spaces",
        title_key: "palette.spaces.title",
        title: "PDF Spaces (Work Across Files)",
        sub_key: "palette.spaces.sub",
        subtitle: "Group PDFs and search across all of them",
        badge_key: "palette.badge.view",
        badge: "View",
    },
    PaletteItem {
        id: "home",
        title_key: "palette.home.title",
        title: "Go to Home Dashboard",
        sub_key: "palette.home.sub",
        subtitle: "Recent files, templates & quick actions",
        badge_key: "palette.badge.view",
        badge: "View",
    },
    PaletteItem {
        id: "edit",
        title_key: "palette.edit.title",
        title: "Edit PDF (In-Place Text & Images)",
        sub_key: "palette.edit.sub",
        subtitle: "Click existing text or images directly in stream",
        badge_key: "palette.badge.edit",
        badge: "Edit",
    },
    PaletteItem {
        id: "export",
        title_key: "palette.export.title",
        title: "Export PDF (Word .docx / MD / HTML / PNG)",
        sub_key: "palette.export.sub",
        subtitle: "Convert to Word, Markdown, HTML, or images",
        badge_key: "palette.badge.convert",
        badge: "Convert",
    },
    PaletteItem {
        id: "organize",
        title_key: "palette.organize.title",
        title: "Organize Pages Grid",
        sub_key: "palette.organize.sub",
        subtitle: "Reorder, rotate, duplicate, extract & insert blank",
        badge_key: "palette.badge.pages",
        badge: "Pages",
    },
    PaletteItem {
        id: "combine",
        title_key: "palette.combine.title",
        title: "Combine / Merge PDFs",
        sub_key: "palette.combine.sub",
        subtitle: "Merge multiple PDFs into one file",
        badge_key: "palette.badge.pages",
        badge: "Pages",
    },
    PaletteItem {
        id: "compress",
        title_key: "palette.compress.title",
        title: "Compress PDF",
        sub_key: "palette.compress.sub",
        subtitle: "Downsample images & compact streams",
        badge_key: "palette.badge.optimize",
        badge: "Optimize",
    },
    PaletteItem {
        id: "sign",
        title_key: "palette.sign.title",
        title: "Fill & Sign (Draw / Type)",
        sub_key: "palette.sign.sub",
        subtitle: "Transparent /SMask signature stamp",
        badge_key: "palette.badge.sign",
        badge: "Sign",
    },
    PaletteItem {
        id: "preflight",
        title_key: "palette.preflight.title",
        title: "Print & Archival Preflight Audit",
        sub_key: "palette.preflight.sub",
        subtitle: "0–100 score: fonts, images, metadata & encryption",
        badge_key: "palette.badge.inspect",
        badge: "Inspect",
    },
    PaletteItem {
        id: "compare",
        title_key: "palette.compare.title",
        title: "Visual Compare (Pixel + Text Diff)",
        sub_key: "palette.compare.sub",
        subtitle: "Side-by-side magenta visual diff",
        badge_key: "palette.badge.inspect",
        badge: "Inspect",
    },
    PaletteItem {
        id: "bates",
        title_key: "palette.bates.title",
        title: "Headers, Footers & Bates Numbering",
        sub_key: "palette.bates.sub",
        subtitle: "Legal exhibit prefixes & page numbering",
        badge_key: "palette.badge.pages",
        badge: "Pages",
    },
    PaletteItem {
        id: "protect",
        title_key: "palette.protect.title",
        title: "Protect PDF (AES-256 Encryption)",
        sub_key: "palette.protect.sub",
        subtitle: "Lock PDF with PDF 2.0 AES-256 password",
        badge_key: "palette.badge.secure",
        badge: "Secure",
    },
    PaletteItem {
        id: "redact",
        title_key: "palette.redact.title",
        title: "Redact Permanently",
        sub_key: "palette.redact.sub",
        subtitle: "Black out sensitive regions",
        badge_key: "palette.badge.secure",
        badge: "Secure",
    },
    PaletteItem {
        id: "sanitize",
        title_key: "palette.sanitize.title",
        title: "Sanitize Hidden Metadata",
        sub_key: "palette.sanitize.sub",
        subtitle: "Strip /Info dictionary and XMP metadata",
        badge_key: "palette.badge.secure",
        badge: "Secure",
    },
    PaletteItem {
        id: "load_lang",
        title_key: "palette.load_lang.title",
        title: "Load Language File (.json)...",
        sub_key: "palette.load_lang.sub",
        subtitle: "Import a custom translation pack offline",
        badge_key: "palette.badge.ui",
        badge: "UI",
    },
    PaletteItem {
        id: "theme",
        title_key: "palette.theme.title",
        title: "Toggle Dark / Light Theme",
        sub_key: "palette.theme.sub",
        subtitle: "Switch between Dark Studio & Light Paper",
        badge_key: "palette.badge.ui",
        badge: "UI",
    },
    PaletteItem {
        id: "shortcuts",
        title_key: "palette.shortcuts.title",
        title: "Keyboard Shortcuts Cheat Sheet",
        sub_key: "palette.shortcuts.sub",
        subtitle: "View all keyboard shortcuts (?)",
        badge_key: "palette.badge.help",
        badge: "Help",
    },
    PaletteItem {
        id: "check_updates",
        title_key: "palette.updates.title",
        title: "Check for Updates (GitHub Releases)",
        sub_key: "palette.updates.sub",
        subtitle: "Verify latest release checksum and install",
        badge_key: "palette.badge.help",
        badge: "Help",
    },
    PaletteItem {
        id: "default_app",
        title_key: "palette.default_app.title",
        title: "Set Paperbat as Default PDF App",
        sub_key: "palette.default_app.sub",
        subtitle: "Register Paperbat to open local and downloaded PDFs",
        badge_key: "palette.badge.ui",
        badge: "UI",
    },
];

fn copy_str_clipboard(text: &str) {
    if let Some(win) = web_sys::window() {
        let nav = win.navigator();
        if let Ok(clip) = js_sys::Reflect::get(&nav, &JsValue::from_str("clipboard"))
            && !clip.is_undefined()
            && !clip.is_null()
            && let Ok(write_fn) = js_sys::Reflect::get(&clip, &JsValue::from_str("writeText"))
            && let Ok(func) = write_fn.dyn_into::<js_sys::Function>()
        {
            let _ = func.call1(&clip, &JsValue::from_str(text));
        }
    }
}

#[component]
pub fn App() -> impl IntoView {
    let i18n = I18n::new();
    provide_context(i18n);
    let locale_input_ref = NodeRef::<leptos::html::Input>::new();
    let (tabs, set_tabs) = signal::<Vec<OpenTab>>(Vec::new());
    let (active_tab_id, set_active_tab_id) = signal::<String>("home".to_string());
    let (recent_files, set_recent_files) = signal::<Vec<RecentFileEntry>>(load_recents());
    let (theme, set_theme) = signal::<String>(load_theme());
    let (menu_open, set_menu_open) = signal(false);
    let (translation_settings_open, set_translation_settings_open) = signal(false);
    let (shortcuts_open, set_shortcuts_open) = signal(false);
    let (palette_open, set_palette_open) = signal(false);
    let (palette_query, set_palette_query) = signal(String::new());
    let (drag_hover, set_drag_hover) = signal(false);
    let (pending_close_tab, set_pending_close_tab) = signal::<Option<String>>(None);
    let (pending_unlock, set_pending_unlock) = signal::<Option<(String, Option<String>)>>(None);
    let (unlock_password, set_unlock_password) = signal(String::new());
    let (unlock_error, set_unlock_error) = signal::<Option<String>>(None);
    let (unlock_busy, set_unlock_busy) = signal(false);
    let (update_modal_open, set_update_modal_open) = signal(false);
    let (auto_check_updates, set_auto_check_updates) = signal(load_auto_update());
    let (update_checking, set_update_checking) = signal(false);
    let (update_installing, set_update_installing) = signal(false);
    let (update_info, set_update_info) = signal::<Option<tauri_api::UpdateInfo>>(None);
    let (update_error, set_update_error) = signal::<Option<String>>(None);
    let (update_progress, set_update_progress) = signal::<Option<tauri_api::UpdateProgress>>(None);
    let (update_available_badge, set_update_available_badge) = signal::<Option<String>>(None);
    let (recent_thumbs, set_recent_thumbs) = signal::<HashMap<String, String>>(HashMap::new());
    let (is_default_pdf_app, set_is_default_pdf_app) = signal(false);
    let (browser_guide_open, set_browser_guide_open) = signal(false);
    let (recoverable_session, set_recoverable_session) =
        signal::<Vec<SavedSessionTab>>(load_saved_session());
    let (status, set_status) = signal(StatusMsg {
        kind: StatusKind::Idle,
        text: "__READY__".to_string(),
    });

    let set_status_msg = Callback::new(move |(kind, text): (StatusKind, String)| {
        set_status.set(StatusMsg { kind, text });
    });

    // Apply theme to <html data-theme="...">
    Effect::new(move |_| {
        let t = theme.get();
        set_document_theme(&t);
        storage_set(THEME_STORAGE_KEY, &t);
    });

    // Persist recents
    Effect::new(move |_| {
        let list = recent_files.get();
        let trimmed: Vec<_> = list.into_iter().take(30).collect();
        if let Ok(json) = serde_json::to_string(&trimmed) {
            storage_set(RECENT_STORAGE_KEY, &json);
        }
    });

    // Autosave active session snapshot for crash recovery
    Effect::new(move |_| {
        let current = tabs.get();
        if !current.is_empty() {
            save_session_tabs(&current);
        }
    });

    // Open a PDF path in a new or existing tab
    let open_path_with_tool = move |path: String, initial_tool: Option<String>| {
        let target_key = normalize_path_key(&path);
        let existing_id = tabs.with_untracked(|list| {
            list.iter()
                .find(|t| {
                    normalize_path_key(&t.original_path) == target_key
                        || normalize_path_key(&t.meta.file_path) == target_key
                })
                .map(|t| t.id.clone())
        });
        if let Some(id) = existing_id {
            if let Some(tool) = initial_tool {
                set_tabs.update(|list| {
                    if let Some(t) = list.iter_mut().find(|t| t.id == id) {
                        t.initial_tool = Some(tool);
                        t.initial_tool_seq = t.initial_tool_seq.wrapping_add(1);
                    }
                });
            }
            set_active_tab_id.set(id);
            return;
        }
        let is_docx = path.to_ascii_lowercase().ends_with(".docx");
        set_status.set(StatusMsg {
            kind: StatusKind::Idle,
            text: if is_docx {
                i18n.t("status.converting_docx", "Converting Word document…")
            } else {
                i18n.t("status.opening_pdf", "Opening PDF…")
            },
        });
        wasm_bindgen_futures::spawn_local(async move {
            let effective_path = if is_docx {
                match tauri_api::create_temp_output("word_doc").await {
                    Ok(tmp_pdf) => match tauri_api::docx_to_pdf(&path, &tmp_pdf).await {
                        Ok(_) => tmp_pdf,
                        Err(err) => {
                            set_status.set(StatusMsg {
                                kind: StatusKind::Err,
                                text: i18n.tf(
                                    "status.err_open_docx",
                                    "Could not open Word document: {err}",
                                    &[("err", &err)],
                                ),
                            });
                            return;
                        }
                    },
                    Err(err) => {
                        set_status.set(StatusMsg {
                            kind: StatusKind::Err,
                            text: err,
                        });
                        return;
                    }
                }
            } else {
                path.clone()
            };

            match tauri_api::inspect_pdf(&effective_path).await {
                Ok(mut meta) => {
                    if is_docx {
                        let nice_name = std::path::Path::new(&path)
                            .file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| meta.file_name.clone());
                        meta.file_name = nice_name;
                    }
                    let tab_id = format!(
                        "tab-{}-{}",
                        js_sys::Date::now() as u64,
                        (js_sys::Math::random() * 10000.0) as u32
                    );
                    let entry = RecentFileEntry {
                        path: path.clone(),
                        name: meta.file_name.clone(),
                        pages: meta.page_count,
                        size_bytes: meta.file_size_bytes,
                        opened_at: now_hhmm(),
                        starred: recent_files
                            .with_untracked(|r| r.iter().any(|x| x.path == path && x.starred)),
                    };
                    let msg = i18n.tf(
                        "status.opened",
                        "Opened {name} ({pages} pages · {size})",
                        &[
                            ("name", &meta.file_name),
                            ("pages", &meta.page_count.to_string()),
                            ("size", &format_bytes(meta.file_size_bytes)),
                        ],
                    );
                    let new_tab = OpenTab {
                        id: tab_id.clone(),
                        original_path: if is_docx {
                            effective_path
                        } else {
                            path.clone()
                        },
                        meta,
                        undo_stack: Vec::new(),
                        redo_stack: Vec::new(),
                        dirty: false,
                        initial_tool,
                        initial_tool_seq: 1,
                    };
                    set_tabs.update(|list| list.push(new_tab));
                    set_active_tab_id.set(tab_id);
                    set_recent_files.update(|list| {
                        list.retain(|x| x.path != path);
                        list.insert(0, entry);
                    });
                    set_recoverable_session.set(Vec::new());
                    set_status.set(StatusMsg {
                        kind: StatusKind::Ok,
                        text: msg,
                    });
                }
                Err(err) => {
                    if err == "PASSWORD_REQUIRED" {
                        set_unlock_password.set(String::new());
                        set_unlock_error.set(None);
                        set_pending_unlock.set(Some((path, initial_tool)));
                        set_status.set(StatusMsg {
                            kind: StatusKind::Idle,
                            text: i18n.t("dialog.unlock.status", "Password required to open PDF"),
                        });
                    } else {
                        set_status.set(StatusMsg {
                            kind: StatusKind::Err,
                            text: err,
                        });
                    }
                }
            }
        });
    };

    let open_path_cb = Callback::new(move |path: String| {
        open_path_with_tool(path, None);
    });

    let open_file_dialog = Callback::new(move |_: ()| {
        wasm_bindgen_futures::spawn_local(async move {
            if let Some(p) = tauri_api::pick_open_pdf().await {
                open_path_with_tool(p, None);
            }
        });
    });

    let create_sample_cb = Callback::new(move |_: ()| {
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::create_sample_pdf().await {
                Ok(path) => open_path_with_tool(path, None),
                Err(err) => set_status.set(StatusMsg {
                    kind: StatusKind::Err,
                    text: err,
                }),
            }
        });
    });

    let create_template_cb = Callback::new(move |kind: String| {
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::create_template_pdf(&kind).await {
                Ok(path) => open_path_with_tool(path, None),
                Err(err) => set_status.set(StatusMsg {
                    kind: StatusKind::Err,
                    text: err,
                }),
            }
        });
    });

    let combine_files_cb = Callback::new(move |_: ()| {
        wasm_bindgen_futures::spawn_local(async move {
            let files = tauri_api::pick_multiple_pdfs().await;
            if files.len() < 2 {
                return;
            }
            if let Some(out) = tauri_api::pick_save_pdf("combined.pdf").await {
                match tauri_api::merge_pdfs(&files, &out).await {
                    Ok(pages) => {
                        set_status.set(StatusMsg {
                            kind: StatusKind::Ok,
                            text: i18n.tf(
                                "status.combined",
                                "Combined {files} files ({pages} pages)",
                                &[
                                    ("files", &files.len().to_string()),
                                    ("pages", &pages.to_string()),
                                ],
                            ),
                        });
                        open_path_with_tool(out, None);
                    }
                    Err(err) => set_status.set(StatusMsg {
                        kind: StatusKind::Err,
                        text: err,
                    }),
                }
            }
        });
    });

    let images_to_pdf_cb = Callback::new(move |_: ()| {
        wasm_bindgen_futures::spawn_local(async move {
            let imgs = tauri_api::pick_images().await;
            if imgs.is_empty() {
                return;
            }
            if let Some(out) = tauri_api::pick_save_pdf("images.pdf").await {
                match tauri_api::images_to_pdf(&imgs, &out).await {
                    Ok(pages) => {
                        set_status.set(StatusMsg {
                            kind: StatusKind::Ok,
                            text: i18n.tf(
                                "status.created_images_pdf",
                                "Created {pages}-page PDF from images",
                                &[("pages", &pages.to_string())],
                            ),
                        });
                        open_path_with_tool(out, None);
                    }
                    Err(err) => set_status.set(StatusMsg {
                        kind: StatusKind::Err,
                        text: err,
                    }),
                }
            }
        });
    });

    let scan_to_pdf_cb = Callback::new(move |_: ()| {
        set_status.set(StatusMsg {
            kind: StatusKind::Idle,
            text: i18n.t("scan.scanning", "Opening scanner..."),
        });
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::scan_to_pdf().await {
                Ok(path) => open_path_with_tool(path, None),
                Err(err) => {
                    let (kind, text) = tauri_api::format_scan_error(&i18n, &err);
                    set_status.try_set(StatusMsg { kind, text });
                }
            }
        });
    });

    let quick_action_cb = Callback::new(move |tool: String| {
        wasm_bindgen_futures::spawn_local(async move {
            if let Some(path) = tauri_api::pick_open_pdf().await {
                open_path_with_tool(path, Some(tool));
            }
        });
    });

    let toggle_star_cb = Callback::new(move |path: String| {
        set_recent_files.update(|list| {
            if let Some(item) = list.iter_mut().find(|r| r.path == path) {
                item.starred = !item.starred;
            }
        });
    });

    // Apply live edit -> push current file onto undo stack
    let apply_edit_cb = Callback::new(move |(new_path, label): (String, String)| {
        let cur_id = active_tab_id.get_untracked();
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::inspect_pdf(&new_path).await {
                Ok(new_meta) => {
                    set_tabs.update(|list| {
                        if let Some(tab) = list.iter_mut().find(|t| t.id == cur_id) {
                            let prev_path = tab.meta.file_path.clone();
                            tab.undo_stack.push(prev_path);
                            tab.redo_stack.clear();
                            tab.meta = new_meta;
                            tab.dirty = true;
                        }
                    });
                    set_status.set(StatusMsg {
                        kind: StatusKind::Ok,
                        text: i18n.tf(
                            "status.edit_hint",
                            "{label} - Ctrl+Z to Undo · Ctrl+S to Save",
                            &[("label", &label)],
                        ),
                    });
                }
                Err(err) => set_status.set(StatusMsg {
                    kind: StatusKind::Err,
                    text: err,
                }),
            }
        });
    });

    let undo_cb = Callback::new(move |_: ()| {
        let cur_id = active_tab_id.get_untracked();
        let target = tabs.with_untracked(|list| {
            list.iter()
                .find(|t| t.id == cur_id)
                .and_then(|t| t.undo_stack.last().cloned())
        });
        let Some(prev_path) = target else {
            return;
        };
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok(meta) = tauri_api::inspect_pdf(&prev_path).await {
                set_tabs.update(|list| {
                    if let Some(tab) = list.iter_mut().find(|t| t.id == cur_id)
                        && let Some(popped) = tab.undo_stack.pop()
                    {
                        tab.redo_stack.push(tab.meta.file_path.clone());
                        tab.dirty = popped != tab.original_path;
                        tab.meta = meta;
                    }
                });
                set_status.set(StatusMsg {
                    kind: StatusKind::Ok,
                    text: i18n.t("status.undid", "Undid last edit"),
                });
            }
        });
    });

    let redo_cb = Callback::new(move |_: ()| {
        let cur_id = active_tab_id.get_untracked();
        let target = tabs.with_untracked(|list| {
            list.iter()
                .find(|t| t.id == cur_id)
                .and_then(|t| t.redo_stack.last().cloned())
        });
        let Some(next_path) = target else {
            return;
        };
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok(meta) = tauri_api::inspect_pdf(&next_path).await {
                set_tabs.update(|list| {
                    if let Some(tab) = list.iter_mut().find(|t| t.id == cur_id)
                        && let Some(popped) = tab.redo_stack.pop()
                    {
                        tab.undo_stack.push(tab.meta.file_path.clone());
                        tab.dirty = popped != tab.original_path;
                        tab.meta = meta;
                    }
                });
                set_status.set(StatusMsg {
                    kind: StatusKind::Ok,
                    text: i18n.t("status.redid", "Redid edit"),
                });
            }
        });
    });

    let save_cb = Callback::new(move |_: ()| {
        let cur_id = active_tab_id.get_untracked();
        let pair = tabs.with_untracked(|list| {
            list.iter().find(|t| t.id == cur_id).map(|t| {
                (
                    t.meta.file_path.clone(),
                    t.original_path.clone(),
                    t.meta.file_name.clone(),
                )
            })
        });
        let Some((working, orig, name)) = pair else {
            return;
        };
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::copy_file(&working, &orig).await {
                Ok(()) => {
                    set_tabs.update(|list| {
                        if let Some(t) = list.iter_mut().find(|t| t.id == cur_id) {
                            t.dirty = false;
                        }
                    });
                    set_status.set(StatusMsg {
                        kind: StatusKind::Ok,
                        text: i18n.tf("status.saved", "Saved {name}", &[("name", &name)]),
                    });
                }
                Err(err) => set_status.set(StatusMsg {
                    kind: StatusKind::Err,
                    text: err,
                }),
            }
        });
    });

    let save_as_cb = Callback::new(move |_: ()| {
        let cur_id = active_tab_id.get_untracked();
        let pair = tabs.with_untracked(|list| {
            list.iter()
                .find(|t| t.id == cur_id)
                .map(|t| (t.meta.file_path.clone(), t.meta.file_name.clone()))
        });
        let Some((working, name)) = pair else {
            return;
        };
        wasm_bindgen_futures::spawn_local(async move {
            if let Some(dest) = tauri_api::pick_save_pdf(&name).await {
                match tauri_api::copy_file(&working, &dest).await {
                    Ok(()) => {
                        set_tabs.update(|list| {
                            if let Some(t) = list.iter_mut().find(|t| t.id == cur_id) {
                                t.original_path = dest.clone();
                                t.dirty = false;
                            }
                        });
                        set_status.set(StatusMsg {
                            kind: StatusKind::Ok,
                            text: i18n.tf(
                                "status.saved_copy",
                                "Saved copy to {dest}",
                                &[("dest", &dest)],
                            ),
                        });
                    }
                    Err(err) => set_status.set(StatusMsg {
                        kind: StatusKind::Err,
                        text: err,
                    }),
                }
            }
        });
    });

    let force_close_tab = move |id: String| {
        set_tabs.update(|list| list.retain(|t| t.id != id));
        if active_tab_id.get_untracked() == id {
            let fallback = tabs.with_untracked(|list| {
                list.last()
                    .map(|t| t.id.clone())
                    .unwrap_or_else(|| "home".to_string())
            });
            set_active_tab_id.set(fallback);
        }
        if tabs.with_untracked(|l| l.is_empty()) {
            storage_remove(SESSION_STORAGE_KEY);
        }
    };

    let close_tab = move |id: String| {
        let is_dirty = tabs.with_untracked(|list| list.iter().any(|t| t.id == id && t.dirty));
        if is_dirty {
            set_pending_close_tab.set(Some(id));
        } else {
            force_close_tab(id);
        }
    };

    let save_and_close_tab = move |id: String| {
        let pair = tabs.with_untracked(|list| {
            list.iter().find(|t| t.id == id).map(|t| {
                (
                    t.meta.file_path.clone(),
                    t.original_path.clone(),
                    t.meta.file_name.clone(),
                )
            })
        });
        let Some((working, orig, name)) = pair else {
            set_pending_close_tab.set(None);
            force_close_tab(id);
            return;
        };
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::copy_file(&working, &orig).await {
                Ok(()) => {
                    set_pending_close_tab.set(None);
                    force_close_tab(id);
                    set_status.set(StatusMsg {
                        kind: StatusKind::Ok,
                        text: i18n.tf("status.saved", "Saved {name}", &[("name", &name)]),
                    });
                }
                Err(err) => {
                    set_pending_close_tab.set(None);
                    set_status.set(StatusMsg {
                        kind: StatusKind::Err,
                        text: err,
                    });
                }
            }
        });
    };

    let submit_unlock = move || {
        let Some((orig_path, tool)) = pending_unlock.get_untracked() else {
            return;
        };
        let pw = unlock_password.get_untracked();
        if pw.is_empty() || unlock_busy.get_untracked() {
            return;
        }
        set_unlock_busy.set(true);
        set_unlock_error.set(None);
        wasm_bindgen_futures::spawn_local(async move {
            let res = match tauri_api::create_temp_output("unlocked").await {
                Ok(tmp) => tauri_api::unlock_pdf(&orig_path, &pw, &tmp)
                    .await
                    .map(|()| tmp),
                Err(e) => Err(e),
            };
            match res {
                Ok(tmp_path) => {
                    set_unlock_busy.set(false);
                    set_unlock_password.set(String::new());
                    set_pending_unlock.set(None);
                    open_path_with_tool(tmp_path, tool);
                }
                Err(_) => {
                    set_unlock_busy.set(false);
                    set_unlock_error.set(Some(i18n.t(
                        "dialog.unlock.wrong",
                        "Incorrect password. Please try again.",
                    )));
                }
            }
        });
    };

    Effect::new(move |_| {
        wasm_bindgen_futures::spawn_local(async move {
            tauri_api::listen_tauri_event_ready("open-file", move |payload| {
                if let Some(path) = payload.as_str() {
                    open_path_with_tool(path.to_string(), None);
                }
            })
            .await;

            if let Ok(files) = tauri_api::get_startup_files().await {
                for f in files {
                    open_path_with_tool(f, None);
                }
            }
        });

        listen_tauri_event("tray-action", move |payload| match payload.as_str() {
            Some("open_pdf") => open_file_dialog.run(()),
            Some("combine_pdfs") => combine_files_cb.run(()),
            Some("images_to_pdf") => images_to_pdf_cb.run(()),
            Some("scan_to_pdf") => scan_to_pdf_cb.run(()),
            _ => {}
        });

        listen_tauri_event("tauri://drag-enter", move |_| set_drag_hover.set(true));
        listen_tauri_event("update-progress", move |payload| {
            if let Ok(prog) = serde_json::from_value::<tauri_api::UpdateProgress>(payload) {
                set_update_progress.try_set(Some(prog));
            }
        });

        if auto_check_updates.get_untracked() {
            wasm_bindgen_futures::spawn_local(async move {
                if let Ok(info) = tauri_api::check_for_updates().await
                    && info.update_available
                {
                    let ver = info.latest_version.clone();
                    set_update_available_badge.try_set(Some(ver.clone()));
                    set_update_info.try_set(Some(info));
                    set_status.try_set(StatusMsg {
                        kind: StatusKind::Ok,
                        text: i18n.tf(
                            "status.update_available",
                            "Paperbat v{version} is available on GitHub Releases.",
                            &[("version", &ver)],
                        ),
                    });
                }
            });
        }

        wasm_bindgen_futures::spawn_local(async move {
            let is_def = tauri_api::check_default_pdf_app().await;
            set_is_default_pdf_app.try_set(is_def);
        });

        listen_tauri_event("tauri://drag-leave", move |_| set_drag_hover.set(false));
        listen_tauri_event("tauri://drag-drop", move |payload| {
            set_drag_hover.set(false);
            if let Some(arr) = payload.get("paths").and_then(|v| v.as_array()) {
                let paths: Vec<String> = arr
                    .iter()
                    .filter_map(|v| v.as_str().map(ToString::to_string))
                    .collect();
                let docs: Vec<String> = paths
                    .iter()
                    .filter(|p| {
                        let lo = p.to_ascii_lowercase();
                        lo.ends_with(".pdf") || lo.ends_with(".docx")
                    })
                    .cloned()
                    .collect();
                let imgs: Vec<String> = paths
                    .iter()
                    .filter(|p| {
                        let lo = p.to_ascii_lowercase();
                        lo.ends_with(".png")
                            || lo.ends_with(".jpg")
                            || lo.ends_with(".jpeg")
                            || lo.ends_with(".webp")
                    })
                    .cloned()
                    .collect();
                for p in docs {
                    open_path_with_tool(p, None);
                }
                if !imgs.is_empty() {
                    wasm_bindgen_futures::spawn_local(async move {
                        if let Ok(tmp) = tauri_api::create_temp_output("dropped_images").await
                            && tauri_api::images_to_pdf(&imgs, &tmp).await.is_ok()
                        {
                            open_path_with_tool(tmp, None);
                        }
                    });
                }
            }
        });
    });

    // Global keyboard shortcuts (Ctrl+K Command Palette, Ctrl+O, Ctrl+S, Ctrl+Z, Ctrl+Y, Ctrl+W, ?)
    Effect::new(move |_| {
        if let Some(win) = web_sys::window() {
            let closure = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(
                move |e: web_sys::KeyboardEvent| {
                    let ctrl = e.ctrl_key() || e.meta_key();
                    let key = e.key();
                    let tag = e
                        .target()
                        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                        .map(|el| el.tag_name())
                        .unwrap_or_default();
                    let in_input = tag == "INPUT" || tag == "TEXTAREA" || tag == "SELECT";

                    if ctrl && key.eq_ignore_ascii_case("k") {
                        e.prevent_default();
                        set_palette_open.update(|v| *v = !*v);
                        set_palette_query.set(String::new());
                        return;
                    }
                    if ctrl && key.eq_ignore_ascii_case("p") {
                        let cur_id = active_tab_id.get_untracked();
                        let is_doc = tabs.with_untracked(|list| list.iter().any(|t| t.id == cur_id));
                        if !is_doc {
                            e.prevent_default();
                            return;
                        }
                    }
                    if key == "Escape" {
                        if browser_guide_open.get_untracked() {
                            set_browser_guide_open.set(false);
                            return;
                        }
                        if update_modal_open.get_untracked() {
                            set_update_modal_open.set(false);
                            return;
                        }
                        if palette_open.get_untracked() {
                            set_palette_open.set(false);
                            return;
                        }
                        if shortcuts_open.get_untracked() {
                            set_shortcuts_open.set(false);
                            return;
                        }
                        if menu_open.get_untracked() {
                            set_menu_open.set(false);
                            return;
                        }
                    }
                    if ctrl && key.eq_ignore_ascii_case("o") {
                        e.prevent_default();
                        open_file_dialog.run(());
                    } else if ctrl && key.eq_ignore_ascii_case("s") {
                        e.prevent_default();
                        if e.shift_key() {
                            save_as_cb.run(());
                        } else {
                            save_cb.run(());
                        }
                    } else if ctrl && !in_input && key.eq_ignore_ascii_case("z") {
                        e.prevent_default();
                        if e.shift_key() {
                            redo_cb.run(());
                        } else {
                            undo_cb.run(());
                        }
                    } else if ctrl && !in_input && key.eq_ignore_ascii_case("y") {
                        e.prevent_default();
                        redo_cb.run(());
                    } else if ctrl && key.eq_ignore_ascii_case("w") {
                        let cur = active_tab_id.get_untracked();
                        if cur != "home" && cur != "spaces" && cur != "all_tools" {
                            e.prevent_default();
                            close_tab(cur);
                        }
                    } else if ctrl && key.eq_ignore_ascii_case("q") {
                        e.prevent_default();
                        wasm_bindgen_futures::spawn_local(async {
                            let _ = tauri_api::quit_app().await;
                        });
                    } else if !in_input && key == "?" {
                        e.prevent_default();
                        set_shortcuts_open.update(|v| *v = !*v);
                    }
                },
            );
            let _ =
                win.add_event_listener_with_callback("keydown", closure.as_ref().unchecked_ref());
            closure.forget();
        }
    });

    let active_tab_signal: Signal<Option<OpenTab>> = Signal::derive(move || {
        let id = active_tab_id.get();
        tabs.get().into_iter().find(|t| t.id == id)
    });

    let last_doc_tab = StoredValue::new(None::<OpenTab>);
    let active_view = Memo::new(move |_| match active_tab_id.get().as_str() {
        "home" => ActiveView::Home,
        "all_tools" => ActiveView::AllTools,
        "spaces" => ActiveView::Spaces,
        id => {
            if tabs.with(|list| list.iter().any(|t| t.id == id)) {
                ActiveView::Doc
            } else {
                ActiveView::Home
            }
        }
    });

    let active_doc_name: Signal<Option<String>> = Signal::derive(move || {
        active_tab_signal
            .get()
            .or_else(|| tabs.get().last().cloned())
            .map(|t| t.meta.file_name)
    });

    let run_update_check = Callback::new(move |_: ()| {
        set_update_modal_open.set(true);
        set_update_checking.set(true);
        set_update_error.set(None);
        set_update_progress.set(None);
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::check_for_updates().await {
                Ok(info) => {
                    if info.update_available {
                        set_update_available_badge.try_set(Some(info.latest_version.clone()));
                    } else {
                        set_update_available_badge.try_set(None);
                    }
                    set_update_info.try_set(Some(info));
                }
                Err(err) => {
                    set_update_error.try_set(Some(err));
                }
            }
            set_update_checking.try_set(false);
        });
    });

    // Lazily render & cache first-page thumbnails for visible Recent Files on the Home screen
    Effect::new(move |_| {
        if active_view.get() != ActiveView::Home {
            return;
        }
        let paths: Vec<String> = recent_files
            .get()
            .into_iter()
            .take(16)
            .map(|r| r.path)
            .collect();
        wasm_bindgen_futures::spawn_local(async move {
            for p in paths {
                if recent_thumbs
                    .try_with_untracked(|m| m.contains_key(&p))
                    .unwrap_or(true)
                {
                    continue;
                }
                if let Ok(rendered) = tauri_api::render_page(&p, 1, 0.28).await {
                    set_recent_thumbs.try_update(|m| {
                        m.insert(p, rendered.data_url);
                    });
                }
            }
        });
    });

    let set_default_app_cb = Callback::new(move |_: ()| {
        wasm_bindgen_futures::spawn_local(async move {
            match tauri_api::set_default_pdf_app().await {
                Ok(code) => {
                    let msg = match code.as_str() {
                        "opened_windows_settings" => i18n.t(
                            "status.default_win_opened",
                            "Opened Windows Default Apps. Select .pdf and choose Paperbat.",
                        ),
                        "set_linux_default" => {
                            set_is_default_pdf_app.try_set(true);
                            i18n.t(
                                "status.default_linux_set",
                                "Set Paperbat as your default PDF app.",
                            )
                        }
                        _ => i18n.t(
                            "status.default_macos_guide",
                            "In Finder, right-click any PDF -> Get Info -> Open with Paperbat -> Change All.",
                        ),
                    };
                    set_status.try_set(StatusMsg {
                        kind: StatusKind::Ok,
                        text: msg,
                    });
                }
                Err(err) => {
                    set_status.try_set(StatusMsg {
                        kind: StatusKind::Err,
                        text: err,
                    });
                }
            }
        });
    });

    let open_browser_guide_cb = Callback::new(move |_: ()| {
        set_browser_guide_open.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            let is_def = tauri_api::check_default_pdf_app().await;
            set_is_default_pdf_app.try_set(is_def);
        });
    });

    let run_command = move |cmd: &str| {
        set_palette_open.set(false);
        match cmd {
            "open" => open_file_dialog.run(()),
            "sample" => create_sample_cb.run(()),
            "all_tools" => set_active_tab_id.set("all_tools".to_string()),
            "spaces" => set_active_tab_id.set("spaces".to_string()),
            "home" => set_active_tab_id.set("home".to_string()),
            "combine" => combine_files_cb.run(()),
            "images_to_pdf" => images_to_pdf_cb.run(()),
            "scan_to_pdf" => scan_to_pdf_cb.run(()),
            "create_template" => set_active_tab_id.set("home".to_string()),
            "default_app" => set_default_app_cb.run(()),
            "load_lang" => {
                if let Some(el) = locale_input_ref.get_untracked() {
                    el.set_value("");
                    el.click();
                }
            }
            "check_updates" => run_update_check.run(()),
            "theme" => set_theme.update(|t| {
                *t = if t == "dark" {
                    "light".to_string()
                } else {
                    "dark".to_string()
                }
            }),
            "shortcuts" => set_shortcuts_open.set(true),
            tool => {
                let target_tab = last_doc_tab
                    .get_value()
                    .filter(|lt| tabs.with_untracked(|l| l.iter().any(|t| t.id == lt.id)))
                    .or_else(|| tabs.with_untracked(|l| l.last().cloned()));
                if let Some(tab) = target_tab {
                    let id = tab.id.clone();
                    let tool_s = tool.to_string();
                    set_tabs.update(|list| {
                        if let Some(t) = list.iter_mut().find(|x| x.id == id) {
                            t.initial_tool = Some(tool_s);
                            t.initial_tool_seq = t.initial_tool_seq.wrapping_add(1);
                        }
                    });
                    set_active_tab_id.set(id);
                } else {
                    quick_action_cb.run(tool.to_string());
                }
            }
        }
    };

    let select_tool_from_dir = Callback::new(move |tool_id: String| {
        run_command(&tool_id);
    });

    view! {
        <div class="app-shell">
            // Top Chrome Bar (Acrobat-style multi-tab navigation)
            <header class="chrome-bar">
                <div class="chrome-left">
                    <div style="position:relative">
                        <button
                            type="button"
                            class="chrome-btn"
                            on:click=move |_| set_menu_open.update(|v| *v = !*v)
                        >
                            {svg_icon(IC_MENU, 15, "currentColor")}
                            <span>{move || i18n.t("nav.menu", "Menu")}</span>
                        </button>
                        <Show when=move || menu_open.get()>
                            <div class="dropdown-menu">
                                <button type="button" on:click=move |_| { set_menu_open.set(false); open_file_dialog.run(()); }>
                                    {move || i18n.t("menu.open_pdf", "Open PDF… (Ctrl+O)")}
                                </button>
                                <button type="button" on:click=move |_| { set_menu_open.set(false); create_sample_cb.run(()); }>
                                    {move || i18n.t("menu.new_sample", "New Sample PDF")}
                                </button>
                                <button type="button" on:click=move |_| { set_menu_open.set(false); scan_to_pdf_cb.run(()); }>
                                    {move || i18n.t("menu.scan_to_pdf", "Create from Scan...")}
                                </button>
                                <button type="button" on:click=move |_| { set_menu_open.set(false); combine_files_cb.run(()); }>
                                    {move || i18n.t("menu.combine_pdfs", "Combine PDFs…")}
                                </button>
                                <button type="button" on:click=move |_| { set_menu_open.set(false); set_palette_open.set(true); }>
                                    {move || i18n.t("menu.command_palette", "Command Palette (Ctrl+K)")}
                                </button>
                                <button type="button" on:click=move |_| { set_menu_open.set(false); set_shortcuts_open.set(true); }>
                                    {move || i18n.t("menu.shortcuts", "Keyboard Shortcuts (?)")}
                                </button>
                                <button type="button" on:click=move |_| { set_menu_open.set(false); set_translation_settings_open.set(true); }>
                                    {move || i18n.t("menu.settings", "Settings")}
                                </button>
                                <button type="button" on:click=move |_| {
                                    set_menu_open.set(false);
                                    if let Some(el) = locale_input_ref.get_untracked() {
                                        el.set_value("");
                                        el.click();
                                    }
                                }>
                                    {move || i18n.t("lang.load_file", "Load language file (.json)…")}
                                </button>
                                <button type="button" on:click=move |_| {
                                    set_menu_open.set(false);
                                    run_update_check.run(());
                                }>
                                    {move || i18n.t("menu.check_updates", "Check for Updates...")}
                                </button>
                                <button type="button" on:click=move |_| {
                                    set_menu_open.set(false);
                                    set_default_app_cb.run(());
                                }>
                                    {move || i18n.t("menu.default_app", "Set as Default PDF App")}
                                </button>
                                <div class="dropdown-divider" />
                                <button type="button" style="color:var(--danger)" on:click=move |_| {
                                    set_menu_open.set(false);
                                    wasm_bindgen_futures::spawn_local(async { let _ = tauri_api::quit_app().await; });
                                }>
                                    {move || i18n.t("menu.quit", "Quit Paperbat")}
                                </button>
                            </div>
                        </Show>
                    </div>

                    <button
                        type="button"
                        class=move || if active_tab_id.get() == "home" { "chrome-btn active" } else { "chrome-btn" }
                        title=move || i18n.t("nav.home", "Home")
                        on:click=move |_| set_active_tab_id.set("home".to_string())
                    >
                        {svg_icon(IC_HOME, 15, "currentColor")}
                    </button>

                    <button
                        type="button"
                        class=move || if active_tab_id.get() == "all_tools" { "chrome-btn active" } else { "chrome-btn" }
                        on:click=move |_| set_active_tab_id.set("all_tools".to_string())
                    >
                        {svg_icon(IC_GRID, 15, "currentColor")}
                        <span>{move || i18n.t("nav.all_tools", "All tools")}</span>
                    </button>

                    <div class="doc-tabs">
                        <For
                            each=move || tabs.get()
                            key=|t| t.id.clone()
                            children=move |tab| {
                                let tid = tab.id.clone();
                                let tid_click = tab.id.clone();
                                let tid_close = tab.id.clone();
                                let fname = tab.meta.file_name.clone();
                                let dirty = tab.dirty;
                                view! {
                                    <div
                                        class=move || if active_tab_id.get() == tid { "doc-tab active" } else { "doc-tab" }
                                        on:click=move |_| set_active_tab_id.set(tid_click.clone())
                                    >
                                        {svg_icon(IC_STAR, 12, "#f59e0b")}
                                        <span class="doc-tab-name">{fname}</span>
                                        {dirty.then(|| view! { <span title=move || i18n.t("tab.unsaved", "Unsaved edits") style="color:#f59e0b;font-weight:700">"●"</span> })}
                                        <button
                                            type="button"
                                            class="doc-tab-close"
                                            title=move || i18n.t("tab.close", "Close tab (Ctrl+W)")
                                            on:click=move |ev| {
                                                ev.stop_propagation();
                                                close_tab(tid_close.clone());
                                            }
                                        >
                                            {svg_icon(IC_X, 12, "currentColor")}
                                        </button>
                                    </div>
                                }
                            }
                        />
                    </div>

                    <button
                        type="button"
                        class=move || if active_tab_id.get() == "spaces" { "chrome-btn spaces-pill active" } else { "chrome-btn spaces-pill" }
                        on:click=move |_| set_active_tab_id.set("spaces".to_string())
                    >
                        {svg_icon(IC_LAYERS, 14, "#f472b6")}
                        <span>{move || i18n.t("nav.spaces", "Work across files")}</span>
                    </button>

                    <button
                        type="button"
                        class="chrome-btn chrome-btn-outline"
                        on:click=move |_| create_sample_cb.run(())
                    >
                        {svg_icon(IC_PLUS, 14, "currentColor")}
                        <span>{move || i18n.t("nav.create", "Create")}</span>
                    </button>
                </div>

                <div class="chrome-right">
                    <button
                        type="button"
                        class="chrome-btn chrome-btn-outline"
                        title=move || i18n.t("menu.command_palette", "Command Palette (Ctrl+K)")
                        on:click=move |_| {
                            set_palette_query.set(String::new());
                            set_palette_open.set(true);
                        }
                    >
                        {svg_icon(IC_SEARCH, 13, "currentColor")}
                        <span style="font-size:11.5px;opacity:0.85">{move || i18n.t("nav.search", "Search")}</span>
                        <kbd>"Ctrl+K"</kbd>
                    </button>

                    <input
                        type="file"
                        accept=".json,application/json"
                        node_ref=locale_input_ref
                        style="display:none"
                        on:change=move |ev| {
                            let input = event_target::<web_sys::HtmlInputElement>(&ev);
                            let Some(files) = input.files() else { return; };
                            let Some(file) = files.get(0) else { return; };
                            let Ok(reader) = web_sys::FileReader::new() else { return; };
                            let reader_clone = reader.clone();
                            let onload = Closure::once(move |_: JsValue| {
                                let text = reader_clone
                                    .result()
                                    .ok()
                                    .and_then(|v| v.as_string())
                                    .unwrap_or_default();
                                match i18n.import_custom_json(&text) {
                                    Ok(name) => set_status.set(StatusMsg {
                                        kind: StatusKind::Ok,
                                        text: i18n.tf("lang.loaded", "Loaded language pack: {name}", &[("name", &name)]),
                                    }),
                                    Err(err) => set_status.set(StatusMsg {
                                        kind: StatusKind::Err,
                                        text: err,
                                    }),
                                }
                            });
                            reader.set_onload(Some(onload.as_ref().unchecked_ref()));
                            onload.forget();
                            let _ = reader.read_as_text(&file);
                        }
                    />

                    <select
                        aria-label=move || i18n.t("lang.label", "Language")
                        title=move || i18n.current_label()
                        class="lang-select"
                        on:change=move |ev| {
                            let sel = event_target::<web_sys::HtmlSelectElement>(&ev);
                            let val = sel.value();
                            if val == "__load__" {
                                sel.set_value(&i18n.code.get_untracked());
                                if let Some(el) = locale_input_ref.get_untracked() {
                                    el.set_value("");
                                    el.click();
                                }
                            } else {
                                i18n.set_locale(val);
                            }
                        }
                    >
                        {move || {
                            let cur = i18n.code.get();
                            let list = i18n.locales.get();
                            let load_label = i18n.t("lang.load_file", "Load language file (.json)…");
                            view! {
                                <>
                                    {list.into_iter().map(|m| {
                                        let code = m.code.clone();
                                        let display = if m.code == CUSTOM_CODE {
                                            format!("★ {}", m.native)
                                        } else {
                                            format!("{} · {}", m.code.to_ascii_uppercase(), m.native)
                                        };
                                        let title = m.name.clone();
                                        let is_sel = cur == code;
                                        view! {
                                            <option value=code title=title selected=is_sel>
                                                {display}
                                            </option>
                                        }
                                    }).collect_view()}
                                    <option value="__load__">{load_label}</option>
                                </>
                            }
                        }}
                    </select>

                    <button
                        type="button"
                        class="rail-btn"
                        title=move || i18n.t("menu.shortcuts", "Keyboard Shortcuts (?)")
                        on:click=move |_| set_shortcuts_open.set(true)
                    >
                        {svg_icon(IC_KEYBOARD, 15, "currentColor")}
                    </button>

                    <button
                        type="button"
                        class="rail-btn"
                        title=move || i18n.t("nav.toggle_theme", "Toggle Dark / Light theme")
                        on:click=move |_| set_theme.update(|t| {
                            *t = if t == "dark" { "light".to_string() } else { "dark".to_string() };
                        })
                    >
                        {move || if theme.get() == "dark" {
                            svg_icon(IC_SUN, 15, "currentColor")
                        } else {
                            svg_icon(IC_MOON, 15, "currentColor")
                        }}
                    </button>
                </div>
            </header>

            // Crash Recovery Banner (if a prior unsaved session exists)
            <Show when=move || !recoverable_session.get().is_empty() && tabs.get().is_empty()>
                <div style="display:flex;align-items:center;justify-content:space-between;padding:8px 16px;background:rgba(59,130,246,0.14);border-bottom:1px solid rgba(59,130,246,0.35);font-size:13px">
                    <span>
                        {move || i18n.tf(
                            "recovery.message",
                            "Recovered previous session ({count} document tab(s)). Would you like to restore?",
                            &[("count", &recoverable_session.get().len().to_string())],
                        )}
                    </span>
                    <div style="display:flex;gap:8px">
                        <button
                            type="button"
                            class="btn btn-primary"
                            on:click=move |_| {
                                let saved = recoverable_session.get_untracked();
                                set_recoverable_session.set(Vec::new());
                                for item in saved {
                                    open_path_with_tool(item.working_path, None);
                                }
                            }
                        >
                            {move || i18n.t("recovery.restore", "Restore Session")}
                        </button>
                        <button
                            type="button"
                            class="btn"
                            on:click=move |_| {
                                set_recoverable_session.set(Vec::new());
                                storage_remove(SESSION_STORAGE_KEY);
                            }
                        >
                            {move || i18n.t("recovery.dismiss", "Dismiss")}
                        </button>
                    </div>
                </div>
            </Show>

            // Main Active View (direct flex child matching styles.css)
            <div class="app-main-stage" style="flex:1;min-height:0;display:flex;flex-direction:column;overflow:hidden">
                {move || match active_view.get() {
                    ActiveView::Home => view! {
                        <HomeView
                            recent_files=recent_files
                            recent_thumbs=recent_thumbs
                            is_default_pdf_app=is_default_pdf_app
                            on_open_file=open_file_dialog
                            on_open_path=open_path_cb
                            on_open_spaces=Callback::new(move |_| set_active_tab_id.set("spaces".to_string()))
                            on_open_all_tools=Callback::new(move |_| set_active_tab_id.set("all_tools".to_string()))
                            on_toggle_star=toggle_star_cb
                            on_combine_files=combine_files_cb
                            on_images_to_pdf=images_to_pdf_cb
                            on_scan_to_pdf=scan_to_pdf_cb
                            on_create_sample=create_sample_cb
                            on_create_template=create_template_cb
                            on_quick_action=quick_action_cb
                            on_set_default_app=set_default_app_cb
                            on_open_browser_guide=open_browser_guide_cb
                        />
                    }.into_any(),
                    ActiveView::AllTools => view! {
                        <AllToolsView
                            active_doc_name=active_doc_name
                            on_select_tool=select_tool_from_dir
                            on_back=Callback::new(move |_| set_active_tab_id.set("home".to_string()))
                        />
                    }.into_any(),
                    ActiveView::Spaces => view! {
                        <PdfSpacesView
                            on_open_pdf=open_path_cb
                            on_status=set_status_msg
                        />
                    }.into_any(),
                    ActiveView::Doc => {
                        let initial = active_tab_signal
                            .get_untracked()
                            .or_else(|| last_doc_tab.get_value())
                            .or_else(|| tabs.with_untracked(|l| l.last().cloned()));
                        let Some(seed) = initial else {
                            return view! { <div /> }.into_any();
                        };
                        last_doc_tab.set_value(Some(seed.clone()));
                        let tab_sig = Signal::derive(move || {
                            if let Some(t) = active_tab_signal.get() {
                                last_doc_tab.set_value(Some(t.clone()));
                                t
                            } else {
                                last_doc_tab.get_value().unwrap_or_else(|| seed.clone())
                            }
                        });
                        view! {
                            <DocumentStudio
                                tab=tab_sig
                                on_apply_edit=apply_edit_cb
                                on_undo=undo_cb
                                on_redo=redo_cb
                                on_save=save_cb
                                on_save_as=save_as_cb
                                on_open_path=open_path_cb
                                on_status=set_status_msg
                            />
                        }.into_any()
                    }
                }}
            </div>

            // Bottom Status Bar
            <footer class="status-bar">
                <span class=move || match status.get().kind {
                    StatusKind::Ok => "status-ok",
                    StatusKind::Err => "status-err",
                    StatusKind::Idle => "",
                }>
                    {move || {
                        let s = status.get().text;
                        if s == "__READY__" {
                            i18n.t("status.ready", "Ready")
                        } else {
                            s
                        }
                    }}
                </span>
                <span>
                    <button
                        type="button"
                        style="background:none;border:none;color:inherit;font:inherit;cursor:pointer;padding:0;text-decoration:underline;text-decoration-color:transparent"
                        on:click=move |_| run_update_check.run(())
                        title=move || i18n.t("menu.check_updates", "Check for Updates...")
                    >
                        {move || {
                            if let Some(ver) = update_available_badge.get() {
                                i18n.tf(
                                    "footer.version_update",
                                    "Paperbat {current} (v{latest} available)",
                                    &[("current", env!("CARGO_PKG_VERSION")), ("latest", &ver)],
                                )
                            } else {
                                format!("Paperbat {}", env!("CARGO_PKG_VERSION"))
                            }
                        }}
                    </button>
                    " · "
                    <kbd>"Ctrl+K"</kbd>" "{move || i18n.t("status.palette", "Command Palette")}" · "
                    <kbd>"?"</kbd>" "{move || i18n.t("status.shortcuts", "Shortcuts")}
                </span>
            </footer>

            // Native OS Drag-and-Drop Overlay
            <Show when=move || drag_hover.get()>
                <div class="dropzone-overlay">
                    <div class="dropzone-card">
                        {svg_icon(IC_UPLOAD, 42, "#e5484d")}
                        <h3>{move || i18n.t("drop.title", "Drop PDFs, Word (.docx), or Images Anywhere")}</h3>
                        <p>{move || i18n.t("drop.subtitle", "PDF and Word documents open in a new tab · PNG, JPEG, and WebP convert to PDF")}</p>
                    </div>
                </div>
            </Show>

            // Ctrl+K Command Palette Modal
            <Show when=move || palette_open.get()>
                <div class="modal-backdrop" on:click=move |_| set_palette_open.set(false)>
                    <div class="modal" style="max-width:580px;width:92%" on:click=move |e| e.stop_propagation()>
                        <div style="display:flex;align-items:center;gap:10px;padding-bottom:12px;border-bottom:1px solid var(--border)">
                            {svg_icon(IC_SEARCH, 16, "#94a3b8")}
                            <input
                                type="text"
                                autofocus=true
                                placeholder=move || i18n.t("palette.placeholder", "Type a command or tool (e.g. export, preflight, organize, dark)...")
                                prop:value=move || palette_query.get()
                                on:input=move |ev| set_palette_query.set(event_target_value(&ev))
                                style="flex:1;background:transparent;border:none;outline:none;color:var(--text);font-size:15px"
                            />
                            <kbd>"Esc"</kbd>
                        </div>
                        <div style="max-height:360px;overflow-y:auto;margin-top:8px;display:flex;flex-direction:column;gap:4px">
                            {move || {
                                let q = palette_query.get().to_ascii_lowercase();
                                PALETTE_ITEMS
                                    .iter()
                                    .filter_map(|item| {
                                        let title = i18n.t(item.title_key, item.title);
                                        let subtitle = i18n.t(item.sub_key, item.subtitle);
                                        let badge = i18n.t(item.badge_key, item.badge);
                                        let matched = q.is_empty()
                                            || title.to_ascii_lowercase().contains(&q)
                                            || subtitle.to_ascii_lowercase().contains(&q)
                                            || badge.to_ascii_lowercase().contains(&q)
                                            || item.title.to_ascii_lowercase().contains(&q)
                                            || item.subtitle.to_ascii_lowercase().contains(&q);
                                        matched.then_some((item.id, title, subtitle, badge))
                                    })
                                    .map(|(id, title, subtitle, badge)| {
                                        view! {
                                            <button
                                                type="button"
                                                class="tool-row"
                                                style="display:flex;justify-content:space-between;align-items:center;padding:10px 12px;border-radius:8px"
                                                on:click=move |_| run_command(id)
                                            >
                                                <div style="text-align:left">
                                                    <div style="font-weight:600;font-size:13px">{title}</div>
                                                    <div style="font-size:11px;color:var(--text-muted)">{subtitle}</div>
                                                </div>
                                                <span style="font-size:11px;padding:2px 8px;border-radius:999px;background:var(--bg-card);border:1px solid var(--border);color:var(--text-muted)">
                                                    {badge}
                                                </span>
                                            </button>
                                        }
                                    })
                                    .collect_view()
                            }}
                        </div>
                    </div>
                </div>
            </Show>

            // Keyboard Shortcuts Cheat Sheet Modal
            <Show when=move || shortcuts_open.get()>
                <div class="modal-backdrop" on:click=move |_| set_shortcuts_open.set(false)>
                    <div class="modal" style="max-width:540px;width:92%" on:click=move |e| e.stop_propagation()>
                        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:14px">
                            <h3 style="margin:0">{move || i18n.t("shortcuts.title", "Keyboard Shortcuts")}</h3>
                            <button type="button" class="mini-btn" on:click=move |_| set_shortcuts_open.set(false)>
                                {svg_icon(IC_X, 15, "currentColor")}
                            </button>
                        </div>
                        <div style="display:grid;grid-template-columns:1fr 1fr;gap:8px 18px;font-size:13px">
                            <div><kbd>"Ctrl+K"</kbd>" "{move || i18n.t("shortcuts.palette", "Command Palette")}</div>
                            <div><kbd>"Ctrl+O"</kbd>" "{move || i18n.t("shortcuts.open", "Open PDF")}</div>
                            <div><kbd>"Ctrl+S"</kbd>" / "<kbd>"Ctrl+Shift+S"</kbd>" "{move || i18n.t("shortcuts.save", "Save / As")}</div>
                            <div><kbd>"Ctrl+Z"</kbd>" / "<kbd>"Ctrl+Y"</kbd>" "{move || i18n.t("shortcuts.undo_redo", "Undo / Redo")}</div>
                            <div><kbd>"Ctrl+F"</kbd>" "{move || i18n.t("shortcuts.find", "Find in PDF")}</div>
                            <div><kbd>"Ctrl+D"</kbd>" "{move || i18n.t("shortcuts.properties", "Edit Properties")}</div>
                            <div><kbd>"Ctrl+P"</kbd>" "{move || i18n.t("shortcuts.print", "Print PDF")}</div>
                            <div><kbd>"F11"</kbd>" / "<kbd>"Ctrl+L"</kbd>" "{move || i18n.t("shortcuts.present", "Presentation Mode")}</div>
                            <div><kbd>"Ctrl+0"</kbd>" / "<kbd>"1"</kbd>" / "<kbd>"2"</kbd>" "{move || i18n.t("shortcuts.fit", "Fit / 100% / Width")}</div>
                            <div><kbd>"Pinch"</kbd>" / "<kbd>"Ctrl+Wheel"</kbd>" "{move || i18n.t("shortcuts.zoom", "Smooth Zoom")}</div>
                            <div><kbd>"↑ ↓ ← →"</kbd>" / "<kbd>"Space"</kbd>" "{move || i18n.t("shortcuts.scroll", "Scroll & Slides")}</div>
                            <div><kbd>"Ctrl+Shift+±"</kbd>" "{move || i18n.t("shortcuts.rotate", "Rotate CW / CCW")}</div>
                            <div><kbd>"V"</kbd>" / "<kbd>"H"</kbd>" / "<kbd>"E"</kbd>" "{move || i18n.t("shortcuts.modes", "Select / Hand / Edit")}</div>
                            <div><kbd>"T"</kbd>" / "<kbd>"U"</kbd>" / "<kbd>"S"</kbd>" / "<kbd>"D"</kbd>" "{move || i18n.t("shortcuts.annotate", "Annotate")}</div>
                            <div><kbd>"F4"</kbd>" / "<kbd>"F8"</kbd>" "{move || i18n.t("shortcuts.sidebars", "Toggle Sidebars")}</div>
                            <div><kbd>"Ctrl+W"</kbd>" / "<kbd>"?"</kbd>" "{move || i18n.t("shortcuts.close_help", "Close Tab / Help")}</div>
                        </div>
                    </div>
                </div>
            </Show>

            // Unsaved Tab Close Confirmation Modal
            <Show when=move || pending_close_tab.with(Option::is_some)>
                <div class="modal-backdrop" on:click=move |_| set_pending_close_tab.set(None)>
                    <div class="modal" style="max-width:440px;width:92%" on:click=move |e| e.stop_propagation()>
                        <div class="modal-header">
                            <h3>{move || i18n.t("dialog.unsaved.title", "Unsaved Changes")}</h3>
                            <button type="button" class="mini-btn" on:click=move |_| set_pending_close_tab.set(None)>
                                {svg_icon(IC_X, 15, "currentColor")}
                            </button>
                        </div>
                        <p style="font-size:13px;color:var(--text-muted);line-height:1.45">
                            {move || i18n.t("dialog.unsaved.body", "This document has unsaved edits. Save before closing?")}
                        </p>
                        <div class="modal-actions">
                            <button type="button" class="btn" on:click=move |_| set_pending_close_tab.set(None)>
                                {move || i18n.t("common.cancel", "Cancel")}
                            </button>
                            <button
                                type="button"
                                class="btn btn-danger"
                                on:click=move |_| {
                                    if let Some(id) = pending_close_tab.get_untracked() {
                                        set_pending_close_tab.set(None);
                                        force_close_tab(id);
                                    }
                                }
                            >
                                {move || i18n.t("dialog.unsaved.discard", "Discard Changes")}
                            </button>
                            <button
                                type="button"
                                class="btn btn-primary"
                                on:click=move |_| {
                                    if let Some(id) = pending_close_tab.get_untracked() {
                                        save_and_close_tab(id);
                                    }
                                }
                            >
                                {move || i18n.t("dialog.unsaved.save_close", "Save & Close")}
                            </button>
                        </div>
                    </div>
                </div>
            </Show>

            // Encrypted PDF Password Prompt Modal
            <Show when=move || pending_unlock.with(Option::is_some)>
                <div class="modal-backdrop" on:click=move |_| set_pending_unlock.set(None)>
                    <div class="modal" style="max-width:420px;width:92%" on:click=move |e| e.stop_propagation()>
                        <div class="modal-header">
                            <h3>{move || i18n.t("dialog.unlock.title", "Password Required")}</h3>
                            <button type="button" class="mini-btn" on:click=move |_| set_pending_unlock.set(None)>
                                {svg_icon(IC_X, 15, "currentColor")}
                            </button>
                        </div>
                        <p style="font-size:13px;color:var(--text-muted);line-height:1.45">
                            {move || i18n.t("dialog.unlock.body", "This PDF is encrypted. Enter its password to open it.")}
                        </p>
                        <form
                            on:submit=move |ev: leptos::ev::SubmitEvent| {
                                ev.prevent_default();
                                submit_unlock();
                            }
                            style="display:flex;flex-direction:column;gap:10px;margin-top:8px"
                        >
                            <input
                                type="password"
                                class="input"
                                autofocus=true
                                placeholder=move || i18n.t("studio.password_ph", "Enter password…")
                                prop:value=move || unlock_password.get()
                                on:input=move |ev| set_unlock_password.set(event_target_value(&ev))
                            />
                            {move || unlock_error.get().map(|err| view! {
                                <div style="font-size:12px;color:var(--danger)">{err}</div>
                            })}
                            <div class="modal-actions">
                                <button type="button" class="btn" on:click=move |_| set_pending_unlock.set(None)>
                                    {move || i18n.t("common.cancel", "Cancel")}
                                </button>
                                <button
                                    type="submit"
                                    class="btn btn-primary"
                                    disabled=move || unlock_busy.get() || unlock_password.get().is_empty()
                                >
                                    {move || i18n.t("dialog.unlock.open", "Unlock & Open")}
                                </button>
                            </div>
                        </form>
                    </div>
                </div>
            </Show>

            // Opt-in GitHub Releases Updater Modal
            <Show when=move || translation_settings_open.get()>
                <TranslationSettings on_close=Callback::new(move |_| set_translation_settings_open.set(false)) />
            </Show>

            <Show when=move || update_modal_open.get()>
                <div class="modal-backdrop" on:click=move |_| {
                    if !update_installing.get_untracked() {
                        set_update_modal_open.set(false);
                    }
                }>
                    <div class="modal" style="max-width:480px;width:92%" on:click=move |e| e.stop_propagation()>
                        <div class="modal-header">
                            <h3>{move || i18n.t("updates.title", "Check for Updates")}</h3>
                            <button
                                type="button"
                                class="mini-btn"
                                disabled=move || update_installing.get()
                                on:click=move |_| set_update_modal_open.set(false)
                            >
                                {svg_icon(IC_X, 15, "currentColor")}
                            </button>
                        </div>

                        <div style="display:flex;flex-direction:column;gap:10px;font-size:13px">
                            <div>
                                {move || i18n.tf(
                                    "updates.current",
                                    "Installed version: v{version}",
                                    &[("version", env!("CARGO_PKG_VERSION"))],
                                )}
                            </div>

                            {move || if update_checking.get() {
                                view! { <p style="color:var(--text-muted)">{i18n.t("updates.checking", "Checking GitHub Releases...")}</p> }.into_any()
                            } else if let Some(err) = update_error.get() {
                                view! { <p style="color:var(--danger)">{err}</p> }.into_any()
                            } else if let Some(info) = update_info.get() {
                                let url_open = info.release_url.clone();
                                let can_auto = info.can_auto_install;
                                let ver = info.latest_version.clone();
                                let asset_n = info.asset_name.clone();
                                let asset_u = info.asset_url.clone();
                                view! {
                                    <>
                                        {if info.update_available {
                                            view! {
                                                <div style="color:#4ade80;font-weight:600">
                                                    {i18n.tf("updates.available", "Update available: v{version}", &[("version", &info.latest_version)])}
                                                </div>
                                            }.into_any()
                                        } else {
                                            view! {
                                                <div style="color:var(--text-muted)">
                                                    {i18n.t("updates.up_to_date", "You are on the latest release.")}
                                                </div>
                                            }.into_any()
                                        }}

                                        {(!info.release_notes.trim().is_empty()).then(|| view! {
                                            <pre style="max-height:150px;overflow:auto;padding:8px;border-radius:6px;background:var(--bg-input);border:1px solid var(--border);font-size:11.5px;white-space:pre-wrap">
                                                {info.release_notes}
                                            </pre>
                                        })}

                                        {move || update_progress.get().map(|p| {
                                            let pct = p.total.filter(|&t| t > 0).map(|t| ((p.downloaded as f64 / t as f64) * 100.0).min(100.0)).unwrap_or(0.0);
                                            let label = match p.stage.as_str() {
                                                "verifying_manifest" => i18n.t("updates.verifying", "Fetching SHA256SUMS.txt..."),
                                                "verified" => i18n.t("updates.verified", "Checksum verified. Starting update..."),
                                                _ => format!("{} / {}", format_bytes(p.downloaded), p.total.map(format_bytes).unwrap_or_else(|| "?".to_string())),
                                            };
                                            view! {
                                                <div style="display:flex;flex-direction:column;gap:4px">
                                                    <div style="height:6px;border-radius:99px;background:var(--bg-input);overflow:hidden">
                                                        <div style=format!("height:100%;width:{pct:.1}%;background:var(--blue)") />
                                                    </div>
                                                    <span style="font-size:11px;color:var(--text-muted)">{label}</span>
                                                </div>
                                            }
                                        })}

                                        <div class="modal-actions" style="flex-wrap:wrap">
                                            <button
                                                type="button"
                                                class="btn"
                                                on:click=move |_| {
                                                    let u = url_open.clone();
                                                    wasm_bindgen_futures::spawn_local(async move {
                                                        let _ = tauri_api::open_external_url(&u).await;
                                                    });
                                                }
                                            >
                                                {i18n.t("updates.open_github", "View on GitHub")}
                                            </button>
                                            <button
                                                type="button"
                                                class="btn"
                                                disabled=move || update_installing.get()
                                                on:click=move |_| run_update_check.run(())
                                            >
                                                {i18n.t("updates.recheck", "Check Again")}
                                            </button>
                                            {if can_auto && let (Some(an), Some(au)) = (asset_n, asset_u) {
                                                view! {
                                                    <button
                                                        type="button"
                                                        class="btn btn-primary"
                                                        disabled=move || update_installing.get()
                                                        on:click=move |_| {
                                                            set_update_installing.set(true);
                                                            set_update_error.set(None);
                                                            let v = ver.clone();
                                                            let n = an.clone();
                                                            let u = au.clone();
                                                            wasm_bindgen_futures::spawn_local(async move {
                                                                if let Err(err) = tauri_api::download_and_install_update(&v, &n, &u).await {
                                                                    set_update_error.try_set(Some(err));
                                                                }
                                                                set_update_installing.try_set(false);
                                                            });
                                                        }
                                                    >
                                                        {i18n.t("updates.install", "Download & Install")}
                                                    </button>
                                                }.into_any()
                                            } else {
                                                ().into_any()
                                            }}
                                        </div>
                                    </>
                                }.into_any()
                            } else {
                                ().into_any()
                            }}

                            <label style="display:flex;align-items:center;gap:8px;font-size:12px;color:var(--text-muted);padding-top:6px;border-top:1px solid var(--border-subtle);cursor:pointer">
                                <input
                                    type="checkbox"
                                    prop:checked=move || auto_check_updates.get()
                                    on:change=move |ev| {
                                        let input = event_target::<web_sys::HtmlInputElement>(&ev);
                                        let checked = input.checked();
                                        set_auto_check_updates.set(checked);
                                        storage_set(AUTO_UPDATE_KEY, if checked { "true" } else { "false" });
                                    }
                                />
                                <span>{move || i18n.t("updates.auto_opt_in", "Check GitHub Releases on startup (off by default)")}</span>
                            </label>
                        </div>
                    </div>
                </div>
            </Show>

            // Open PDFs from Chrome, Edge & Firefox Guide Modal
            <Show when=move || browser_guide_open.get()>
                <div class="modal-backdrop" on:click=move |_| set_browser_guide_open.set(false)>
                    <div class="modal" style="max-width:540px;width:92%" on:click=move |e| e.stop_propagation()>
                        <div class="modal-header">
                            <h3>{move || i18n.t("browser_guide.title", "Open Web PDFs in Paperbat")}</h3>
                            <button type="button" class="mini-btn" on:click=move |_| set_browser_guide_open.set(false)>
                                {svg_icon(IC_X, 15, "currentColor")}
                            </button>
                        </div>
                        <div style="display:flex;flex-direction:column;gap:12px;font-size:12.5px;line-height:1.5">
                            <div class="guide-step-card">
                                <div style="display:flex;justify-content:space-between;align-items:center;gap:10px;flex-wrap:wrap">
                                    <strong>{move || i18n.t("browser_guide.step1", "1. Set Paperbat as your default PDF app")}</strong>
                                    <Show when=move || is_default_pdf_app.get()>
                                        <span class="sig-badge ok">{move || i18n.t("home.default_app.active", "Active")}</span>
                                    </Show>
                                </div>
                                <p style="color:var(--text-muted);margin:4px 0 8px">
                                    {move || i18n.t("browser_guide.step1_desc", "Windows 11/10 protects .pdf defaults in System Settings. Click below to jump directly to Paperbat.")}
                                </p>
                                <button type="button" class="btn btn-primary btn-sm" on:click=move |_| set_default_app_cb.run(())>
                                    {move || i18n.t("home.default_app.btn", "Set as Default PDF App")}
                                </button>
                            </div>

                            <div class="guide-step-card">
                                <strong>{move || i18n.t("browser_guide.step2", "2. Hand off PDFs from your browser (zero extension)")}</strong>
                                <div class="guide-browser-row">
                                    <div>
                                        <strong>"Chrome"</strong>
                                        <div style="font-size:11.5px;color:var(--text-muted)">
                                            {move || i18n.t("browser_guide.chrome", "Choose Download PDFs, then enable Always open files of this type.")}
                                        </div>
                                    </div>
                                    <button type="button" class="btn btn-sm" on:click=move |_| {
                                        copy_str_clipboard("chrome://settings/content/pdfDocuments");
                                        set_status.set(StatusMsg { kind: StatusKind::Ok, text: i18n.t("browser_guide.copied", "Copied settings URL") });
                                    }>{move || i18n.t("browser_guide.copy_url", "Copy URL")}</button>
                                </div>
                                <div class="guide-browser-row">
                                    <div>
                                        <strong>"Edge"</strong>
                                        <div style="font-size:11.5px;color:var(--text-muted)">
                                            {move || i18n.t("browser_guide.edge", "Toggle Always download PDF files to open in Paperbat.")}
                                        </div>
                                    </div>
                                    <button type="button" class="btn btn-sm" on:click=move |_| {
                                        copy_str_clipboard("edge://settings/content/pdfDocuments");
                                        set_status.set(StatusMsg { kind: StatusKind::Ok, text: i18n.t("browser_guide.copied", "Copied settings URL") });
                                    }>{move || i18n.t("browser_guide.copy_url", "Copy URL")}</button>
                                </div>
                                <div class="guide-browser-row">
                                    <div>
                                        <strong>"Firefox"</strong>
                                        <div style="font-size:11.5px;color:var(--text-muted)">
                                            {move || i18n.t("browser_guide.firefox", "Under Applications -> PDF, select Use Paperbat.")}
                                        </div>
                                    </div>
                                    <button type="button" class="btn btn-sm" on:click=move |_| {
                                        copy_str_clipboard("about:preferences#general");
                                        set_status.set(StatusMsg { kind: StatusKind::Ok, text: i18n.t("browser_guide.copied", "Copied settings URL") });
                                    }>{move || i18n.t("browser_guide.copy_url", "Copy URL")}</button>
                                </div>
                            </div>
                        </div>
                        <div class="modal-actions">
                            <button type="button" class="btn btn-primary" on:click=move |_| set_browser_guide_open.set(false)>
                                {move || i18n.t("common.close", "Close")}
                            </button>
                        </div>
                    </div>
                </div>
            </Show>
        </div>
    }
}
