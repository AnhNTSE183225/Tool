import { createMemo, createSignal, For, Show } from "solid-js";
import { apiDownloadBlob, apiPost } from "../api/client";
import { createEntityFsm } from "../stores/fsm";
import { toast } from "../stores/toast";
import { CustomSwitch } from "./ui/CustomSwitch";
import { Archive, Check, Download, ExternalLink, Film, Search, SlidersHorizontal } from "lucide-solid";

interface ExtractedItem {
  id: string;
  url: string;
  type: string;
  filename: string;
  source?: string;
}

export function MediaExtractor() {
  const [mode, setMode] = createSignal<"url" | "html">("url");
  const [urlInput, setUrlInput] = createSignal("");
  const [htmlInput, setHtmlInput] = createSignal("");
  const [baseUrlInput, setBaseUrlInput] = createSignal("");
  const [deepRegex, setDeepRegex] = createSignal(true);
  const [includeBackgrounds, setIncludeBackgrounds] = createSignal(true);
  const [includeDataUri, setIncludeDataUri] = createSignal(false);
  const [selected, setSelected] = createSignal<Set<string>>(new Set());
  const [filterType, setFilterType] = createSignal<"all" | "image" | "video">("all");
  const [searchQuery, setSearchQuery] = createSignal("");
  const [savedFolder, setSavedFolder] = createSignal("");

  const extractFsm = createEntityFsm<ExtractedItem[]>("media-extractor:extract", [], "idle");
  const saveFsm = createEntityFsm<null>("media-extractor:save", null, "idle");
  const optionsPanelFsm = createEntityFsm<null>("media-extractor:options", null, "idle");

  const filteredItems = createMemo(() => {
    const type = filterType();
    const q = searchQuery().trim().toLowerCase();
    return extractFsm.data().filter((item) => {
      const typeOk = type === "all" || item.type === type;
      const qOk = !q || item.filename.toLowerCase().includes(q) || item.url.toLowerCase().includes(q);
      return typeOk && qOk;
    });
  });

  const extract = async () => {
    setSavedFolder("");
    extractFsm.transitionTo("loading", "Extracting media");
    try {
      const res = await apiPost<{ success: boolean; items?: ExtractedItem[]; error?: string }>(
        "/api/media/extract",
        {
          mode: mode(),
          url: urlInput().trim(),
          html: htmlInput(),
          base_url: baseUrlInput().trim(),
          deep_regex: deepRegex(),
          include_backgrounds: includeBackgrounds(),
          include_data_uri: includeDataUri(),
        }
      );
      if (res.success && res.items) {
        setSelected(new Set(res.items.map((i) => i.id)));
        extractFsm.transitionTo("idle", `Extracted ${res.items.length} item(s)`, res.items);
        toast.success(`Extracted ${res.items.length} media item(s)`);
      } else {
        const msg = res.error || "Extraction failed";
        extractFsm.transitionTo("error", msg, [], msg);
        toast.error(msg);
      }
    } catch (e: any) {
      extractFsm.transitionTo("error", e.message, undefined, e.message);
      toast.error(e.message);
    }
  };

  const toggleItem = (id: string) => {
    const next = new Set(selected());
    if (next.has(id)) next.delete(id);
    else next.add(id);
    setSelected(next);
  };

  const selectAllFiltered = () => setSelected(new Set(filteredItems().map((i) => i.id)));
  const deselectAll = () => setSelected(new Set<string>());
  const selectedItems = () => extractFsm.data().filter((i) => selected().has(i.id));

  const saveLocal = async () => {
    const list = selectedItems();
    if (!list.length) return;
    saveFsm.transitionTo("active", "Saving extracted media");
    try {
      const res = await apiPost<{ saved: number; dir: string }>("/api/media/save-local", { items: list });
      setSavedFolder(res.dir);
      saveFsm.transitionTo("idle", "Saved locally");
      toast.success(`Saved ${res.saved} file(s) to ${res.dir}`);
    } catch (e: any) {
      saveFsm.transitionTo("error", e.message, null, e.message);
      toast.error(e.message);
    }
  };

  const downloadZip = async () => {
    const list = selectedItems();
    if (!list.length) return;
    try {
      await apiDownloadBlob("/api/media/download-zip", { items: list }, "extracted_media.zip");
      toast.success("ZIP downloaded");
    } catch (e: any) {
      toast.error(e.message);
    }
  };

  const openSavedFolder = async () => {
    if (!savedFolder()) return;
    await apiPost("/api/system/open-folder", { path: savedFolder() }).catch(() => {});
  };

  return (
    <div class="space-y-4">
      <div class="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800 pb-3">
        <div>
          <h2 class="text-lg font-bold text-white flex items-center gap-2">
            <Film class="w-5 h-5 text-emerald-400" />
            Media Extractor
          </h2>
          <p class="text-xs text-slate-400">Extract images, videos, and audio from any webpage URL or pasted HTML</p>
        </div>

        <div class="flex items-center gap-2">
          <button
            type="button"
            onClick={() =>
              optionsPanelFsm.transitionTo(
                optionsPanelFsm.status() === "active" ? "idle" : "active",
                "Toggle extraction options"
              )
            }
            class="px-2.5 py-1.5 rounded-lg border border-slate-800 bg-slate-900 hover:bg-slate-800 text-xs text-slate-300 flex items-center gap-1.5 cursor-pointer"
          >
            <SlidersHorizontal class="w-3.5 h-3.5 text-emerald-400" />
            Options
          </button>

          <div class="flex gap-1 p-1 rounded-lg bg-slate-900 border border-slate-800 text-xs">
            <button
              type="button"
              onClick={() => setMode("url")}
              class={`px-3 py-1 rounded-md cursor-pointer ${mode() === "url" ? "bg-emerald-600 text-white" : "text-slate-400"}`}
            >
              Webpage URL
            </button>
            <button
              type="button"
              onClick={() => setMode("html")}
              class={`px-3 py-1 rounded-md cursor-pointer ${mode() === "html" ? "bg-emerald-600 text-white" : "text-slate-400"}`}
            >
              Paste HTML
            </button>
          </div>
        </div>
      </div>

      <div class="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
        <Show
          when={mode() === "url"}
          fallback={
            <div class="space-y-2.5">
              <textarea
                rows={5}
                value={htmlInput()}
                onInput={(e) => setHtmlInput(e.currentTarget.value)}
                placeholder="Paste raw HTML source here..."
                class="w-full rounded-lg border border-slate-700 bg-slate-950 p-3 text-xs font-mono text-slate-200 focus:outline-none focus:border-emerald-500"
              />
              <div class="flex flex-wrap gap-2">
                <input
                  type="text"
                  value={baseUrlInput()}
                  onInput={(e) => setBaseUrlInput(e.currentTarget.value)}
                  placeholder="Base URL (optional, for relative links like /uploads/pic.jpg)"
                  class="flex-1 min-w-[220px] rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-xs text-slate-200 focus:outline-none focus:border-emerald-500"
                />
                <button
                  type="button"
                  onClick={extract}
                  disabled={extractFsm.status() === "loading" || !htmlInput().trim()}
                  class="px-4 py-2 rounded-lg bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-xs font-semibold text-white flex items-center gap-1.5 cursor-pointer"
                >
                  <Search class="w-4 h-4" />
                  {extractFsm.status() === "loading" ? "Scanning..." : "Extract from HTML"}
                </button>
              </div>
            </div>
          }
        >
          <div class="flex gap-2">
            <input
              type="text"
              value={urlInput()}
              onInput={(e) => setUrlInput(e.currentTarget.value)}
              onKeyDown={(e) => e.key === "Enter" && extract()}
              placeholder="https://example.com/gallery"
              class="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-xs text-slate-100 focus:outline-none focus:border-emerald-500"
            />
            <button
              type="button"
              onClick={extract}
              disabled={extractFsm.status() === "loading" || !urlInput().trim()}
              class="px-4 py-2 rounded-lg bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-xs font-semibold text-white flex items-center gap-1.5 cursor-pointer"
            >
              <Search class="w-4 h-4" />
              {extractFsm.status() === "loading" ? "Scanning..." : "Extract"}
            </button>
          </div>
        </Show>

        <Show when={optionsPanelFsm.status() === "active"}>
          <div class="p-3 rounded-lg border border-slate-800 bg-slate-950/50 flex flex-wrap gap-5 text-xs text-slate-300">
            <CustomSwitch checked={deepRegex()} onChange={setDeepRegex} label="Deep Regex Scan" />
            <CustomSwitch checked={includeBackgrounds()} onChange={setIncludeBackgrounds} label="CSS Backgrounds" />
            <CustomSwitch checked={includeDataUri()} onChange={setIncludeDataUri} label="Base64 Data URIs" />
          </div>
        </Show>
      </div>

      <Show when={extractFsm.data().length > 0}>
        <div class="flex flex-wrap items-center justify-between gap-2 bg-slate-900/50 border border-slate-800 rounded-xl p-3">
          <div class="flex flex-wrap items-center gap-2 text-xs">
            <button type="button" onClick={selectAllFiltered} class="text-slate-300 hover:text-white cursor-pointer">
              Select All
            </button>
            <span class="text-slate-700">|</span>
            <button type="button" onClick={deselectAll} class="text-slate-400 hover:text-white cursor-pointer">
              Deselect
            </button>
            <span class="text-slate-500 ml-2">
              Selected {selectedItems().length} / {extractFsm.data().length}
            </span>
          </div>

          <div class="flex flex-wrap items-center gap-2">
            <div class="flex bg-slate-950 rounded-lg p-0.5 border border-slate-800 text-xs">
              <For
                each={[
                  { id: "all" as const, label: `All (${extractFsm.data().length})` },
                  { id: "image" as const, label: `Images (${extractFsm.data().filter((i) => i.type === "image").length})` },
                  { id: "video" as const, label: `Videos (${extractFsm.data().filter((i) => i.type === "video").length})` },
                ]}
              >
                {(tab) => (
                  <button
                    type="button"
                    onClick={() => setFilterType(tab.id)}
                    class={`px-2.5 py-1 rounded cursor-pointer ${
                      filterType() === tab.id ? "bg-slate-800 text-white font-medium" : "text-slate-400"
                    }`}
                  >
                    {tab.label}
                  </button>
                )}
              </For>
            </div>

            <input
              type="text"
              value={searchQuery()}
              onInput={(e) => setSearchQuery(e.currentTarget.value)}
              placeholder="Filter filename..."
              class="h-8 rounded-lg border border-slate-800 bg-slate-950 px-2.5 text-xs text-slate-200 w-36"
            />

            <Show when={savedFolder()}>
              <button
                type="button"
                onClick={openSavedFolder}
                class="h-8 px-2.5 rounded-lg border border-blue-500/40 bg-blue-950/30 text-blue-300 text-xs flex items-center gap-1 cursor-pointer"
              >
                <ExternalLink class="w-3.5 h-3.5" /> Open Folder
              </button>
            </Show>

            <button
              type="button"
              onClick={saveLocal}
              disabled={saveFsm.status() === "active" || selectedItems().length === 0}
              class="h-8 px-3 rounded-lg bg-indigo-600 hover:bg-indigo-500 disabled:opacity-40 text-xs font-medium text-white flex items-center gap-1.5 cursor-pointer"
            >
              <Download class="w-3.5 h-3.5" />
              Save Local
            </button>
            <button
              type="button"
              onClick={downloadZip}
              disabled={selectedItems().length === 0}
              class="h-8 px-3 rounded-lg border border-slate-700 bg-slate-800 hover:bg-slate-700 disabled:opacity-40 text-xs font-medium text-slate-200 flex items-center gap-1.5 cursor-pointer"
            >
              <Archive class="w-3.5 h-3.5" />
              ZIP
            </button>
          </div>
        </div>

        <div class="flex flex-wrap items-stretch gap-3">
          <For each={filteredItems()}>
            {(item) => {
              const isChecked = () => selected().has(item.id);
              return (
                <div
                  onClick={() => toggleItem(item.id)}
                  class={`relative flex-1 min-w-[160px] max-w-[230px] rounded-xl border p-2 cursor-pointer transition-colors ${
                    isChecked()
                      ? "border-emerald-500/70 bg-emerald-950/20"
                      : "border-slate-800 bg-slate-900/40 opacity-60"
                  }`}
                >
                  <div class="relative aspect-square rounded-lg bg-slate-950 overflow-hidden flex items-center justify-center mb-2">
                    <Show
                      when={item.type === "image"}
                      fallback={<span class="text-[10px] font-mono uppercase text-slate-400">{item.type}</span>}
                    >
                      <img
                        src={`/api/media/proxy?url=${encodeURIComponent(item.url)}`}
                        alt={item.filename}
                        class="w-full h-full object-cover"
                        loading="lazy"
                        onError={(e) => {
                          if (e.currentTarget.src !== item.url) e.currentTarget.src = item.url;
                        }}
                      />
                    </Show>
                    <div
                      class={`absolute top-1.5 right-1.5 w-5 h-5 rounded flex items-center justify-center ${
                        isChecked() ? "bg-emerald-600 text-white" : "bg-black/60 border border-white/30 text-transparent"
                      }`}
                    >
                      <Check class="w-3 h-3 stroke-[3]" />
                    </div>
                  </div>
                  <p class="text-[11px] font-mono text-slate-200 truncate" title={item.filename}>
                    {item.filename}
                  </p>
                </div>
              );
            }}
          </For>
        </div>
      </Show>
    </div>
  );
}
