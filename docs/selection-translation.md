# Side translation panel

Use the **Translation** button in the document toolbar to open or collapse the side panel beside the PDF viewer. The panel stays open while you change pages or select more text, and keeps its source and result until you change them. The open state, language choices, and provider are saved in local UI preferences. Provider credentials are saved only by the native app Settings dialog, never in webview local storage.

In **Select / View** mode, drag over text on an unrotated PDF page **while the Translation side panel is open**. Paperbat fills the source text box and starts translating automatically while keeping your highlighted selection intact on the page. When the Translation side panel is closed, selecting text behaves normally without opening the panel or triggering translation. You can also type, edit, or paste text from another app into the source text box. Choose the source language (or **Auto detect**), target language, and provider, then press **Translate** or **Ctrl+Enter** to translate that text on demand. **Copy** copies the result; **Clear** empties the source and result. Editing the text or changing a selector discards a stale pending result.

Open **Menu → Settings → Translation Settings** to configure Gemini and the local OpenAI-compatible / Unsloth server. The Gemini and Local API key fields are masked. Their hints show whether a key comes from app settings, an environment variable, or neither; saved secrets are not sent back to the webview. Leave a key field blank to keep its current value, or click **Clear saved key** and **Save** to remove its saved override. An empty saved key uses the environment variable when present.

The local template uses `http://127.0.0.1:8888/v1` and `Hy-MT3-1.8B-Q4_K_M` by default. Type any model name directly, or click **Detect Models** to query `GET {base_url}/models` with a Bearer key when configured. Choose a discovered model from the model field suggestions and click **Save**. Detection is optional; servers without `/models` can still translate if their chat endpoint works. Detection has a 10-second timeout and reports offline, HTTP, or incompatible response errors in the dialog.

The native Tauri process handles both HTTP requests. Saved, nonempty settings take precedence over these environment variables, which must be set **before starting Paperbat**:

| Variable | Default | Purpose |
| --- | --- | --- |
| `PAPERBAT_GEMINI_API_KEY` | unset | Gemini API key from Google AI Studio |
| `PAPERBAT_GEMINI_MODEL` | `gemini-3.5-flash-lite` | Gemini model available to your project |
| `PAPERBAT_LOCAL_TRANSLATION_URL` | `http://127.0.0.1:8888/v1` | OpenAI-compatible base URL; `http://127.0.0.1:11434` for Ollama |
| `PAPERBAT_LOCAL_TRANSLATION_MODEL` | `Hy-MT3-1.8B-Q4_K_M` | Name of the loaded local model |
| `PAPERBAT_LOCAL_TRANSLATION_API_KEY` | unset | Optional Bearer token for the local server |

For example, in PowerShell:

```powershell
$env:PAPERBAT_GEMINI_API_KEY = "YOUR_KEY"
$env:PAPERBAT_LOCAL_TRANSLATION_MODEL = "translategemma"
```

For Ollama, install a compatible model such as `translategemma`, start Ollama, and set the local URL to `http://127.0.0.1:11434` and model to `translategemma`. For a chat-compatible GGUF, run `llama-server -m path/to/model.gguf --host 127.0.0.1 --port 8888` and use the default `/v1` URL with the loaded model name. A model exported or tuned with Unsloth works through either server if its prompt format is supported. An NLLB-200 server needs an adapter that exposes one of the supported response formats: Ollama `/api/generate` (`response`) or OpenAI-compatible `/v1/chat/completions` (`choices[0].message.content`). The chat request always uses `"stream": false`.

The native process stores provider settings in `translation-settings.json` under Tauri's per-user app config directory. The file is local to the machine, is never committed to the repository, and secrets are never logged or returned by the settings-read command. Anyone with access to that user's config files can read the saved keys; use environment variables if you prefer not to save keys on disk. Both side-panel selection/manual translation and full-document batches read the saved settings, with environment variables used for empty fields.

When **Gemini** is selected, a connection failure, timeout, HTTP 429, or HTTP 5xx triggers one attempt through **Local**. The result names the provider that produced it. Gemini has a 20-second timeout; Local has a 45-second timeout. The local endpoint must use HTTP on `localhost`, `127.0.0.1`, or `[::1]`. A translation request is limited to 12,000 UTF-8 bytes. The source text is sent to Google only when Gemini is selected; choosing Local keeps it on the machine.

Automatic selection translation requires the selectable text overlay. It is unavailable for image-only scans without OCR and for rotated pages where the overlay is disabled. Manual translation in the panel works with text from any source, including outside the open PDF.

## Translate the whole PDF

Choose source and target languages and a provider in the side panel, then click **Translate Document** in the PDF toolbar. **Show Translations** / **Hide Translations** controls the result view. **Cancel** stops scheduling further blocks; a network request already in progress may finish before cancellation takes effect. Progress shows the current page out of the total. Page and block failures remain visible in a status strip and in the affected translation cells while the job continues.

Paperbat inspects each page's selectable text blocks and embedded image blocks with a tighter horizontal join than the PDF editor, keeping nearby table cells and comparison columns separate. It groups blocks with similar vertical positions into rows using exact horizontal column tracks derived from the source PDF coordinates, and interleaves embedded images in vertical reading order. Each translated block renders directly beneath its corresponding source text block **inside the page itself** (instead of a detached side card), flowing downward smoothly as translations wrap so nothing overlaps surrounding text, columns, tables, or images. Hover any translated block and click **Edit** to jump directly into Paperbat's **Edit existing text and images (E)** mode for that block. Toggling **Hide Translations** immediately restores the untouched PDF raster page. Layout grouping is approximate for complex PDFs; it does not reconstruct the PDF's semantic table structure.

Native requests contain at most eight blocks and 12,000 UTF-8 text bytes per batch. Oversized individual blocks are reported and skipped. Completed blocks are cached in native memory by document path, page, block text, source and target languages, and selected provider; rerunning a job can reuse them instantly. The cache is bounded and clears after 10,000 entries, and disappears when the application exits. Rotated pages and scans without selectable text are skipped for document translation. The existing Gemini and Local timeouts and fallback rules apply to every block. After Gemini falls back, the remaining uncached blocks in that job use Local directly.
