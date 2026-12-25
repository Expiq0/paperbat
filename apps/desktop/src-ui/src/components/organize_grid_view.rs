use crate::i18n::use_i18n;
use crate::icons::*;
use crate::types::OrganizeGridItem;
use leptos::prelude::*;
use std::collections::{HashMap, HashSet};

fn normalize_rotation(deg: i32) -> i32 {
    deg.rem_euclid(360)
}

#[component]
pub fn OrganizeGridView(
    pages: ReadSignal<Vec<OrganizeGridItem>>,
    thumbnails: ReadSignal<HashMap<u32, String>>,
    busy: ReadSignal<bool>,
    on_change_pages: Callback<Vec<OrganizeGridItem>>,
    on_insert_blank_after: Callback<u32>,
    on_insert_from_file_after: Callback<u32>,
    on_scan_page_after: Callback<u32>,
    on_extract_selected: Callback<Vec<u32>>,
    on_save: Callback<()>,
    on_close: Callback<()>,
) -> impl IntoView {
    let i18n = use_i18n();
    let (selected_ids, set_selected_ids) = signal::<HashSet<String>>(HashSet::new());
    let (last_clicked_index, set_last_clicked_index) = signal::<Option<usize>>(None);
    let (drag_index, set_drag_index) = signal::<Option<usize>>(None);
    let (drag_over_index, set_drag_over_index) = signal::<Option<usize>>(None);
    let (card_size, set_card_size) = signal::<i32>(195);

    // Prune selection if pages change externally
    Effect::new(move |_| {
        let valid: HashSet<String> = pages.get().into_iter().map(|p| p.id).collect();
        set_selected_ids.update(|prev| {
            prev.retain(|id| valid.contains(id));
        });
    });

    // Escape closes overlay
    let key_handle = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" {
            ev.prevent_default();
            on_close.run(());
        }
    });
    on_cleanup(move || key_handle.remove());

    let selected_count = Signal::derive(move || selected_ids.get().len());

    let can_delete_selected = Signal::derive(move || {
        let sel = selected_count.get();
        let total = pages.get().len();
        sel > 0 && total > sel
    });

    let handle_card_click = move |index: usize, id: String, shift_key: bool| {
        let list = pages.get_untracked();
        if shift_key && let Some(anchor) = last_clicked_index.get_untracked() {
            let start = anchor.min(index);
            let end = anchor.max(index);
            set_selected_ids.update(|set| {
                for item in list.iter().take(end + 1).skip(start) {
                    set.insert(item.id.clone());
                }
            });
        } else {
            set_selected_ids.update(|set| {
                if !set.remove(&id) {
                    set.insert(id);
                }
            });
        }
        set_last_clicked_index.set(Some(index));
    };

    let select_all = move |_| {
        let all: HashSet<String> = pages.get_untracked().into_iter().map(|p| p.id).collect();
        set_selected_ids.set(all);
    };

    let clear_selection = move |_| {
        set_selected_ids.set(HashSet::new());
    };

    let select_parity = move |odd: bool| {
        let next: HashSet<String> = pages
            .get_untracked()
            .into_iter()
            .enumerate()
            .filter_map(|(idx, p)| {
                let page_num_1 = idx + 1;
                let matches = if odd {
                    page_num_1 % 2 == 1
                } else {
                    page_num_1 % 2 == 0
                };
                matches.then_some(p.id)
            })
            .collect();
        set_selected_ids.set(next);
    };

    let move_page = move |from_index: usize, to_index: usize| {
        let mut next = pages.get_untracked();
        if from_index == to_index || from_index >= next.len() || to_index >= next.len() {
            return;
        }
        let moved = next.remove(from_index);
        next.insert(to_index, moved);
        on_change_pages.run(next);
    };

    let rotate_at = move |index: usize, delta: i32| {
        let mut next = pages.get_untracked();
        if let Some(item) = next.get_mut(index) {
            item.rotate_delta = normalize_rotation(item.rotate_delta + delta);
            on_change_pages.run(next);
        }
    };

    let rotate_selected = move |delta: i32| {
        let sel = selected_ids.get_untracked();
        if sel.is_empty() {
            return;
        }
        let next: Vec<OrganizeGridItem> = pages
            .get_untracked()
            .into_iter()
            .map(|mut p| {
                if sel.contains(&p.id) {
                    p.rotate_delta = normalize_rotation(p.rotate_delta + delta);
                }
                p
            })
            .collect();
        on_change_pages.run(next);
    };

    let duplicate_at = move |index: usize| {
        let mut next = pages.get_untracked();
        let Some(item) = next.get(index).cloned() else {
            return;
        };
        let stamp = js_sys::Date::now() as u64;
        let rand_part = (js_sys::Math::random() * 1_000_000.0) as u32;
        let copy = OrganizeGridItem {
            id: format!("{}-dup-{stamp}-{rand_part}", item.id),
            source_page: item.source_page,
            rotate_delta: item.rotate_delta,
        };
        next.insert(index + 1, copy);
        on_change_pages.run(next);
    };

    let duplicate_selected = move |_| {
        let sel = selected_ids.get_untracked();
        if sel.is_empty() {
            return;
        }
        let stamp = js_sys::Date::now() as u64;
        let current = pages.get_untracked();
        let mut next = Vec::with_capacity(current.len() + sel.len());
        for (idx, p) in current.into_iter().enumerate() {
            let should_dup = sel.contains(&p.id);
            let dup = should_dup.then(|| OrganizeGridItem {
                id: format!("{}-dup-{stamp}-{idx}", p.id),
                source_page: p.source_page,
                rotate_delta: p.rotate_delta,
            });
            next.push(p);
            if let Some(copy) = dup {
                next.push(copy);
            }
        }
        on_change_pages.run(next);
    };

    let delete_at = move |index: usize| {
        let mut next = pages.get_untracked();
        if next.len() <= 1 || index >= next.len() {
            return;
        }
        let removed = next.remove(index);
        set_selected_ids.update(|s| {
            s.remove(&removed.id);
        });
        on_change_pages.run(next);
    };

    let delete_selected = move |_| {
        let sel = selected_ids.get_untracked();
        if sel.is_empty() {
            return;
        }
        let remaining: Vec<OrganizeGridItem> = pages
            .get_untracked()
            .into_iter()
            .filter(|p| !sel.contains(&p.id))
            .collect();
        if remaining.is_empty() {
            return;
        }
        set_selected_ids.set(HashSet::new());
        on_change_pages.run(remaining);
    };

    let extract_selected_action = move |_| {
        let sel = selected_ids.get_untracked();
        if sel.is_empty() {
            return;
        }
        let source_pages: Vec<u32> = pages
            .get_untracked()
            .into_iter()
            .filter(|p| sel.contains(&p.id))
            .map(|p| p.source_page)
            .collect();
        if !source_pages.is_empty() {
            on_extract_selected.run(source_pages);
        }
    };

    view! {
        <div
            class="organize-overlay"
            role="dialog"
            aria-modal="true"
            aria-label=move || i18n.t("tools.organize.label", "Organize Pages Grid")
        >
            <header class="organize-topbar">
                <div class="organize-topbar-left">
                    {svg_icon(IC_GRID, 18, "var(--blue)")}
                    <h2>{move || i18n.t("org.title", "Organize Pages")}</h2>
                    <span class="organize-badge">
                        {move || {
                            let len = pages.get().len();
                            i18n.tf("org.page_count", "{count} page(s)", &[("count", &len.to_string())])
                        }}
                    </span>
                    <Show when=move || { selected_count.get() > 0 }>
                        <span class="organize-badge accent">
                            {move || i18n.tf("org.selected_count", "{count} selected", &[("count", &selected_count.get().to_string())])}
                        </span>
                    </Show>
                </div>

                <div style="display:flex;align-items:center;gap:8px">
                    <button
                        type="button"
                        class="btn btn-primary"
                        disabled=move || busy.get()
                        on:click=move |_| on_save.run(())
                    >
                        {svg_icon(IC_SAVE, 14, "currentColor")}
                        <span>{move || i18n.t("org.save", "Save Organized PDF")}</span>
                    </button>
                    <button
                        type="button"
                        class="btn"
                        disabled=move || busy.get()
                        on:click=move |_| on_close.run(())
                        title=move || i18n.t("org.close_title", "Close Organize Pages (Esc)")
                    >
                        {svg_icon(IC_X, 14, "currentColor")}
                        <span>{move || i18n.t("common.close", "Close")}</span>
                    </button>
                </div>
            </header>

            <div class="organize-toolbar">
                <div class="organize-toolbar-group">
                    <button
                        type="button"
                        class="btn btn-sm btn-square"
                        disabled=move || busy.get()
                        on:click=move |ev| {
                            let all_selected = selected_count.get_untracked() == pages.get_untracked().len()
                                && !pages.get_untracked().is_empty();
                            if all_selected {
                                clear_selection(ev);
                            } else {
                                select_all(ev);
                            }
                        }
                    >
                        {move || {
                            let all_selected = selected_count.get() == pages.get().len() && !pages.get().is_empty();
                            if all_selected {
                                view! {
                                    {svg_icon(IC_X, 13, "currentColor")}
                                    <span>{move || i18n.t("org.clear", "Clear")}</span>
                                }.into_any()
                            } else {
                                view! {
                                    {svg_icon(IC_CHECK, 13, "currentColor")}
                                    <span>{move || i18n.t("org.select_all", "Select All")}</span>
                                }.into_any()
                            }
                        }}
                    </button>

                    <button
                        type="button"
                        class="btn btn-sm btn-square"
                        disabled=move || busy.get()
                        on:click=move |_| select_parity(true)
                    >
                        {move || i18n.t("org.odd", "Odd")}
                    </button>
                    <button
                        type="button"
                        class="btn btn-sm btn-square"
                        disabled=move || busy.get()
                        on:click=move |_| select_parity(false)
                    >
                        {move || i18n.t("org.even", "Even")}
                    </button>

                    <div class="organize-divider" />

                    <button
                        type="button"
                        class="btn btn-sm btn-square"
                        disabled=move || busy.get() || selected_count.get() == 0
                        on:click=move |_| rotate_selected(-90)
                        title=move || i18n.t("org.rotate_left_title", "Rotate selected 90° counter-clockwise")
                    >
                        {svg_icon(IC_ROTATE_CCW, 13, "currentColor")}
                        <span>{move || i18n.t("org.rotate_left", "Rotate Left")}</span>
                    </button>
                    <button
                        type="button"
                        class="btn btn-sm btn-square"
                        disabled=move || busy.get() || selected_count.get() == 0
                        on:click=move |_| rotate_selected(90)
                        title=move || i18n.t("org.rotate_right_title", "Rotate selected 90° clockwise")
                    >
                        {svg_icon(IC_ROTATE_CW, 13, "currentColor")}
                        <span>{move || i18n.t("org.rotate_right", "Rotate Right")}</span>
                    </button>
                    <button
                        type="button"
                        class="btn btn-sm btn-square"
                        disabled=move || busy.get() || selected_count.get() == 0
                        on:click=duplicate_selected
                        title=move || i18n.t("org.duplicate_title", "Duplicate selected pages")
                    >
                        {svg_icon(IC_COPY, 13, "currentColor")}
                        <span>{move || i18n.t("org.duplicate", "Duplicate")}</span>
                    </button>
                    <button
                        type="button"
                        class="btn btn-sm btn-square"
                        disabled=move || busy.get() || selected_count.get() == 0
                        on:click=extract_selected_action
                        title=move || i18n.t("org.extract_title", "Extract selected pages to a new PDF")
                    >
                        {svg_icon(IC_EXPORT, 13, "currentColor")}
                        <span>{move || i18n.t("org.extract", "Extract Selected")}</span>
                    </button>
                    <button
                        type="button"
                        class="btn btn-sm btn-square btn-danger"
                        disabled=move || busy.get() || !can_delete_selected.get()
                        on:click=delete_selected
                        title=move || {
                            if selected_count.get() > 0 && !can_delete_selected.get() {
                                i18n.t("org.keep_one", "At least 1 page must remain")
                            } else {
                                i18n.t("org.delete_title", "Delete selected pages")
                            }
                        }
                    >
                        {svg_icon(IC_TRASH, 13, "currentColor")}
                        <span>{move || i18n.t("common.delete", "Delete")}</span>
                    </button>

                    <div class="organize-divider" />

                    <button
                        type="button"
                        class="btn btn-sm btn-square"
                        disabled=move || busy.get()
                        on:click=move |_| {
                            let len = pages.get_untracked().len() as u32;
                            on_insert_blank_after.run(len);
                        }
                        title=move || i18n.t("org.add_blank_title", "Append a blank page at the end")
                    >
                        {svg_icon(IC_PLUS, 13, "currentColor")}
                        <span>{move || i18n.t("org.add_blank", "Add Blank Page")}</span>
                    </button>
                    <button
                        type="button"
                        class="btn btn-sm btn-square"
                        disabled=move || busy.get()
                        on:click=move |_| {
                            let list = pages.get_untracked();
                            let sel = selected_ids.get_untracked();
                            let target_after = list
                                .iter()
                                .enumerate()
                                .filter(|(_, p)| sel.contains(&p.id))
                                .map(|(idx, _)| (idx + 1) as u32)
                                .next_back()
                                .unwrap_or(list.len() as u32);
                            on_insert_from_file_after.run(target_after);
                        }
                        title=move || i18n.t("org.insert_file_title", "Insert pages from PDF, Word (.docx), or image")
                    >
                        {svg_icon(IC_FILE_PLUS, 13, "currentColor")}
                        <span>{move || i18n.t("org.insert_file", "Insert from File")}</span>
                    </button>
                    <button
                        type="button"
                        class="btn btn-sm btn-square"
                        disabled=move || busy.get()
                        on:click=move |_| {
                            let list = pages.get_untracked();
                            let sel = selected_ids.get_untracked();
                            let target_after = list
                                .iter()
                                .enumerate()
                                .filter(|(_, p)| sel.contains(&p.id))
                                .map(|(idx, _)| (idx + 1) as u32)
                                .next_back()
                                .unwrap_or(list.len() as u32);
                            on_scan_page_after.run(target_after);
                        }
                        title=move || i18n.t("org.scan_page_title", "Scan a page directly into this PDF")
                    >
                        {svg_icon(IC_SCANNER, 13, "currentColor")}
                        <span>{move || i18n.t("org.scan_page", "Scan Page")}</span>
                    </button>
                </div>

                <div class="organize-toolbar-group" style="font-size:12px;color:var(--text-muted)">
                    <span>{move || i18n.t("org.drag_hint", "Drag cards to reorder · Shift+Click to multi-select")}</span>
                    <div class="organize-divider" />
                    <label
                        for="org-thumb-size"
                        style="display:inline-flex;align-items:center;gap:6px;cursor:pointer"
                    >
                        <span>{move || i18n.t("org.zoom", "Zoom")}</span>
                        <input
                            id="org-thumb-size"
                            type="range"
                            class="sig-slider"
                            min="140"
                            max="280"
                            step="10"
                            prop:value=move || card_size.get().to_string()
                            on:input=move |ev| {
                                if let Ok(v) = event_target_value(&ev).parse::<i32>() {
                                    set_card_size.set(v);
                                }
                            }
                        />
                    </label>
                </div>
            </div>

            <div class="organize-scroll">
                <div
                    class="organize-grid"
                    style=move || format!("--org-card-min:{}px", card_size.get())
                >
                    {move || {
                        let list = pages.get();
                        let total_len = list.len();
                        let sel_set = selected_ids.get();
                        let thumbs = thumbnails.get();
                        let cur_drag = drag_index.get();
                        let cur_drag_over = drag_over_index.get();

                        list.into_iter()
                            .enumerate()
                            .map(|(index, item)| {
                                let is_selected = sel_set.contains(&item.id);
                                let is_dragging = cur_drag == Some(index);
                                let is_drag_over = cur_drag_over == Some(index) && cur_drag != Some(index);
                                let thumb = thumbs.get(&item.source_page).cloned();
                                let rot = normalize_rotation(item.rotate_delta);
                                let item_id_click = item.id.clone();

                                let mut card_class = String::from("organize-card");
                                if is_selected {
                                    card_class.push_str(" selected");
                                }
                                if is_dragging {
                                    card_class.push_str(" dragging");
                                }
                                if is_drag_over {
                                    card_class.push_str(" drag-over");
                                }

                                let page_num = index + 1;
                                let source_page = item.source_page;

                                view! {
                                    <div class="organize-slot">
                                        <div
                                            draggable="true"
                                            class=card_class
                                            on:dragstart=move |_| {
                                                set_drag_index.set(Some(index));
                                            }
                                            on:dragover=move |ev| {
                                                ev.prevent_default();
                                                if drag_over_index.get_untracked() != Some(index) {
                                                    set_drag_over_index.set(Some(index));
                                                }
                                            }
                                            on:drop=move |ev| {
                                                ev.prevent_default();
                                                let src = drag_index.get_untracked();
                                                set_drag_index.set(None);
                                                set_drag_over_index.set(None);
                                                if let Some(source_idx) = src
                                                    && source_idx != index
                                                {
                                                    move_page(source_idx, index);
                                                }
                                            }
                                            on:dragend=move |_| {
                                                set_drag_index.set(None);
                                                set_drag_over_index.set(None);
                                            }
                                            on:click=move |ev| {
                                                handle_card_click(index, item_id_click.clone(), ev.shift_key());
                                            }
                                        >
                                            <div class="organize-thumb-wrap">
                                                <span class="organize-check" aria-hidden="true">
                                                    {svg_icon(IC_CHECK, 13, "currentColor")}
                                                </span>

                                                {(rot != 0).then(|| view! {
                                                    <span class="organize-rotate-pill">{format!("{rot}°")}</span>
                                                })}

                                                {match thumb {
                                                    Some(src) => {
                                                        let img_style = if rot != 0 {
                                                            format!("transform:rotate({rot}deg)")
                                                        } else {
                                                            String::new()
                                                        };
                                                        view! {
                                                            <img
                                                                src=src
                                                                alt=i18n.tf("common.page_n_label", "Page {page}", &[("page", &page_num.to_string())])
                                                                style=img_style
                                                            />
                                                        }
                                                        .into_any()
                                                    }
                                                    None => view! {
                                                        <div class="organize-thumb-placeholder">
                                                            {svg_icon(IC_FILE, 26, "currentColor")}
                                                            <span>{move || i18n.tf("common.page_n_label", "Page {page}", &[("page", &source_page.to_string())])}</span>
                                                        </div>
                                                    }
                                                    .into_any(),
                                                }}
                                            </div>

                                            <div
                                                class="organize-card-actions"
                                                on:click=move |ev| ev.stop_propagation()
                                            >
                                                <button
                                                    type="button"
                                                    class="mini-btn"
                                                    disabled=move || busy.get() || index == 0
                                                    on:click=move |_| {
                                                        if index > 0 {
                                                            move_page(index, index - 1);
                                                        }
                                                    }
                                                    title=move || i18n.t("org.move_left", "Move left")
                                                    aria-label=move || i18n.tf("org.move_left_aria", "Move page {page} left", &[("page", &page_num.to_string())])
                                                >
                                                    {svg_icon(IC_ARROW_LEFT, 13, "currentColor")}
                                                </button>
                                                <button
                                                    type="button"
                                                    class="mini-btn"
                                                    disabled=move || { busy.get() || index + 1 >= total_len }
                                                    on:click=move |_| move_page(index, index + 1)
                                                    title=move || i18n.t("org.move_right", "Move right")
                                                    aria-label=move || i18n.tf("org.move_right_aria", "Move page {page} right", &[("page", &page_num.to_string())])
                                                >
                                                    {svg_icon(IC_ARROW_RIGHT, 13, "currentColor")}
                                                </button>
                                                <button
                                                    type="button"
                                                    class="mini-btn"
                                                    disabled=move || busy.get()
                                                    on:click=move |_| rotate_at(index, -90)
                                                    title=move || i18n.t("org.rot_ccw", "Rotate 90° CCW")
                                                    aria-label=move || i18n.tf("org.rot_ccw_aria", "Rotate page {page} left", &[("page", &page_num.to_string())])
                                                >
                                                    {svg_icon(IC_ROTATE_CCW, 13, "currentColor")}
                                                </button>
                                                <button
                                                    type="button"
                                                    class="mini-btn"
                                                    disabled=move || busy.get()
                                                    on:click=move |_| rotate_at(index, 90)
                                                    title=move || i18n.t("org.rot_cw", "Rotate 90° CW")
                                                    aria-label=move || i18n.tf("org.rot_cw_aria", "Rotate page {page} right", &[("page", &page_num.to_string())])
                                                >
                                                    {svg_icon(IC_ROTATE_CW, 13, "currentColor")}
                                                </button>
                                                <button
                                                    type="button"
                                                    class="mini-btn"
                                                    disabled=move || busy.get()
                                                    on:click=move |_| duplicate_at(index)
                                                    title=move || i18n.t("org.dup_page", "Duplicate page")
                                                    aria-label=move || i18n.tf("org.dup_page_aria", "Duplicate page {page}", &[("page", &page_num.to_string())])
                                                >
                                                    {svg_icon(IC_COPY, 13, "currentColor")}
                                                </button>
                                                <button
                                                    type="button"
                                                    class="mini-btn danger"
                                                    disabled=move || { busy.get() || total_len <= 1 }
                                                    on:click=move |_| delete_at(index)
                                                    title=move || i18n.t("org.del_page", "Delete page")
                                                    aria-label=move || i18n.tf("org.del_page_aria", "Delete page {page}", &[("page", &page_num.to_string())])
                                                >
                                                    {svg_icon(IC_TRASH, 13, "currentColor")}
                                                </button>
                                            </div>

                                            <div class="organize-card-footer">
                                                <span class="organize-page-num">{move || i18n.tf("common.page_n_label", "Page {page}", &[("page", &page_num.to_string())])}</span>
                                                {(source_page as usize != page_num).then(|| view! {
                                                    <span class="organize-page-origin">
                                                        {move || i18n.tf("org.orig_page", "orig. p.{page}", &[("page", &source_page.to_string())])}
                                                    </span>
                                                })}
                                            </div>
                                        </div>

                                        <button
                                            type="button"
                                            class="organize-insert-btn"
                                            disabled=move || busy.get()
                                            on:click=move |_| on_insert_blank_after.run(page_num as u32)
                                            title=move || i18n.tf("org.insert_after", "Insert blank page after page {page}", &[("page", &page_num.to_string())])
                                            aria-label=move || i18n.tf("org.insert_after", "Insert blank page after page {page}", &[("page", &page_num.to_string())])
                                        >
                                            {svg_icon(IC_PLUS, 13, "currentColor")}
                                        </button>
                                    </div>
                                }
                            })
                            .collect_view()
                    }}
                </div>
            </div>
        </div>
    }
}
