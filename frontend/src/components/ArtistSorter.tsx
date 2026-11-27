import { For, onMount, Show } from "solid-js";
import { createArtistSorterStore } from "../stores/artistSorterStore";
import { ArtistFolderViews } from "./artist/ArtistFolderViews";
import { ArtistModals } from "./artist/ArtistModals";
import {
  AlertCircle,
  Eye,
  FolderOpen,
  FolderSync,
  FolderTree,
  LayoutGrid,
  List as ListIcon,
  RotateCw,
  Search,
  SlidersHorizontal,
} from "lucide-solid";

function dotClass(id: string, color?: string): string {
  const c = (color || "").toLowerCase();
  if (id === "fake" || c === "purple") return "bg-purple-400";
  if (id === "real" || c === "emerald" || c === "green") return "bg-emerald-400";
  if (c === "amber") return "bg-amber-400";
  if (c === "rose") return "bg-rose-400";
  return "bg-blue-400";
}

export function ArtistSorter() {
  const store = createArtistSorterStore();

  onMount(() => {
    store.fetchConfig();
  });

  return (
    <div class="space-y-6">
      {/* Top Banner Card */}
      <div class="flex flex-col md:flex-row md:items-center justify-between gap-4 bg-slate-900/90 border border-slate-800 rounded-2xl p-5 shadow-xl">
        <div class="flex items-center gap-3 min-w-0">
          <div class="w-10 h-10 rounded-xl bg-gradient-to-tr from-purple-600 via-pink-600 to-rose-600 flex items-center justify-center shadow-lg shadow-purple-500/20 shrink-0">
            <FolderSync class="w-5 h-5 text-white" />
          </div>
          <div class="min-w-0">
            <h2 class="text-lg sm:text-xl font-bold tracking-tight text-white flex flex-wrap items-center gap-2">
              <span>Artist Sorter &amp; Matcher</span>
              <span class="px-2 py-0.5 rounded-full text-[11px] font-medium bg-purple-500/10 text-purple-400 border border-purple-500/20">
                Interactive Pipeline
              </span>
            </h2>
            <p class="text-xs text-slate-400">
              Categorize downloaded author folders into archive targets with smart alias matching and recursive merging
            </p>
          </div>
        </div>

        <div class="flex flex-wrap items-center gap-2.5 shrink-0">
          <button
            type="button"
            onClick={() => store.setActiveModal("processingDir")}
            class="h-9 px-3 rounded-lg border border-slate-800 bg-slate-950/60 hover:bg-slate-800 text-xs text-slate-300 flex items-center gap-2 cursor-pointer max-w-[260px]"
            title={store.processingDir()}
          >
            <FolderOpen class="w-3.5 h-3.5 text-blue-400 shrink-0" />
            <span class="font-mono text-[11px] truncate">{store.processingDir()}</span>
          </button>

          <button
            type="button"
            onClick={() => store.setActiveModal("categories")}
            class="h-9 px-3 rounded-lg border border-slate-800 bg-slate-950/60 hover:bg-slate-800 text-xs text-slate-200 flex items-center gap-2 cursor-pointer"
          >
            <SlidersHorizontal class="w-3.5 h-3.5 text-purple-400" />
            <span>Categories ({store.categories().length})</span>
          </button>

          <button
            type="button"
            onClick={() => store.handleScan()}
            disabled={store.scanFsm.status() === "loading"}
            class="h-9 px-3.5 rounded-lg bg-purple-600 hover:bg-purple-500 disabled:opacity-50 text-white text-xs font-semibold shadow-lg shadow-purple-600/20 flex items-center gap-2 cursor-pointer"
          >
            <Show
              when={store.scanFsm.status() === "loading"}
              fallback={<FolderTree class="w-3.5 h-3.5" />}
            >
              <RotateCw class="w-3.5 h-3.5 animate-spin" />
            </Show>
            <span>Scan Processing Folder</span>
          </button>
        </div>
      </div>

      {/* Missing directory alert */}
      <Show when={!store.processingDirExists()}>
        <div class="rounded-xl border border-amber-500/30 bg-amber-950/20 px-4 py-3 flex flex-wrap items-center justify-between gap-2 text-xs text-amber-300">
          <div class="flex items-center gap-2">
            <AlertCircle class="w-4 h-4 shrink-0" />
            <span>
              Processing directory does not exist: <code class="font-mono">{store.processingDir()}</code>
            </span>
          </div>
          <button
            type="button"
            onClick={() => store.setActiveModal("processingDir")}
            class="px-2.5 py-1 rounded-md bg-amber-500/20 hover:bg-amber-500/30 text-amber-200 font-medium cursor-pointer"
          >
            Update Path
          </button>
        </div>
      </Show>

      {/* Target Categories Overview Strip */}
      <div class="grid grid-cols-1 sm:grid-cols-2 md:grid-cols-3 gap-3">
        <For each={store.categories()}>
          {(cat) => (
            <div class="border border-slate-800 bg-slate-900/60 rounded-xl p-3 flex items-center justify-between gap-2">
              <div class="space-y-0.5 min-w-0">
                <span class="text-xs font-semibold text-white flex items-center gap-1.5">
                  <span class={`w-2 h-2 rounded-full shrink-0 ${dotClass(cat.id, cat.color)}`} />
                  <span class="truncate">{cat.name}</span>
                </span>
                <p class="text-[11px] font-mono text-slate-400 truncate" title={cat.path}>
                  {cat.path}
                </p>
              </div>
              <span
                class={`px-2 py-0.5 rounded-full text-[10px] border shrink-0 ${
                  cat.exists
                    ? "bg-emerald-500/10 text-emerald-400 border-emerald-500/20"
                    : "bg-amber-500/10 text-amber-400 border-amber-500/20"
                }`}
              >
                {cat.exists ? "Available" : "Not Found"}
              </span>
            </div>
          )}
        </For>
      </div>

      {/* Main Content */}
      <Show
        when={store.scanFsm.data().length > 0}
        fallback={
          <div class="rounded-2xl border border-slate-800 bg-slate-900/40 text-center py-12 px-4 space-y-3">
            <div class="w-12 h-12 rounded-2xl bg-purple-500/10 text-purple-400 flex items-center justify-center mx-auto">
              <FolderTree class="w-6 h-6" />
            </div>
            <h3 class="text-base font-semibold text-white">No Folders Scanned Yet</h3>
            <p class="text-xs text-slate-400 max-w-sm mx-auto">
              Click "Scan Processing Folder" above to inspect author folders in{" "}
              <code class="text-purple-400 font-mono">{store.processingDir()}</code>.
            </p>
            <button
              type="button"
              onClick={() => store.handleScan()}
              disabled={store.scanFsm.status() === "loading"}
              class="mt-2 inline-flex items-center gap-1.5 px-4 py-2 rounded-lg bg-purple-600 hover:bg-purple-500 disabled:opacity-50 text-white text-xs font-semibold cursor-pointer"
            >
              <Show
                when={store.scanFsm.status() === "loading"}
                fallback={<FolderTree class="w-3.5 h-3.5" />}
              >
                <RotateCw class="w-3.5 h-3.5 animate-spin" />
              </Show>
              Scan Now
            </button>
          </div>
        }
      >
        <div class="rounded-2xl border border-slate-800 bg-slate-900/60 overflow-hidden shadow-xl">
          {/* Toolbar */}
          <div class="p-4 border-b border-slate-800 flex flex-col lg:flex-row lg:items-center justify-between gap-4">
            <div class="flex flex-wrap items-center gap-3">
              <h3 class="text-sm font-semibold text-white">
                Found {store.scanFsm.data().length} Author Folders
              </h3>
              <div class="relative">
                <Search class="w-3.5 h-3.5 text-slate-500 absolute left-2.5 top-2.5" />
                <input
                  type="text"
                  placeholder="Filter artist folders..."
                  value={store.searchFilter()}
                  onInput={(e) => store.setSearchFilter(e.currentTarget.value)}
                  class="h-8 pl-8 pr-3 rounded-lg border border-slate-800 bg-slate-950 text-xs text-slate-200 w-48 sm:w-64 focus:outline-none focus:border-purple-500"
                />
              </div>
            </div>

            <div class="flex flex-wrap items-center gap-1.5">
              <button
                type="button"
                onClick={() => store.autoSelectAllMatched()}
                class="h-8 px-2.5 rounded-lg text-[11px] text-slate-400 hover:text-white hover:bg-slate-800 cursor-pointer"
              >
                Auto-Select Matched
              </button>
              <For each={store.categories()}>
                {(c) => (
                  <button
                    type="button"
                    onClick={() => store.setAllToCategory(c.id)}
                    class="h-8 px-2.5 rounded-lg text-[11px] text-slate-400 hover:text-white hover:bg-slate-800 cursor-pointer"
                  >
                    All to {c.id.toUpperCase()}
                  </button>
                )}
              </For>
              <button
                type="button"
                onClick={() => store.skipAllUnmatched()}
                class="h-8 px-2.5 rounded-lg text-[11px] text-slate-400 hover:text-rose-400 hover:bg-slate-800 cursor-pointer"
              >
                Skip Unmatched
              </button>

              <div class="flex items-center border border-slate-800 rounded-lg p-0.5 bg-slate-950 ml-1">
                <button
                  type="button"
                  onClick={() => store.setViewMode("grid")}
                  class={`p-1.5 rounded text-xs transition-colors cursor-pointer ${
                    store.viewMode() === "grid"
                      ? "bg-slate-800 text-purple-400 shadow-sm"
                      : "text-slate-400 hover:text-white"
                  }`}
                  title="Grid View (Large artwork cards)"
                >
                  <LayoutGrid class="w-3.5 h-3.5" />
                </button>
                <button
                  type="button"
                  onClick={() => store.setViewMode("list")}
                  class={`p-1.5 rounded text-xs transition-colors cursor-pointer ${
                    store.viewMode() === "list"
                      ? "bg-slate-800 text-purple-400 shadow-sm"
                      : "text-slate-400 hover:text-white"
                  }`}
                  title="List View (Compact row layout)"
                >
                  <ListIcon class="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          </div>

          <ArtistFolderViews store={store} />

          {/* Bottom Execution Bar */}
          <div class="flex flex-col sm:flex-row items-center justify-between gap-4 p-4 border-t border-slate-800 bg-slate-950/40">
            <span class="text-xs text-slate-400">
              Review categorization decisions above before executing sync and move.
            </span>

            <div class="flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={() => store.runProcess(true)}
                disabled={store.processFsm.status() === "active" || store.scanFsm.data().length === 0}
                class="h-9 px-3.5 rounded-lg border border-slate-800 hover:bg-slate-800 disabled:opacity-50 text-xs text-slate-300 flex items-center gap-1.5 cursor-pointer"
              >
                <Eye class="w-3.5 h-3.5 text-blue-400" />
                <span>Preview Move (Dry Run)</span>
              </button>

              <button
                type="button"
                onClick={() => store.runProcess(false)}
                disabled={store.processFsm.status() === "active" || store.scanFsm.data().length === 0}
                class="h-9 px-4 rounded-lg bg-purple-600 hover:bg-purple-500 disabled:opacity-50 text-white text-xs font-semibold flex items-center gap-1.5 shadow-lg shadow-purple-600/20 cursor-pointer"
              >
                <FolderSync class="w-3.5 h-3.5" />
                <span>Execute Sync &amp; Move</span>
              </button>
            </div>
          </div>
        </div>
      </Show>

      <ArtistModals store={store} />
    </div>
  );
}
