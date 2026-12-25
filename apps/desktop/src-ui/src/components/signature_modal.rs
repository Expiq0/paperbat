use crate::i18n::use_i18n;
use crate::icons::*;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SigMode {
    Draw,
    Type,
}

#[derive(Clone, Copy)]
struct StrokePoint {
    x: f64,
    y: f64,
}

#[derive(Clone)]
struct DrawStroke {
    points: Vec<StrokePoint>,
    color: String,
    width: f64,
}

#[derive(Clone, Copy)]
struct InkColorDef {
    key: &'static str,
    hex: &'static str,
    name: &'static str,
}

#[derive(Clone, Copy)]
struct TypeStyleDef {
    id: &'static str,
    key: &'static str,
    label: &'static str,
    font_family: &'static str,
    font_style: &'static str,
    font_weight: &'static str,
    base_size: f64,
}

const INK_COLORS: &[InkColorDef] = &[
    InkColorDef {
        key: "sig.ink.navy",
        hex: "#12266e",
        name: "Deep Navy",
    },
    InkColorDef {
        key: "sig.ink.black",
        hex: "#111111",
        name: "Jet Black",
    },
    InkColorDef {
        key: "sig.ink.crimson",
        hex: "#b91c1c",
        name: "Crimson",
    },
    InkColorDef {
        key: "sig.ink.green",
        hex: "#0f5132",
        name: "Forest Green",
    },
];

const TYPE_STYLES: &[TypeStyleDef] = &[
    TypeStyleDef {
        id: "script",
        key: "sig.style.script",
        label: "Classic Script",
        font_family: "\"Segoe Script\", \"Brush Script MT\", \"Snell Roundhand\", \"Apple Chancery\", cursive",
        font_style: "normal",
        font_weight: "400",
        base_size: 98.0,
    },
    TypeStyleDef {
        id: "serif",
        key: "sig.style.serif",
        label: "Executive Serif",
        font_family: "\"Palatino Linotype\", \"Book Antiqua\", Georgia, \"Times New Roman\", serif",
        font_style: "italic",
        font_weight: "400",
        base_size: 102.0,
    },
    TypeStyleDef {
        id: "calligraphy",
        key: "sig.style.calligraphy",
        label: "Modern Ink",
        font_family: "\"Lucida Handwriting\", \"Bradley Hand\", \"Segoe Print\", cursive",
        font_style: "italic",
        font_weight: "600",
        base_size: 90.0,
    },
];

const CANVAS_W: u32 = 960;
const CANVAS_H: u32 = 360;

fn get_2d_ctx(canvas: &web_sys::HtmlCanvasElement) -> Option<web_sys::CanvasRenderingContext2d> {
    canvas
        .get_context("2d")
        .ok()
        .flatten()
        .and_then(|obj| obj.dyn_into::<web_sys::CanvasRenderingContext2d>().ok())
}

fn render_strokes(ctx: &web_sys::CanvasRenderingContext2d, strokes: &[DrawStroke]) {
    ctx.clear_rect(0.0, 0.0, f64::from(CANVAS_W), f64::from(CANVAS_H));
    for stroke in strokes {
        if stroke.points.is_empty() {
            continue;
        }
        ctx.save();
        ctx.set_stroke_style_str(&stroke.color);
        ctx.set_fill_style_str(&stroke.color);
        ctx.set_line_width(stroke.width);
        ctx.set_line_cap("round");
        ctx.set_line_join("round");

        if stroke.points.len() == 1 {
            let p = stroke.points[0];
            ctx.begin_path();
            let _ = ctx.arc(p.x, p.y, stroke.width * 0.5, 0.0, std::f64::consts::TAU);
            ctx.fill();
            ctx.restore();
            continue;
        }

        ctx.begin_path();
        ctx.move_to(stroke.points[0].x, stroke.points[0].y);
        for pair in stroke.points[1..].windows(2) {
            let curr = pair[0];
            let next = pair[1];
            let mid_x = (curr.x + next.x) * 0.5;
            let mid_y = (curr.y + next.y) * 0.5;
            ctx.quadratic_curve_to(curr.x, curr.y, mid_x, mid_y);
        }
        if let Some(last) = stroke.points.last() {
            ctx.line_to(last.x, last.y);
        }
        ctx.stroke();
        ctx.restore();
    }
}

