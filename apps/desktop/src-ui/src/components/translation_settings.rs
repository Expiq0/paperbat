use crate::i18n::I18n;
use crate::tauri_api;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

#[component]
pub fn TranslationSettings(on_close: Callback<()>) -> impl IntoView {
    let i18n = expect_context::<I18n>();
    let (base_url, set_base_url) = signal(String::new());
    let (model, set_model) = signal(String::new());
    let (url_changed, set_url_changed) = signal(false);
    let (model_changed, set_model_changed) = signal(false);
    // None means unchanged. An empty string explicitly removes the saved override.
    let (gemini_key, set_gemini_key) = signal::<Option<String>>(None);
    let (local_key, set_local_key) = signal::<Option<String>>(None);
    let (gemini_source, set_gemini_source) = signal(String::from("none"));
    let (local_source, set_local_source) = signal(String::from("none"));
    let (models, set_models) = signal::<Vec<String>>(Vec::new());
    let (status, set_status) = signal::<Option<String>>(None);
    let (error, set_error) = signal::<Option<String>>(None);
    let (busy, set_busy) = signal(false);
    let (detecting, set_detecting) = signal(false);

    wasm_bindgen_futures::spawn_local(async move {
        match tauri_api::get_translation_settings().await {
            Ok(settings) => {
                set_base_url.set(settings.local_base_url);
                set_model.set(settings.local_model);
                set_gemini_source.set(settings.gemini_key_source);
                set_local_source.set(settings.local_key_source);
            }
            Err(message) => set_error.set(Some(message)),
        }
    });

    let source_hint = move |source: String| match source.as_str() {
        "settings" => i18n.t("translation.settings_key_saved", "Key loaded from app settings. Leave blank to keep it; enter a new key to replace it."),
        "environment" => i18n.t("translation.settings_key_environment", "Key loaded from an environment variable. Leave blank to keep using it."),
        _ => i18n.t("translation.settings_key_none", "No key configured."),
    };

    view! {
        <div class="modal-backdrop" on:click=move |_| on_close.run(())>
            <div class="modal translation-settings-modal" on:click=move |event| event.stop_propagation()>
                <div class="modal-header">
                    <h3>{move || i18n.t("menu.settings", "Settings")}</h3>
                    <button type="button" class="mini-btn" on:click=move |_| on_close.run(())>"×"</button>
                </div>
                <div class="translation-settings-body">
                    <h4>{move || i18n.t("translation.settings_title", "Translation Settings")}</h4>
                    <section>
                        <h4>{move || i18n.t("translation.settings_gemini", "Gemini")}</h4>
                        <label for="translation-gemini-key">{move || i18n.t("translation.settings_gemini_key", "Gemini API key")}</label>
                        <input id="translation-gemini-key" type="password" autocomplete="off"
                            placeholder=move || i18n.t("translation.settings_key_placeholder", "Enter a new key; leave blank to keep current key")
                            on:input=move |event| set_gemini_key.set(Some(event_target_value(&event))) />
                        <small>{move || source_hint(gemini_source.get())}</small>
                        <button type="button" class="btn" on:click=move |_| {
                            set_gemini_key.set(Some(String::new()));
                            if let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("translation-gemini-key")) {
                                if let Ok(input) = el.dyn_into::<web_sys::HtmlInputElement>() { input.set_value(""); }
                            }
                        }>{move || i18n.t("translation.settings_clear_override", "Clear saved key")}</button>
                    </section>
                    <section>
                        <h4>{move || i18n.t("translation.settings_local", "Local provider · OpenAI compatible / Unsloth")}</h4>
                        <label for="translation-local-url">{move || i18n.t("translation.settings_base_url", "Base URL")}</label>
                        <input id="translation-local-url" type="url" prop:value=move || base_url.get()
                            placeholder="http://127.0.0.1:8888/v1"
                            on:input=move |event| { set_base_url.set(event_target_value(&event)); set_url_changed.set(true); } />
                        <label for="translation-local-key">{move || i18n.t("translation.settings_local_key", "Local API key (optional)")}</label>
                        <input id="translation-local-key" type="password" autocomplete="off"
                            placeholder=move || i18n.t("translation.settings_key_placeholder", "Enter a new key; leave blank to keep current key")
                            on:input=move |event| set_local_key.set(Some(event_target_value(&event))) />
                        <small>{move || source_hint(local_source.get())}</small>
                        <button type="button" class="btn" on:click=move |_| {
                            set_local_key.set(Some(String::new()));
                            if let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("translation-local-key")) {
                                if let Ok(input) = el.dyn_into::<web_sys::HtmlInputElement>() { input.set_value(""); }
                            }
                        }>{move || i18n.t("translation.settings_clear_override", "Clear saved key")}</button>
                        <label for="translation-local-model">{move || i18n.t("translation.settings_model", "Model")}</label>
                        <div class="translation-settings-model-row">
                            <input id="translation-local-model" list="translation-model-options" prop:value=move || model.get()
                                placeholder="Hy-MT3-1.8B-Q4_K_M"
                                on:input=move |event| { set_model.set(event_target_value(&event)); set_model_changed.set(true); } />
                            <button type="button" class="btn" disabled=move || detecting.get()
                                on:click=move |_| {
                                    set_detecting.set(true);
                                    set_error.set(None);
                                    set_status.set(None);
                                    let url = base_url.get_untracked();
                                    let key = local_key.get_untracked();
                                    wasm_bindgen_futures::spawn_local(async move {
                                        match tauri_api::list_local_translation_models(&url, key.as_deref()).await {
                                            Ok(found) => {
                                                let count = found.len().to_string();
                                                set_models.set(found);
                                                set_status.set(Some(i18n.tf("translation.settings_models_found", "{count} models found", &[("count", &count)])));
                                            }
                                            Err(message) => set_error.set(Some(message)),
                                        }
                                        set_detecting.set(false);
                                    });
                                }>{move || i18n.t("translation.settings_detect", "Detect Models")}</button>
                        </div>
                        <datalist id="translation-model-options">
                            <For each=move || models.get() key=|name| name.clone() children=|name| view! { <option value=name></option> } />
                        </datalist>
                    </section>
                    <Show when=move || status.get().is_some()><p class="translation-settings-status">{move || status.get().unwrap_or_default()}</p></Show>
                    <Show when=move || error.get().is_some()><p class="translation-settings-error">{move || error.get().unwrap_or_default()}</p></Show>
                    <div class="translation-settings-actions">
                        <button type="button" class="btn" on:click=move |_| on_close.run(())>{move || i18n.t("translation.settings_close", "Close")}</button>
                        <button type="button" class="btn btn-primary" disabled=move || busy.get()
                            on:click=move |_| {
                                set_busy.set(true);
                                set_error.set(None);
                                let gemini = gemini_key.get_untracked();
                                let local = local_key.get_untracked();
                                let url = base_url.get_untracked();
                                let selected_model = model.get_untracked();
                                let url_update = url_changed.get_untracked();
                                let model_update = model_changed.get_untracked();
                                wasm_bindgen_futures::spawn_local(async move {
                                    match tauri_api::save_translation_settings(gemini.as_deref(), url_update.then_some(url.as_str()), local.as_deref(), model_update.then_some(selected_model.as_str())).await {
                                        Ok(settings) => {
                                            set_base_url.set(settings.local_base_url);
                                            set_model.set(settings.local_model);
                                            set_url_changed.set(false);
                                            set_model_changed.set(false);
                                            set_gemini_source.set(settings.gemini_key_source);
                                            set_local_source.set(settings.local_key_source);
                                            set_gemini_key.set(None);
                                            set_local_key.set(None);
                                            for id in ["translation-gemini-key", "translation-local-key"] {
                                                if let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id(id)) {
                                                    if let Ok(input) = el.dyn_into::<web_sys::HtmlInputElement>() { input.set_value(""); }
                                                }
                                            }
                                            set_status.set(Some(i18n.t("translation.settings_saved", "Translation settings saved.")));
                                        }
                                        Err(message) => set_error.set(Some(message)),
                                    }
                                    set_busy.set(false);
                                });
                            }>{move || i18n.t("translation.settings_save", "Save")}</button>
                    </div>
                </div>
            </div>
        </div>
    }
}
