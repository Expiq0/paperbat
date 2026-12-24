# Locales

Translations are plain flat JSON files loaded on demand by the WASM frontend. Only the active language is kept in memory, and English strings serve as the fallback for any missing key.

## Test a custom language offline

1. Copy `en.json` to a new file (for example `sv.json`).
2. Translate the values, keeping `{placeholder}` tokens unchanged.
3. Optionally set `"_lang_name": "Svenska"` and `"_lang_dir": "ltr"` (or `"rtl"`).
4. In Paperbat, open the language dropdown (or `Menu`) and pick **Load language file (.json)…**.

## Contribute a built-in language

1. Add `<code>.json` next to `en.json`.
2. Add an entry to `manifest.json`: `{ "code": "sv", "name": "Swedish", "native": "Svenska", "dir": "ltr" }`.
3. Open a pull request. No Rust changes are required.