fn pointer_pos(
    canvas: &web_sys::HtmlCanvasElement,
    ev: &web_sys::PointerEvent,
) -> Option<StrokePoint> {
    let rect = canvas.get_bounding_client_rect();
    let w = rect.width();
    let h = rect.height();
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let scale_x = f64::from(canvas.width()) / w;
    let scale_y = f64::from(canvas.height()) / h;
    Some(StrokePoint {
        x: (f64::from(ev.client_x()) - rect.left()) * scale_x,
        y: (f64::from(ev.client_y()) - rect.top()) * scale_y,
    })
}

fn find_style(id: &str) -> TypeStyleDef {
    TYPE_STYLES
        .iter()
        .copied()
        .find(|s| s.id == id)
        .unwrap_or(TYPE_STYLES[0])
}

fn export_trimmed_canvas_png(canvas: &web_sys::HtmlCanvasElement) -> Option<(String, u32, u32)> {
    let w = canvas.width();
    let h = canvas.height();
    if w == 0 || h == 0 {
        return None;
    }
    let fallback = || canvas.to_data_url_with_type("image/png").ok().map(|u| (u, w, h));
    let Some(ctx) = get_2d_ctx(canvas) else {
        return fallback();
    };
    let Ok(img_data) = ctx.get_image_data(0.0, 0.0, f64::from(w), f64::from(h)) else {
        return fallback();
    };
    let data = img_data.data();
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;

    for y in 0..h {
        let row_off = (y as usize) * (w as usize) * 4;
        for x in 0..w {
            let alpha = data.0[row_off + (x as usize) * 4 + 3];
            if alpha > 8 {
                if !found {
                    min_x = x;
                    min_y = y;
                    max_x = x;
                    max_y = y;
                    found = true;
                } else {
                    if x < min_x {
                        min_x = x;
                    }
                    if y < min_y {
                        min_y = y;
                    }
                    if x > max_x {
                        max_x = x;
                    }
                    if y > max_y {
                        max_y = y;
                    }
                }
            }
        }
    }

    if !found {
        return fallback();
    }

    let pad = 10u32;
    let cx0 = min_x.saturating_sub(pad);
    let cy0 = min_y.saturating_sub(pad);
    let cx1 = (max_x + pad + 1).min(w);
    let cy1 = (max_y + pad + 1).min(h);
    let cw = cx1.saturating_sub(cx0).max(1);
    let ch = cy1.saturating_sub(cy0).max(1);

    let doc = web_sys::window()?.document()?;
    let out_canvas: web_sys::HtmlCanvasElement = doc.create_element("canvas").ok()?.dyn_into().ok()?;
    out_canvas.set_width(cw);
    out_canvas.set_height(ch);
    let out_ctx = get_2d_ctx(&out_canvas)?;
    if out_ctx
        .draw_image_with_html_canvas_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
            canvas,
            f64::from(cx0),
            f64::from(cy0),
            f64::from(cw),
            f64::from(ch),
            0.0,
            0.0,
            f64::from(cw),
            f64::from(ch),
        )
        .is_err()
    {
        return fallback();
    }
    out_canvas
        .to_data_url_with_type("image/png")
        .ok()
        .map(|url| (url, cw, ch))
}

