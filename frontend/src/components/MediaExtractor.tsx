import { createSignal, For, Show } from "solid-js";
import { apiDownloadBlob, apiPost } from "../api/client";
import { createEntityFsm } from "../stores/fsm";
import { toast } from "../stores/toast";
import { CustomSwitch } from "./ui/CustomSwitch";
import { Archive, Download, Film, Search } from "lucide-solid";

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
  const [deepRegex, setDeepRegex] = createSignal(true);
  const [includeBackgrounds, setIncludeBackgrounds] = createSignal(true);
  const [selected, setSelected] = createSignal<Set<string>>(new Set());

  const extractFsm = createEntityFsm<ExtractedItem[]>("media-extractor", [], "idle");

  const extract = async () => {
    extractFsm.transitionTo("loading", "Extracting media");
    try {
      const res = await apiPost<{ success: boolean; items?: ExtractedItem[]; error?: string }>(
        "/api/media/extract",
        {
          mode: mode(),
          url: urlInput(),
          html: htmlInput(),
          deep_regex: deepRegex(),
          include_backgrounds: includeBackgrounds(),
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

  const selectedItems = () => extractFsm.data().filter((i) => selected().has(i.id));

  const saveLocal = async () => {
    const list = selectedItems();
    if (!list.length) return;
    try {
      const res = await apiPost<{ saved: number; dir: string }>("/api/media/save-local", { items: list });
      toast.success(`Saved ${res.saved} file(s) to ${res.dir}`);
    } catch (e: any) {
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

  return (
    <div class="space-y-4">
      <div class="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800 pb-3">
        <div>
          <h2 class="text-lg font-bold text-white flex items-center gap-2">
            <Film class="w-5 h-5 text-emerald-400" />
            Media Extractor
          </h2>
          <p class="text-xs text-slate-400">Extract images, videos, and audio from any webpage URL or HTML</p>
        </div>

        <div class="flex gap-1 p-1 rounded-lg bg-slate-900 border border-slate-800 text-xs">
          <button
            onClick={() => setMode("url")}
            class={`px-3 py-1 rounded-md cursor-pointer ${mode() === "url" ? "bg-emerald-600 text-white" : "text-slate-400"}`}
          >
            Webpage URL
          </button>
          <button
            onClick={() => setMode("html")}
            class={`px-3 py-1 rounded-md cursor-pointer ${mode() === "html" ? "bg-emerald-600 text-white" : "text-slate-400"}`}
          >
            Paste HTML
          </button>
        </div>
      </div>

      <div class="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
        <Show
          when={mode() === "url"}
          fallback={
            <textarea
              rows={5}
              value={htmlInput()}
              onInput={(e) => setHtmlInput(e.currentTarget.value)}
              placeholder="Paste raw HTML source here..."
              class="w-full rounded-lg border border-slate-700 bg-slate-950 p-3 text-xs font-mono text-slate-200 focus:outline-none focus:border-emerald-500"
            />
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
              onClick={extract}
              disabled={extractFsm.status() === "loading"}
              class="px-4 py-2 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-xs font-semibold text-white flex items-center gap-1.5 cursor-pointer"
            >
              <Search class="w-4 h-4" />
              {extractFsm.status() === "loading" ? "Scanning..." : "Extract"}
            </button>
          </div>
        </Show>

        <div class="flex flex-wrap items-center justify-between gap-2 text-xs text-slate-300">
          <div class="flex gap-4">
            <CustomSwitch checked={deepRegex()} onChange={setDeepRegex} label="Deep Regex Scan" />
            <CustomSwitch checked={includeBackgrounds()} onChange={setIncludeBackgrounds} label="CSS Backgrounds" />
          </div>
          <Show when={mode() === "html"}>
            <button
              onClick={extract}
              disabled={extractFsm.status() === "loading"}
              class="px-4 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-xs font-semibold text-white cursor-pointer"
            >
              {extractFsm.status() === "loading" ? "Scanning..." : "Extract from HTML"}
            </button>
          </Show>
        </div>
      </div>

      <Show when={extractFsm.data().length > 0}>
        <div class="flex flex-wrap items-center justify-between gap-2">
          <span class="text-xs text-slate-400">
            Selected {selectedItems().length} / {extractFsm.data().length} items
          </span>
          <div class="flex gap-2">
            <button
              onClick={saveLocal}
              class="px-3 py-1.5 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-xs font-medium text-white flex items-center gap-1.5 cursor-pointer"
            >
              <Download class="w-3.5 h-3.5" />
              Save Local
            </button>
            <button
              onClick={downloadZip}
              class="px-3 py-1.5 rounded-lg border border-slate-700 bg-slate-800 hover:bg-slate-700 text-xs font-medium text-slate-200 flex items-center gap-1.5 cursor-pointer"
            >
              <Archive class="w-3.5 h-3.5" />
              Download ZIP
            </button>
          </div>
        </div>

        <div class="flex flex-wrap items-stretch gap-3">
          <For each={extractFsm.data()}>
            {(item) => {
              const isChecked = () => selected().has(item.id);
              return (
                <div
                  onClick={() => toggleItem(item.id)}
                  class={`flex-1 min-w-[170px] max-w-[240px] rounded-xl border p-2 cursor-pointer transition-colors ${
                    isChecked()
                      ? "border-emerald-500/70 bg-emerald-950/20"
                      : "border-slate-800 bg-slate-900/40 opacity-60"
                  }`}
                >
                  <div class="aspect-square rounded-lg bg-slate-950 overflow-hidden flex items-center justify-center mb-2">
                    <Show
                      when={item.type === "image"}
                      fallback={<span class="text-[10px] font-mono uppercase text-slate-400">{item.type}</span>}
                    >
                      <img
                        src={`/api/media/proxy?url=${encodeURIComponent(item.url)}`}
                        alt={item.filename}
                        class="w-full h-full object-cover"
                        loading="lazy"
                      />
                    </Show>
                  </div>
                  <p class="text-[11px] font-mono text-slate-200 truncate">{item.filename}</p>
                </div>
              );
            }}
          </For>
        </div>
      </Show>
    </div>
  );
}
