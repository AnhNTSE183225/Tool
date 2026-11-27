import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { apiDelete, apiDownloadBlob, apiGet, apiPost } from "../api/client";
import { toast } from "../stores/toast";
import { Archive, CheckCircle2, Download, Globe, History, LogIn, Search, Trash2 } from "lucide-solid";

interface MediaItem {
  id: string;
  platform: string;
  post_id: string;
  author_name: string;
  author_handle: string;
  title: string;
  type: string;
  url: string;
  preview_url?: string;
  filename: string;
  total_media_in_post?: number;
}

interface ProviderStatus {
  provider: string;
  name: string;
  status: string;
  is_logged_in: boolean;
  message: string;
  needs_action: boolean;
}

interface HistoryItem {
  id: number;
  platform: string;
  author: string;
  title: string;
  file_path: string;
  created_at?: string;
}

export function UnifiedDownloader() {
  const [urlInput, setUrlInput] = createSignal("");
  const [folderMode, setFolderMode] = createSignal("smart");
  const [includeAt, setIncludeAt] = createSignal(false);
  const [extractAudio, setExtractAudio] = createSignal(false);
  const [inspecting, setInspecting] = createSignal(false);
  const [items, setItems] = createSignal<MediaItem[]>([]);
  const [selected, setSelected] = createSignal<Set<string>>(new Set());
  const [providers, setProviders] = createSignal<Record<string, ProviderStatus>>({});
  const [showHistory, setShowHistory] = createSignal(false);
  const [history, setHistory] = createSignal<HistoryItem[]>([]);
  const [loginBusy, setLoginBusy] = createSignal<string | null>(null);

  let loginPollTimer: number | undefined;

  const refreshProviders = async () => {
    try {
      const res = await apiGet<Record<string, ProviderStatus>>("/api/auth/providers-status");
      setProviders(res);
    } catch {}
  };

  const loadHistory = async () => {
    try {
      const res = await apiGet<{ items: HistoryItem[] }>("/api/downloader/history");
      setHistory(res.items || []);
    } catch {}
  };

  onMount(() => {
    refreshProviders();
    onCleanup(() => {
      if (loginPollTimer) window.clearInterval(loginPollTimer);
    });
  });

  const inspect = async () => {
    const urls = urlInput()
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (!urls.length) return;
    setInspecting(true);
    try {
      const res = await apiPost<{ success: boolean; items: MediaItem[]; errors?: string[] }>(
        "/api/downloader/inspect",
        { urls }
      );
      if (res.items && res.items.length) {
        setItems(res.items);
        setSelected(new Set(res.items.map((i) => i.id)));
        toast.success(`Found ${res.items.length} media item(s)`);
      } else {
        toast.error(res.errors?.[0] || "No media found");
      }
    } catch (e: any) {
      toast.error(e.message);
    } finally {
      setInspecting(false);
    }
  };

  const toggleItem = (id: string) => {
    const next = new Set(selected());
    if (next.has(id)) next.delete(id);
    else next.add(id);
    setSelected(next);
  };

  const selectedItems = () =>
    items()
      .filter((i) => selected().has(i.id))
      .map((i) => ({ ...i, extract_audio: extractAudio() }));

  const downloadLocal = async () => {
    const list = selectedItems();
    if (!list.length) return;
    try {
      await apiPost("/api/downloader/download-local", {
        items: list,
        folder_mode: folderMode(),
        include_at_symbol: includeAt(),
      });
      toast.success("Background download started!");
    } catch (e: any) {
      toast.error(e.message);
    }
  };

  const downloadZip = async () => {
    const list = selectedItems();
    if (!list.length) return;
    try {
      await apiDownloadBlob(
        "/api/downloader/download-zip",
        { items: list, folder_mode: folderMode(), include_at_symbol: includeAt() },
        "tools_suite_media.zip"
      );
      toast.success("ZIP downloaded!");
    } catch (e: any) {
      toast.error(e.message);
    }
  };

  const launchBrowserLogin = async (platform: string) => {
    setLoginBusy(platform);
    try {
      const res = await apiPost<{ success: boolean; message: string }>(
        `/api/auth/launch-login/${platform}`
      );
      toast.info(res.message);
      loginPollTimer = window.setInterval(async () => {
        if (document.hidden) return;
        const st = await apiGet<{ status: string; message: string }>(
          `/api/auth/login-status/${platform}`
        );
        if (st.status === "success" || st.status === "error" || st.status === "cancelled") {
          window.clearInterval(loginPollTimer);
          setLoginBusy(null);
          if (st.status === "success") {
            toast.success(st.message);
            refreshProviders();
          } else {
            toast.error(st.message);
          }
        }
      }, 1500);
    } catch (e: any) {
      setLoginBusy(null);
      toast.error(e.message);
    }
  };

  const clearCookie = async (platform: string) => {
    await apiDelete(`/api/auth/cookie/${platform}`);
    toast.info(`Cleared ${platform.toUpperCase()} cookie`);
    refreshProviders();
  };

  const authProviders = () => ["x", "pixiv", "inkbunny", "furaffinity"].map((k) => providers()[k]).filter(Boolean);

  return (
    <div class="space-y-4">
      <div class="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800 pb-3">
        <div>
          <h2 class="text-lg font-bold text-white flex items-center gap-2">
            <Download class="w-5 h-5 text-indigo-400" />
            Unified Downloader
          </h2>
          <p class="text-xs text-slate-400">X, Pixiv, TikTok, Inkbunny, FurAffinity & YouTube</p>
        </div>

        <button
          onClick={() => {
            const next = !showHistory();
            setShowHistory(next);
            if (next) loadHistory();
          }}
          class="px-3 py-1.5 rounded-lg border border-slate-700 bg-slate-800 hover:bg-slate-700 text-xs text-slate-200 flex items-center gap-1.5 cursor-pointer"
        >
          <History class="w-3.5 h-3.5 text-indigo-400" />
          {showHistory() ? "Hide History" : "Download History"}
        </button>
      </div>

      {/* Provider Auth Status Cards (Dynamic flex-stretch grid) */}
      <div class="flex flex-wrap items-stretch gap-2.5">
        <For each={authProviders()}>
          {(p) => (
            <div class="flex-1 min-w-[210px] rounded-xl border border-slate-800 bg-slate-900/50 p-3 flex items-center justify-between gap-2 text-xs">
              <div class="min-w-0">
                <div class="font-semibold text-white flex items-center gap-1.5">
                  <Globe class="w-3.5 h-3.5 text-slate-400 shrink-0" />
                  <span>{p.name}</span>
                  <Show when={p.is_logged_in}>
                    <CheckCircle2 class="w-3.5 h-3.5 text-emerald-400 shrink-0" />
                  </Show>
                </div>
                <p class="text-[10px] text-slate-400 truncate mt-0.5">{p.message}</p>
              </div>
              <div class="flex items-center gap-1 shrink-0">
                <button
                  onClick={() => launchBrowserLogin(p.provider)}
                  disabled={loginBusy() === p.provider}
                  class="px-2 py-1 rounded-md bg-indigo-600/80 hover:bg-indigo-500 text-[10px] font-medium text-white flex items-center gap-1 cursor-pointer"
                >
                  <LogIn class="w-3 h-3" />
                  {loginBusy() === p.provider ? "Waiting..." : "Login"}
                </button>
                <Show when={p.is_logged_in}>
                  <button
                    onClick={() => clearCookie(p.provider)}
                    class="p-1 rounded-md text-slate-400 hover:text-rose-400 cursor-pointer"
                    title="Clear Cookie"
                  >
                    <Trash2 class="w-3.5 h-3.5" />
                  </button>
                </Show>
              </div>
            </div>
          )}
        </For>
      </div>

      <Show when={showHistory()}>
        <div class="rounded-xl border border-slate-800 bg-slate-900/60 p-3 max-h-60 overflow-y-auto space-y-1.5">
          <For each={history()}>
            {(h) => (
              <div class="flex items-center justify-between text-[11px] border-b border-slate-800/60 pb-1">
                <span class="px-1.5 py-0.5 rounded bg-slate-800 text-indigo-300 font-mono uppercase text-[9px]">
                  {h.platform}
                </span>
                <span class="text-slate-300 truncate flex-1 mx-2">{h.title || h.file_path}</span>
                <span class="text-slate-500 font-mono text-[10px]">{h.author}</span>
              </div>
            )}
          </For>
        </div>
      </Show>

      {/* URL Input & Controls */}
      <div class="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3">
        <textarea
          rows={3}
          value={urlInput()}
          onInput={(e) => setUrlInput(e.currentTarget.value)}
          placeholder="Paste one or more URLs (one per line): X, Pixiv, TikTok, Inkbunny, FurAffinity, YouTube..."
          class="w-full rounded-lg border border-slate-700 bg-slate-950 p-3 text-xs text-slate-100 focus:outline-none focus:border-indigo-500"
        />

        <div class="flex flex-wrap items-center justify-between gap-3 text-xs">
          <div class="flex flex-wrap items-center gap-3 text-slate-300">
            <select
              value={folderMode()}
              onChange={(e) => setFolderMode(e.currentTarget.value)}
              class="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs text-slate-200"
            >
              <option value="smart">Folder: Smart</option>
              <option value="author">Folder: Author</option>
              <option value="author_post">Folder: Author / Post</option>
              <option value="flat">Folder: Flat</option>
            </select>

            <label class="flex items-center gap-1.5 cursor-pointer">
              <input type="checkbox" checked={includeAt()} onChange={(e) => setIncludeAt(e.currentTarget.checked)} />
              Include @ prefix
            </label>
            <label class="flex items-center gap-1.5 cursor-pointer">
              <input type="checkbox" checked={extractAudio()} onChange={(e) => setExtractAudio(e.currentTarget.checked)} />
              Extract MP3
            </label>
          </div>

          <button
            onClick={inspect}
            disabled={inspecting()}
            class="px-4 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-xs font-semibold text-white flex items-center gap-1.5 cursor-pointer"
          >
            <Search class="w-4 h-4" />
            {inspecting() ? "Inspecting..." : "Inspect URLs"}
          </button>
        </div>
      </div>

      {/* Results */}
      <Show when={items().length > 0}>
        <div class="flex flex-wrap items-center justify-between gap-2">
          <span class="text-xs text-slate-400">
            Selected {selectedItems().length} / {items().length} items
          </span>
          <div class="flex gap-2">
            <button
              onClick={downloadLocal}
              class="px-3 py-1.5 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-xs font-medium text-white flex items-center gap-1.5 cursor-pointer"
            >
              <Download class="w-3.5 h-3.5" />
              Download Local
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
          <For each={items()}>
            {(item) => {
              const isChecked = () => selected().has(item.id);
              return (
                <div
                  onClick={() => toggleItem(item.id)}
                  class={`flex-1 min-w-[190px] max-w-[260px] rounded-xl border p-2.5 cursor-pointer transition-colors ${
                    isChecked()
                      ? "border-indigo-500/70 bg-indigo-950/20"
                      : "border-slate-800 bg-slate-900/40 opacity-60"
                  }`}
                >
                  <div class="aspect-square rounded-lg bg-slate-950 overflow-hidden flex items-center justify-center mb-2">
                    <Show
                      when={item.preview_url}
                      fallback={<span class="text-[10px] font-mono text-slate-500 uppercase">{item.type}</span>}
                    >
                      <img src={item.preview_url} alt={item.filename} class="w-full h-full object-cover" loading="lazy" />
                    </Show>
                  </div>
                  <div class="text-[11px] font-semibold text-white truncate">{item.author_handle}</div>
                  <div class="text-[10px] font-mono text-slate-400 truncate">{item.filename}</div>
                </div>
              );
            }}
          </For>
        </div>
      </Show>
    </div>
  );
}