#[component]
pub fn SignatureModal(
    on_apply: Callback<(String, u32, u32)>,
    on_close: Callback<()>,
) -> impl IntoView {
    let i18n = use_i18n();
    let draw_canvas_ref = NodeRef::<leptos::html::Canvas>::new();
    let type_canvas_ref = NodeRef::<leptos::html::Canvas>::new();

    let drawing = StoredValue::new(false);
    let strokes = StoredValue::new(Vec::<DrawStroke>::new());

    let (mode, set_mode) = signal(SigMode::Draw);
    let (ink_color, set_ink_color) = signal::<&'static str>("#12266e");
    let (stroke_width, set_stroke_width) = signal::<u32>(5);
    let (stroke_count, set_stroke_count) = signal::<usize>(0);

    let (typed_name, set_typed_name) = signal(String::new());
    let (style_id, set_style_id) = signal::<&'static str>("script");

    let redraw_canvas = move || {
        let Some(canvas) = draw_canvas_ref.get() else {
            return;
        };
        let Some(ctx) = get_2d_ctx(&canvas) else {
            return;
        };
        strokes.with_value(|list| render_strokes(&ctx, list));
    };

    // Redraw strokes when switching back to Draw mode
    Effect::new(move |_| {
        if mode.get() == SigMode::Draw {
            redraw_canvas();
        }
    });

    // Escape closes modal
    let key_handle = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" {
            ev.prevent_default();
            on_close.run(());
        }
    });
    on_cleanup(move || key_handle.remove());

    let can_confirm = Signal::derive(move || match mode.get() {
        SigMode::Draw => stroke_count.get() > 0,
        SigMode::Type => !typed_name.get().trim().is_empty(),
    });

    let on_pointer_down = move |ev: web_sys::PointerEvent| {
        let Some(canvas) = draw_canvas_ref.get() else {
            return;
        };
        let _ = canvas.set_pointer_capture(ev.pointer_id());
        let Some(pt) = pointer_pos(&canvas, &ev) else {
            return;
        };
        drawing.set_value(true);
        let new_stroke = DrawStroke {
            points: vec![pt],
            color: ink_color.get_untracked().to_string(),
            width: f64::from(stroke_width.get_untracked()),
        };
        let mut new_len = 0;
        strokes.update_value(|list| {
            list.push(new_stroke);
            new_len = list.len();
        });
        set_stroke_count.set(new_len);
        redraw_canvas();
    };

    let on_pointer_move = move |ev: web_sys::PointerEvent| {
        if !drawing.get_value() {
            return;
        }
        let Some(canvas) = draw_canvas_ref.get() else {
            return;
        };
        let Some(pt) = pointer_pos(&canvas, &ev) else {
            return;
        };
        strokes.update_value(|list| {
            if let Some(current) = list.last_mut() {
                current.points.push(pt);
            }
        });
        redraw_canvas();
    };

    let on_pointer_up = move |_: web_sys::PointerEvent| {
        drawing.set_value(false);
    };

    let undo_last_stroke = move |_| {
        let mut new_len = 0;
        strokes.update_value(|list| {
            list.pop();
            new_len = list.len();
        });
        set_stroke_count.set(new_len);
        redraw_canvas();
    };

    let clear_action = move |_| match mode.get_untracked() {
        SigMode::Draw => {
            strokes.update_value(|list| list.clear());
            set_stroke_count.set(0);
            redraw_canvas();
        }
        SigMode::Type => {
            set_typed_name.set(String::new());
        }
    };

    let render_typed_data_url = move || -> Option<(String, u32, u32)> {
        let text = typed_name.get_untracked().trim().to_string();
        if text.is_empty() {
            return None;
        }
        let canvas = type_canvas_ref.get()?;
        let ctx = get_2d_ctx(&canvas)?;
        let style = find_style(style_id.get_untracked());
        let color = ink_color.get_untracked();

        ctx.clear_rect(0.0, 0.0, f64::from(CANVAS_W), f64::from(CANVAS_H));
        ctx.set_fill_style_str(color);
        ctx.set_text_align("center");
        ctx.set_text_baseline("middle");

        let max_w = f64::from(CANVAS_W - 88);
        let char_count = text.chars().count().max(1) as f64;
        let est_size = (max_w / (char_count * 0.62)).clamp(38.0, style.base_size);
        let font_spec = format!(
            "{} {} {:.0}px {}",
            style.font_style, style.font_weight, est_size, style.font_family
        );
        ctx.set_font(&font_spec);
        let _ = ctx.fill_text_with_max_width(
            &text,
            f64::from(CANVAS_W) * 0.5,
            f64::from(CANVAS_H) * 0.5 + 8.0,
            max_w,
        );
        export_trimmed_canvas_png(&canvas)
    };

    let confirm_action = move || {
        if !can_confirm.get_untracked() {
            return;
        }
        match mode.get_untracked() {
            SigMode::Draw => {
                let Some(canvas) = draw_canvas_ref.get() else {
                    return;
                };
                if let Some(trimmed) = export_trimmed_canvas_png(&canvas) {
                    on_apply.run(trimmed);
                    on_close.run(());
                }
            }
            SigMode::Type => {
                if let Some(trimmed) = render_typed_data_url() {
                    on_apply.run(trimmed);
                    on_close.run(());
                }
            }
        }
    };

    view! {
        <div class="modal-backdrop" on:click=move |_| on_close.run(())>
            <div
                class="modal"
                role="dialog"
                aria-modal="true"
                aria-label=move || i18n.t("sig.title", "Add Signature")
                on:click=move |ev| ev.stop_propagation()
            >
                <div class="modal-header">
                    <h3>{move || i18n.t("sig.title", "Add Signature")}</h3>
                    <button
                        type="button"
                        class="mini-btn"
                        on:click=move |_| on_close.run(())
                        aria-label=move || i18n.t("sig.close", "Close signature modal")
                    >
                        {svg_icon(IC_X, 16, "currentColor")}
                    </button>
                </div>

                <p style="color:var(--text-muted);font-size:12px;line-height:1.45">
                    {move || i18n.t("sig.subtitle", "Draw with a mouse or stylus, or type your name. Transparent background preserved.")}
                </p>

                <div class="sig-controls-row">
                    <div class="sig-tabs" role="tablist" aria-label=move || i18n.t("sig.input_mode", "Signature input mode")>
                        <button
                            type="button"
                            role="tab"
                            aria-selected=move || if mode.get() == SigMode::Draw { "true" } else { "false" }
                            class=move || if mode.get() == SigMode::Draw { "sig-tab active" } else { "sig-tab" }
                            on:click=move |_| set_mode.set(SigMode::Draw)
                        >
                            {svg_icon(IC_PEN, 13, "currentColor")}
                            <span>{move || i18n.t("sig.draw", "Draw")}</span>
                        </button>
                        <button
                            type="button"
                            role="tab"
                            aria-selected=move || if mode.get() == SigMode::Type { "true" } else { "false" }
                            class=move || if mode.get() == SigMode::Type { "sig-tab active" } else { "sig-tab" }
                            on:click=move |_| set_mode.set(SigMode::Type)
                        >
                            {svg_icon(IC_TYPE, 13, "currentColor")}
                            <span>{move || i18n.t("sig.type", "Type")}</span>
                        </button>
                    </div>

                    <div class="sig-swatch-group">
                        <span style="font-size:12px;color:var(--text-muted)">{move || i18n.t("sig.ink", "Ink:")}</span>
                        {INK_COLORS
                            .iter()
                            .map(|c| {
                                let key = c.key;
                                let hex = c.hex;
                                let name = c.name;
                                view! {
                                    <button
                                        type="button"
                                        class=move || if ink_color.get() == hex { "sig-swatch active" } else { "sig-swatch" }
                                        on:click=move |_| set_ink_color.set(hex)
                                        style=format!("background:{hex}")
                                        title=move || i18n.t(key, name)
                                        aria-label=move || i18n.tf("sig.ink_color", "Ink color {name}", &[("name", &i18n.t(key, name))])
                                    />
                                }
                            })
                            .collect_view()}
                    </div>
                </div>

                {move || match mode.get() {
                    SigMode::Draw => view! {
                        <div class="sig-controls-row">
                            <label class="sig-thickness-group" for="sig-stroke-slider">
                                <span>{move || i18n.t("sig.thickness", "Thickness:")}</span>
                                <input
                                    id="sig-stroke-slider"
                                    type="range"
                                    class="sig-slider"
                                    min="2"
                                    max="10"
                                    step="1"
                                    prop:value=move || stroke_width.get().to_string()
                                    on:input=move |ev| {
                                        if let Ok(v) = event_target_value(&ev).parse::<u32>() {
                                            set_stroke_width.set(v);
                                        }
                                    }
                                />
                                <span style="min-width:26px;color:var(--text);font-weight:600;font-size:11.5px">
                                    {move || format!("{}px", stroke_width.get())}
                                </span>
                            </label>

                            <div style="display:flex;gap:6px">
                                <button
                                    type="button"
                                    class="btn btn-sm btn-square"
                                    disabled=move || stroke_count.get() == 0
                                    on:click=undo_last_stroke
                                >
                                    {svg_icon(IC_UNDO, 13, "currentColor")}
                                    <span>{move || i18n.t("common.undo", "Undo")}</span>
                                </button>
                                <button
                                    type="button"
                                    class="btn btn-sm btn-square"
                                    disabled=move || stroke_count.get() == 0
                                    on:click=clear_action
                                >
                                    {svg_icon(IC_TRASH, 13, "currentColor")}
                                    <span>{move || i18n.t("org.clear", "Clear")}</span>
                                </button>
                            </div>
                        </div>

                        <div class="sig-canvas-wrap">
                            <span class="sig-baseline-x" aria-hidden="true">"×"</span>
                            <div class="sig-baseline" aria-hidden="true" />
                            <canvas
                                node_ref=draw_canvas_ref
                                width=CANVAS_W
                                height=CANVAS_H
                                class="sig-canvas"
                                on:pointerdown=on_pointer_down
                                on:pointermove=on_pointer_move
                                on:pointerup=on_pointer_up
                                on:pointerleave=on_pointer_up
                                on:pointercancel=on_pointer_up
                            />
                        </div>
                    }
                    .into_any(),
                    SigMode::Type => view! {
                        <div>
                            <input
                                type="text"
                                class="input"
                                autofocus=true
                                prop:value=move || typed_name.get()
                                on:input=move |ev| set_typed_name.set(event_target_value(&ev))
                                placeholder=move || i18n.t("sig.type_placeholder", "Type your full name (e.g. Alex Morgan)…")
                                on:keydown=move |ev| {
                                    if ev.key() == "Enter" && can_confirm.get_untracked() {
                                        ev.prevent_default();
                                        confirm_action();
                                    }
                                }
                            />
                        </div>

                        <div class="sig-style-grid" role="radiogroup" aria-label=move || i18n.t("sig.font_style", "Signature font style")>
                            {TYPE_STYLES
                                .iter()
                                .map(|st| {
                                    let sid = st.id;
                                    let key = st.key;
                                    let label = st.label;
                                    let family = st.font_family;
                                    let fstyle = st.font_style;
                                    let fweight = st.font_weight;
                                    view! {
                                        <button
                                            type="button"
                                            role="radio"
                                            aria-checked=move || if style_id.get() == sid { "true" } else { "false" }
                                            class=move || if style_id.get() == sid { "sig-style-btn active" } else { "sig-style-btn" }
                                            on:click=move |_| set_style_id.set(sid)
                                        >
                                            <span
                                                class="sig-style-sample"
                                                style=move || {
                                                    format!(
                                                        "font-family:{family};font-style:{fstyle};font-weight:{fweight};color:{}",
                                                        ink_color.get()
                                                    )
                                                }
                                            >
                                                {move || {
                                                    let t = typed_name.get();
                                                    let trimmed = t.trim();
                                                    if trimmed.is_empty() {
                                                        "Alex Morgan".to_string()
                                                    } else {
                                                        trimmed.to_string()
                                                    }
                                                }}
                                            </span>
                                            <span class="sig-style-label">{move || i18n.t(key, label)}</span>
                                        </button>
                                    }
                                })
                                .collect_view()}
                        </div>

                        <div class="sig-type-preview">
                            <span class="sig-baseline-x" aria-hidden="true">"×"</span>
                            <div class="sig-baseline" aria-hidden="true" />
                            <span
                                class="sig-type-preview-text"
                                style=move || {
                                    let st = find_style(style_id.get());
                                    let has_text = !typed_name.get().trim().is_empty();
                                    let col = if has_text { ink_color.get() } else { "#cbd5e1" };
                                    format!(
                                        "font-family:{};font-style:{};font-weight:{};font-size:44px;color:{col}",
                                        st.font_family, st.font_style, st.font_weight
                                    )
                                }
                            >
                                {move || {
                                    let t = typed_name.get();
                                    let trimmed = t.trim();
                                    if trimmed.is_empty() {
                                        i18n.t("sig.preview_placeholder", "Your signature preview")
                                    } else {
                                        trimmed.to_string()
                                    }
                                }}
                            </span>
                        </div>

                        // Offscreen transparent canvas used to render crisp PNG
                        <canvas
                            node_ref=type_canvas_ref
                            width=CANVAS_W
                            height=CANVAS_H
                            style="display:none"
                        />
                    }
                    .into_any(),
                }}

                <div class="modal-actions">
                    <Show when=move || mode.get() == SigMode::Type>
                        <button
                            type="button"
                            class="btn"
                            disabled=move || typed_name.get().is_empty()
                            on:click=clear_action
                        >
                            {move || i18n.t("org.clear", "Clear")}
                        </button>
                    </Show>
                    <button
                        type="button"
                        class="btn"
                        on:click=move |_| on_close.run(())
                    >
                        {move || i18n.t("common.cancel", "Cancel")}
                    </button>
                    <button
                        type="button"
                        class="btn btn-primary"
                        disabled=move || !can_confirm.get()
                        on:click=move |_| confirm_action()
                    >
                        {move || i18n.t("sig.place", "Place on Page")}
                    </button>
                </div>
            </div>
        </div>
    }
}
