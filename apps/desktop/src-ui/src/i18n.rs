use crate::tauri_api::{storage_get, storage_remove, storage_set};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

pub const LANG_STORAGE_KEY: &str = "paperbat.lang.v1";
pub const CUSTOM_LOCALE_STORAGE_KEY: &str = "paperbat.custom_locale.v1";
pub const CUSTOM_CODE: &str = "custom";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocaleMeta {
    pub code: String,
    pub name: String,
    pub native: String,
    #[serde(default = "default_dir")]
    pub dir: String,
}

fn default_dir() -> String {
    "ltr".to_string()
}

fn english_meta() -> LocaleMeta {
    LocaleMeta {
        code: "en".to_string(),
        name: "English".to_string(),
        native: "English".to_string(),
        dir: "ltr".to_string(),
    }
}

fn normalize_dir(raw: &str) -> String {
    if raw.eq_ignore_ascii_case("rtl") {
        "rtl".to_string()
    } else {
        "ltr".to_string()
    }
}

fn parse_custom_pack(json: &str) -> Result<(LocaleMeta, HashMap<String, String>), String> {
    let mut map: HashMap<String, String> =
        serde_json::from_str(json).map_err(|e| format!("Invalid locale JSON: {e}"))?;
    let name = map
        .remove("_lang_name")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Custom".to_string());
    let dir = map
        .remove("_lang_dir")
        .map(|s| normalize_dir(&s))
        .unwrap_or_else(default_dir);
    map.retain(|k, v| !k.starts_with('_') && !v.is_empty());
    let meta = LocaleMeta {
        code: CUSTOM_CODE.to_string(),
        name: name.clone(),
        native: name,
        dir,
    };
    Ok((meta, map))
}

async fn fetch_text(url: &str) -> Result<String, String> {
    let win = web_sys::window().ok_or_else(|| "window unavailable".to_string())?;
    let resp_val = JsFuture::from(win.fetch_with_str(url))
        .await
        .map_err(|_| format!("fetch failed: {url}"))?;
    let resp: web_sys::Response = resp_val
        .dyn_into()
        .map_err(|_| format!("invalid response: {url}"))?;
    if !resp.ok() {
        return Err(format!("HTTP {} for {url}", resp.status()));
    }
    let promise = resp
        .text()
        .map_err(|_| format!("body read failed: {url}"))?;
    let text = JsFuture::from(promise)
        .await
        .map_err(|_| format!("body decode failed: {url}"))?;
    text.as_string()
        .ok_or_else(|| format!("non-string body: {url}"))
}

fn detect_browser_locale(manifest: &[LocaleMeta]) -> Option<String> {
    let nav = web_sys::window()?.navigator();
    let raw = nav.language()?.to_ascii_lowercase();
    let exact = manifest
        .iter()
        .find(|m| m.code.eq_ignore_ascii_case(&raw))
        .map(|m| m.code.clone());
    if exact.is_some() {
        return exact;
    }
    let base = raw.split(['-', '_']).next().unwrap_or(&raw);
    manifest
        .iter()
        .find(|m| m.code.eq_ignore_ascii_case(base))
        .map(|m| m.code.clone())
}

fn apply_html_locale(code: &str, dir: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
    {
        let _ = el.set_attribute("lang", code);
        let _ = el.set_attribute("dir", dir);
    }
}

#[derive(Clone, Copy)]
pub struct I18n {
    pub locales: RwSignal<Vec<LocaleMeta>>,
    pub code: RwSignal<String>,
    pub dir: RwSignal<String>,
    strings: RwSignal<Arc<HashMap<String, String>>>,
    cache: StoredValue<HashMap<String, Arc<HashMap<String, String>>>>,
    load_seq: StoredValue<u64>,
}

impl I18n {
    pub fn new() -> Self {
        let initial_locales = vec![english_meta()];
        let saved = storage_get(LANG_STORAGE_KEY).map(|s| s.trim().to_ascii_lowercase());
        let initial_code = saved.clone().unwrap_or_else(|| "en".to_string());
        let this = Self {
            locales: RwSignal::new(initial_locales),
            code: RwSignal::new(initial_code.clone()),
            dir: RwSignal::new(default_dir()),
            strings: RwSignal::new(Arc::new(HashMap::new())),
            cache: StoredValue::new(HashMap::new()),
            load_seq: StoredValue::new(0),
        };

        Effect::new(move |_| {
            apply_html_locale(&this.code.get(), &this.dir.get());
        });

        let has_saved = saved.is_some();
        wasm_bindgen_futures::spawn_local(async move {
            let mut list = vec![english_meta()];
            if let Ok(raw) = fetch_text("/locales/manifest.json").await
                && let Ok(parsed) = serde_json::from_str::<Vec<LocaleMeta>>(&raw)
                && !parsed.is_empty()
            {
                list = parsed;
            }

            let custom_meta = storage_get(CUSTOM_LOCALE_STORAGE_KEY)
                .and_then(|raw| parse_custom_pack(&raw).ok())
                .map(|(meta, map)| {
                    let arc = Arc::new(map);
                    this.cache.update_value(|c| {
                        c.insert(CUSTOM_CODE.to_string(), arc);
                    });
                    meta
                });
            if let Some(meta) = custom_meta {
                list.push(meta);
            }
            this.locales.set(list.clone());

            let target = if has_saved {
                let cur = this.code.get_untracked();
                if list.iter().any(|m| m.code == cur) {
                    cur
                } else {
                    "en".to_string()
                }
            } else {
                detect_browser_locale(&list).unwrap_or_else(|| "en".to_string())
            };

            if target != "en" {
                this.load_and_apply(target, has_saved);
            } else {
                this.code.set("en".to_string());
                this.dir.set(default_dir());
            }
        });

        this
    }

