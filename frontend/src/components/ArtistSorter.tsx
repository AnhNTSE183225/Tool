import { createSignal, For, onMount, Show } from "solid-js";
import { apiGet, apiPost } from "../api/client";
import { toast } from "../stores/toast";
import { Check, FolderSync, Play, RefreshCw } from "lucide-solid";

interface Category {
  id: string;
  name: string;
  path: string;
  exists: boolean;
}

interface ScanItem {
  source_folder: string;
  file_count: number;
  thumbnail_url: string | null;
  is_video: boolean;
  matched: boolean;
  category_id: string | null;
  target_folder: string | null;
  match_reason: string | null;
}

export function ArtistSorter() {
  const [processingDir, setProcessingDir] = createSignal("");
  const [categories, setCategories] = createSignal<Category[]>([]);
  const [items, setItems] = createSignal<ScanItem[]>([]);
  const [loading, setLoading] = createSignal(false);
  const [logs, setLogs] = createSignal<string[]>([]);

  const loadConfigAndScan = async () => {
    setLoading(true);
    try {
      const cfg = await apiGet<{ processing_dir: string; categories: Category[] }>("/api/artists/config");
      setProcessingDir(cfg.processing_dir);
      setCategories(cfg.categories);
      const scan = await apiGet<{ items: ScanItem[] }>("/api/artists/scan");
      setItems(scan.items);
    } catch (e: any) {
      toast.error(e.message);
    } finally {
      setLoading(false);
    }
  };

  onMount(loadConfigAndScan);

  const updateItem = (idx: number, patch: Partial<ScanItem>) => {
    setItems((prev) => prev.map((it, i) => (i === idx ? { ...it, ...patch } : it)));
  };

  const runProcess = async (dryRun: boolean) => {
    const moves = items()
      .filter((i) => i.category_id)
      .map((i) => ({
        source_folder: i.source_folder,
        category_id: i.category_id!,
        target_folder: i.target_folder || i.source_folder,
        action: "move",
      }));

    if (!moves.length) {
      toast.info("Assign at least one folder category first");
      return;
    }

    try {
      const res = await apiPost<{ processed_folders: number; logs: string[] }>("/api/artists/process", {
        moves,
        dry_run: dryRun,
      });
      setLogs(res.logs);
      toast.success(dryRun ? "Dry run complete" : `Processed ${res.processed_folders} folder(s)`);
      if (!dryRun) loadConfigAndScan();
    } catch (e: any) {
      toast.error(e.message);
    }
  };

  return (
    <div class="space-y-4">
      <div class="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800 pb-3">
        <div>
          <h2 class="text-lg font-bold text-white flex items-center gap-2">
            <FolderSync class="w-5 h-5 text-purple-400" />
            Artist Sorter & Matcher
          </h2>
          <p class="text-xs text-slate-400 font-mono">Staging: {processingDir() || "..."}</p>
        </div>

        <div class="flex gap-2">
          <button
            onClick={loadConfigAndScan}
            disabled={loading()}
            class="px-3 py-1.5 rounded-lg border border-slate-700 bg-slate-800 hover:bg-slate-700 text-xs text-slate-200 flex items-center gap-1.5 cursor-pointer"
          >
            <RefreshCw class={`w-3.5 h-3.5 ${loading() ? "animate-spin" : ""}`} />
            Rescan
          </button>
          <button
            onClick={() => runProcess(true)}
            class="px-3 py-1.5 rounded-lg border border-slate-700 bg-slate-800 hover:bg-slate-700 text-xs text-slate-200 cursor-pointer"
          >
            Dry Run
          </button>
          <button
            onClick={() => runProcess(false)}
            class="px-4 py-1.5 rounded-lg bg-purple-600 hover:bg-purple-500 text-xs font-semibold text-white flex items-center gap-1.5 cursor-pointer"
          >
            <Play class="w-3.5 h-3.5" />
            Execute Moves
          </button>
        </div>
      </div>

      <Show when={logs().length > 0}>
        <div class="rounded-xl border border-slate-800 bg-slate-950 p-3 max-h-40 overflow-y-auto font-mono text-[11px] text-slate-300 space-y-0.5">
          <For each={logs()}>{(l) => <div>{l}</div>}</For>
        </div>
      </Show>

      <div class="flex flex-wrap items-stretch gap-3">
        <For each={items()}>
          {(item, idx) => (
            <div class="flex-1 min-w-[260px] max-w-[340px] rounded-xl border border-slate-800 bg-slate-900/50 p-3 space-y-2.5 text-xs">
              <div class="flex items-center gap-3">
                <div class="w-14 h-14 rounded-lg bg-slate-950 overflow-hidden shrink-0 flex items-center justify-center">
                  <Show when={item.thumbnail_url} fallback={<span class="text-[9px] text-slate-500">NO IMG</span>}>
                    <img src={item.thumbnail_url!} alt={item.source_folder} class="w-full h-full object-cover" />
                  </Show>
                </div>
                <div class="min-w-0 flex-1">
                  <div class="font-semibold text-white truncate">{item.source_folder}</div>
                  <div class="text-[11px] text-slate-400">{item.file_count} files</div>
                  <Show when={item.matched}>
                    <div class="text-[10px] text-emerald-400 flex items-center gap-1 mt-0.5">
                      <Check class="w-3 h-3" />
                      {item.match_reason}
                    </div>
                  </Show>
                </div>
              </div>

              <div class="grid grid-cols-2 gap-2">
                <select
                  value={item.category_id || ""}
                  onChange={(e) => updateItem(idx(), { category_id: e.currentTarget.value || null })}
                  class="rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-[11px] text-slate-200"
                >
                  <option value="">Skip / Unassigned</option>
                  <For each={categories()}>
                    {(cat) => <option value={cat.id}>{cat.name}</option>}
                  </For>
                </select>
                <input
                  type="text"
                  value={item.target_folder || item.source_folder}
                  onInput={(e) => updateItem(idx(), { target_folder: e.currentTarget.value })}
                  class="rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-[11px] text-slate-200 font-mono"
                />
              </div>
            </div>
          )}
        </For>
      </div>
    </div>
  );
}