    pub fn t(&self, key: &str, fallback: &str) -> String {
        self.strings.with(|map| {
            map.get(key)
                .filter(|v| !v.is_empty())
                .cloned()
                .unwrap_or_else(|| fallback.to_string())
        })
    }

    pub fn tf(&self, key: &str, fallback: &str, vars: &[(&str, &str)]) -> String {
        let mut out = self.t(key, fallback);
        for (name, val) in vars {
            out = out.replace(&format!("{{{name}}}"), val);
        }
        out
    }

    pub fn current_label(&self) -> String {
        let cur = self.code.get();
        self.locales
            .with(|list| {
                list.iter()
                    .find(|m| m.code == cur)
                    .map(|m| format!("{} · {}", m.code.to_ascii_uppercase(), m.native))
            })
            .unwrap_or_else(|| cur.to_ascii_uppercase())
    }

    pub fn set_locale(&self, next: String) {
        let normalized = next.trim().to_ascii_lowercase();
        if normalized.is_empty() || normalized == "en" {
            let g = self.load_seq.get_value().wrapping_add(1);
            self.load_seq.set_value(g);
            self.code.set("en".to_string());
            self.dir.set(default_dir());
            self.strings.set(Arc::new(HashMap::new()));
            storage_set(LANG_STORAGE_KEY, "en");
            return;
        }
        self.load_and_apply(normalized, true);
    }

    fn load_and_apply(&self, code: String, persist: bool) {
        let g = self.load_seq.get_value().wrapping_add(1);
        self.load_seq.set_value(g);
        let dir = self
            .locales
            .with_untracked(|list| {
                list.iter()
                    .find(|m| m.code == code)
                    .map(|m| normalize_dir(&m.dir))
            })
            .unwrap_or_else(default_dir);

        if let Some(cached) = self.cache.with_value(|c| c.get(&code).cloned()) {
            self.code.set(code.clone());
            self.dir.set(dir);
            self.strings.set(cached);
            if persist {
                storage_set(LANG_STORAGE_KEY, &code);
            }
            return;
        }

        if code == CUSTOM_CODE {
            if let Some(raw) = storage_get(CUSTOM_LOCALE_STORAGE_KEY)
                && let Ok((meta, map)) = parse_custom_pack(&raw)
            {
                let arc = Arc::new(map);
                self.cache.update_value(|c| {
                    c.insert(CUSTOM_CODE.to_string(), Arc::clone(&arc));
                });
                self.code.set(CUSTOM_CODE.to_string());
                self.dir.set(meta.dir);
                self.strings.set(arc);
                if persist {
                    storage_set(LANG_STORAGE_KEY, CUSTOM_CODE);
                }
            }
            return;
        }

        let this = *self;
        wasm_bindgen_futures::spawn_local(async move {
            let url = format!("/locales/{code}.json");
            let Ok(raw) = fetch_text(&url).await else {
                return;
            };
            let Ok(map) = serde_json::from_str::<HashMap<String, String>>(&raw) else {
                return;
            };
            if this.load_seq.try_get_value() != Some(g) {
                return;
            }
            let arc = Arc::new(map);
            this.cache.update_value(|c| {
                c.insert(code.clone(), Arc::clone(&arc));
            });
            this.code.set(code.clone());
            this.dir.set(dir);
            this.strings.set(arc);
            if persist {
                storage_set(LANG_STORAGE_KEY, &code);
            }
        });
    }

    pub fn import_custom_json(&self, json: &str) -> Result<String, String> {
        let (meta, map) = parse_custom_pack(json)?;
        let display_name = meta.native.clone();
        storage_set(CUSTOM_LOCALE_STORAGE_KEY, json);
        storage_set(LANG_STORAGE_KEY, CUSTOM_CODE);

        let arc = Arc::new(map);
        self.cache.update_value(|c| {
            c.insert(CUSTOM_CODE.to_string(), Arc::clone(&arc));
        });
        self.locales.update(|list| {
            list.retain(|m| m.code != CUSTOM_CODE);
            list.push(meta.clone());
        });
        let g = self.load_seq.get_value().wrapping_add(1);
        self.load_seq.set_value(g);
        self.code.set(CUSTOM_CODE.to_string());
        self.dir.set(meta.dir);
        self.strings.set(arc);
        Ok(display_name)
    }

    #[allow(dead_code)]
    pub fn clear_custom_locale(&self) {
        storage_remove(CUSTOM_LOCALE_STORAGE_KEY);
        self.cache.update_value(|c| {
            c.remove(CUSTOM_CODE);
        });
        self.locales.update(|list| {
            list.retain(|m| m.code != CUSTOM_CODE);
        });
        if self.code.get_untracked() == CUSTOM_CODE {
            self.set_locale("en".to_string());
        }
    }
}

pub fn use_i18n() -> I18n {
    expect_context::<I18n>()
}
