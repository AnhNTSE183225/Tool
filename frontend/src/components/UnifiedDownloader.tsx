import { createSignal, For, onMount, Show } from "solid-js";
import { apiGet } from "../api/client";
import { createDownloaderStore } from "../stores/downloaderStore";
import { refreshProviders } from "../stores/providers";
import { AuthPlatformId, HistoryItemDTO } from "../types/downloader";
import { CombineDock } from "./downloader/CombineDock";
import { CookieModal } from "./downloader/CookieModal";
import { DownloadJobsPanel } from "./downloader/DownloadJobsPanel";
import { PlatformIcon } from "./downloader/PlatformLogos";
import { PostGroupCard } from "./downloader/PostGroupCard";
import { ProviderStatusBar } from "./downloader/ProviderStatusBar";
import { CustomSelect } from "./ui/CustomSelect";
import { CustomSwitch } from "./ui/CustomSwitch";
import {
  Archive,
  Download,
  Film,
  FolderOpen,
  FolderTree,
  History,
  Merge,
  RefreshCw,
  RotateCw,
  Search,
  Volume2,
} from "lucide-solid";

interface UnifiedDownloaderProps {
  downloadDir?: string;
  onOpenLocationModal?: () => void;
}

const FOLDER_MODE_OPTIONS = [
  { value: "smart", label: "Smart (Author / [Post ID])" },
  { value: "author", label: "Author Only (author/file)" },
  { value: "author_post", label: "Author + Post (author/id/file)" },
  { value: "flat", label: "Flat (All in target root)" },
];

export function UnifiedDownloader(props: UnifiedDownloaderProps) {
  const store = createDownloaderStore();
  const [cookieOpen, setCookieOpen] = createSignal(false);
  const [cookiePlatform, setCookiePlatform] = createSignal<AuthPlatformId>("x");
  const [showHistory, setShowHistory] = createSignal(false);
  const [history, setHistory] = createSignal<HistoryItemDTO[]>([]);

  onMount(() => {
    refreshProviders(false);
    store.startAdaptiveProgressPolling();
  });

  const openCookieModal = (plat: AuthPlatformId) => {
    setCookiePlatform(plat);
    setCookieOpen(true);
  };

  const toggleHistory = async () => {
    const next = !showHistory();
    setShowHistory(next);
    if (next) {
      const res = await apiGet<{ items: HistoryItemDTO[] }>("/api/downloader/history").catch(() => ({
        items: [],
      }));
      setHistory(res.items || []);
    }
  };

  return (
    <div class={`space-y-5 ${store.mergeSelectedKeys().size > 0 ? "pb-24" : ""}`}>
      {/* Header Card */}
      <div class="flex flex-col md:flex-row md:items-center justify-between gap-4 bg-slate-900/90 border border-slate-800 rounded-2xl p-5 shadow-xl">
        <div class="flex items-center gap-3">
          <div class="w-10 h-10 rounded-xl bg-gradient-to-tr from-blue-600 via-indigo-600 to-purple-600 flex items-center justify-center shadow-lg">
            <Download class="w-5 h-5 text-white" />
          </div>
          <div>
            <h2 class="text-lg font-bold tracking-tight text-white flex flex-wrap items-center gap-2">
              <span>Unified Downloader</span>
              <span class="text-[11px] font-medium px-2 py-0.5 rounded-full bg-indigo-500/10 text-indigo-300 border border-indigo-500/20">
                X + Pixiv + TikTok + Inkbunny + FurAffinity + YouTube
              </span>
            </h2>
            <p class="text-xs text-slate-400">
              Multi-platform media inspection, post grouping, 2-level reordering, and automated folder sorting
            </p>
          </div>
        </div>

        <div class="flex flex-wrap items-center gap-2">
          <Show when={props.onOpenLocationModal}>
            <button
              type="button"
              onClick={props.onOpenLocationModal}
              class="h-9 px-3 rounded-lg border border-slate-800 bg-slate-950/70 hover:bg-slate-800 text-xs text-slate-300 flex items-center gap-2 cursor-pointer"
            >
              <FolderOpen class="w-3.5 h-3.5 text-blue-400" />
              <span class="max-w-[140px] truncate">{props.downloadDir || "Downloads"}</span>
            </button>
          </Show>

          <button
            type="button"
            onClick={toggleHistory}
            class="h-9 px-3 rounded-lg border border-slate-800 bg-slate-950/70 hover:bg-slate-800 text-xs text-slate-300 flex items-center gap-1.5 cursor-pointer"
          >
            <History class="w-3.5 h-3.5 text-indigo-400" />
            <span>{showHistory() ? "Hide History" : "History"}</span>
          </button>

          <button
            type="button"
            onClick={() => refreshProviders(true)}
            class="h-9 w-9 rounded-lg border border-slate-800 bg-slate-950/70 hover:bg-slate-800 text-slate-400 hover:text-white flex items-center justify-center cursor-pointer"
            title="Re-check provider sessions"
          >
            <RefreshCw class="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {/* 6 Provider Cards + Active Login Banner */}
      <ProviderStatusBar onOpenCookieModal={openCookieModal} />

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

      {/* URL Input & Folder Organization */}
      <div class="rounded-2xl border border-slate-800 bg-slate-900/60 p-5 space-y-4">
        <div class="space-y-2">
          <div class="flex flex-wrap items-center justify-between gap-2 text-xs text-slate-400">
            <span class="font-medium text-slate-300">
              Paste URLs or Post Links <span class="text-slate-500 font-normal">(One per line or space-separated)</span>
            </span>
          </div>
          <textarea
            rows={3}
            value={store.inputText()}
            onInput={(e) => store.setInputText(e.currentTarget.value)}
            placeholder="https://x.com/...  https://www.pixiv.net/artworks/...  https://inkbunny.net/s/...  https://www.furaffinity.net/view/..."
            class="w-full rounded-lg border border-slate-800 bg-slate-950 p-3 font-mono text-xs text-slate-100 focus:outline-none focus:border-indigo-500"
          />
        </div>

        <div class="flex flex-wrap items-center justify-between gap-4">
          <div class="flex items-center gap-2.5">
            <button
              type="button"
              onClick={() => store.inspect()}
              disabled={store.inspectFsm.status() === "loading" || !store.inputText().trim()}
              class="h-9 px-4 rounded-lg bg-indigo-600 hover:bg-indigo-500 disabled:opacity-40 text-xs font-medium text-white flex items-center gap-2 cursor-pointer"
            >
              <Show
                when={store.inspectFsm.status() === "loading"}
                fallback={
                  <>
                    <Search class="w-3.5 h-3.5" />
                    <span>Extract & Inspect</span>
                  </>
                }
              >
                <RotateCw class="w-3.5 h-3.5 animate-spin" />
                <span>Extracting Media...</span>
              </Show>
            </button>

            <Show when={store.items().length > 0}>
              <button
                type="button"
                onClick={() => store.clearResults()}
                class="h-9 px-3 rounded-lg text-xs text-slate-400 hover:text-rose-400 cursor-pointer"
              >
                Clear Results
              </button>
            </Show>
          </div>

          <div class="flex flex-wrap items-center gap-4 text-xs bg-slate-950/80 px-4 py-2 rounded-xl border border-slate-800/80">
            <div class="flex items-center gap-2">
              <FolderTree class="w-3.5 h-3.5 text-indigo-400" />
              <span class="text-slate-400">Author Folder:</span>
              <CustomSelect
                value={store.folderMode()}
                options={FOLDER_MODE_OPTIONS}
                onChange={store.setFolderMode}
              />
            </div>

            <CustomSwitch
              checked={store.includeAtSymbol()}
              onChange={store.setIncludeAtSymbol}
              label="Include '@'"
            />

            <div class="flex items-center gap-2">
              <span class="text-slate-400">Subfolder:</span>
              <input
                type="text"
                placeholder="Optional (e.g. Processing)"
                value={store.subfolder()}
                onInput={(e) => store.setSubfolder(e.currentTarget.value)}
                class="bg-slate-900 border border-slate-800 rounded-md px-2 py-1 text-xs text-slate-200 w-36 font-mono focus:outline-none focus:border-indigo-500"
              />
            </div>
          </div>
        </div>
      </div>

      {/* Persistent Background Download Jobs Tracker */}
      <DownloadJobsPanel
        status={store.downloadFsm.status()}
        progress={store.downloadFsm.data()}
        onCancelJob={store.handleCancelJob}
        onClearJobs={store.handleClearJobs}
      />

      {/* Results Toolbar & Post Groups */}
      <Show when={store.items().length > 0}>
        <div class="space-y-4">
          <div class="flex flex-col lg:flex-row lg:items-center justify-between gap-3 bg-slate-900/60 border border-slate-800 p-3 rounded-xl">
            <div class="flex flex-wrap items-center gap-1.5">
              <button
                type="button"
                onClick={() => store.setPlatformFilter("all")}
                class={`h-8 px-3 rounded-lg text-xs font-medium cursor-pointer ${
                  store.platformFilter() === "all" ? "bg-indigo-600 text-white" : "text-slate-400 hover:text-white"
                }`}
              >
                All ({store.counts().all})
              </button>
              <For each={["x", "pixiv", "tiktok", "inkbunny", "furaffinity", "youtube"]}>
                {(plat) => (
                  <Show when={(store.counts()[plat] || 0) > 0}>
                    <button
                      type="button"
                      onClick={() => store.setPlatformFilter(plat)}
                      class={`h-8 px-2.5 rounded-lg text-xs font-medium flex items-center gap-1.5 cursor-pointer ${
                        store.platformFilter() === plat
                          ? "bg-slate-700 text-white"
                          : "text-slate-400 hover:text-white"
                      }`}
                    >
                      <PlatformIcon platform={plat} class="w-3 h-3" />
                      <span class="capitalize">{plat}</span>
                      <span>({store.counts()[plat]})</span>
                    </button>
                  </Show>
                )}
              </For>
            </div>

            <div class="flex flex-wrap items-center gap-2">
              <div class="flex items-center gap-1 border-r border-slate-800 pr-2">
                <button
                  type="button"
                  onClick={() => store.selectAll()}
                  class="h-8 px-2 text-[11px] text-slate-400 hover:text-white cursor-pointer"
                >
                  Select All
                </button>
                <button
                  type="button"
                  onClick={() => store.invertSelection()}
                  class="h-8 px-2 text-[11px] text-slate-400 hover:text-white cursor-pointer"
                >
                  Invert
                </button>
                <button
                  type="button"
                  onClick={() => store.clearSelection()}
                  class="h-8 px-2 text-[11px] text-slate-400 hover:text-white cursor-pointer"
                >
                  Clear
                </button>
              </div>

              <Show when={store.postGroups().length >= 2}>
                <div class="flex items-center gap-1 border-r border-slate-800 pr-2">
                  <Show
                    when={store.mergeSelectedKeys().size >= 2}
                    fallback={
                      <button
                        type="button"
                        onClick={() => store.handleCombineGroups(store.postGroups().map((g) => g.groupKey))}
                        class="h-8 px-2.5 rounded-lg border border-purple-500/40 text-purple-300 hover:bg-purple-950/40 text-[11px] font-medium flex items-center gap-1.5 cursor-pointer"
                      >
                        <Merge class="w-3.5 h-3.5" />
                        Combine All ({store.postGroups().length})
                      </button>
                    }
                  >
                    <button
                      type="button"
                      onClick={() => store.handleCombineGroups(Array.from(store.mergeSelectedKeys()))}
                      class="h-8 px-2.5 rounded-lg bg-purple-600 hover:bg-purple-500 text-white text-[11px] font-medium flex items-center gap-1.5 cursor-pointer"
                    >
                      <Merge class="w-3.5 h-3.5" />
                      Combine Selected ({store.mergeSelectedKeys().size})
                    </button>
                  </Show>
                </div>
              </Show>

              <Show when={store.hasVideos()}>
                <div class="flex items-center gap-1 border-r border-slate-800 pr-2">
                  <button
                    type="button"
                    onClick={() => store.handleSetAllToMp3()}
                    class="h-8 px-2.5 rounded-lg border border-amber-500/40 text-amber-400 hover:bg-amber-950/30 text-[11px] font-medium flex items-center gap-1 cursor-pointer"
                  >
                    <Volume2 class="w-3.5 h-3.5" />
                    All to MP3
                  </button>
                  <button
                    type="button"
                    onClick={() => store.handleSetAllToVideo()}
                    class="h-8 px-2.5 rounded-lg text-slate-400 hover:text-white text-[11px] flex items-center gap-1 cursor-pointer"
                  >
                    <Film class="w-3.5 h-3.5 text-indigo-400" />
                    All to Video
                  </button>
                </div>
              </Show>

              <button
                type="button"
                onClick={() => store.handleDownloadLocal()}
                disabled={store.selectedIds().size === 0}
                class="h-8 px-3 rounded-lg bg-emerald-600 hover:bg-emerald-500 disabled:opacity-40 text-xs font-medium text-white flex items-center gap-1.5 cursor-pointer"
              >
                <Download class="w-3.5 h-3.5" />
                <span>
                  {store.downloadFsm.status() === "active"
                    ? `Queue Download (${store.selectedIds().size})`
                    : `Download (${store.selectedIds().size})`}
                </span>
              </button>

              <button
                type="button"
                onClick={() => store.handleDownloadZip()}
                disabled={store.downloadFsm.status() === "active" || store.selectedIds().size === 0}
                class="h-8 px-3 rounded-lg border border-slate-800 text-slate-300 hover:bg-slate-800 disabled:opacity-40 text-xs flex items-center gap-1.5 cursor-pointer"
              >
                <Archive class="w-3.5 h-3.5 text-amber-400" />
                <span>ZIP Bundle</span>
              </button>
            </div>
          </div>

          <div class="space-y-6">
            <For each={store.postGroups()}>
              {(group) => (
                <PostGroupCard
                  group={group}
                  totalGroupCount={store.postGroups().length}
                  includeAtSymbol={store.includeAtSymbol()}
                  selectedIds={store.selectedIds()}
                  selectedVariants={store.selectedVariants()}
                  audioExtractMap={store.audioExtractMap()}
                  mergeSelectedKeys={store.mergeSelectedKeys()}
                  namingMode={store.groupNamingMode()[group.groupKey] || "off"}
                  isEditing={store.editingPostKey() === group.groupKey}
                  editArtistName={store.editArtistName()}
                  editFolderName={store.editFolderName()}
                  collapsedSubGroups={store.collapsedSubGroups()}
                  draggedSubGroup={store.draggedSubGroup()}
                  dragOverSubGroupKey={store.dragOverSubGroupKey()}
                  draggedItem={store.draggedItem()}
                  dragOverItemId={store.dragOverItemId()}
                  onStartEdit={(grp) => {
                    store.setEditingPostKey(grp.groupKey);
                    store.setEditArtistName(grp.authorHandle);
                    store.setEditFolderName(
                      grp.postFolderName || (grp.platform === "pixiv" ? grp.title : grp.postId)
                    );
                  }}
                  onCancelEdit={() => store.setEditingPostKey(null)}
                  onChangeEditArtist={store.setEditArtistName}
                  onChangeEditFolder={store.setEditFolderName}
                  onSaveRename={store.handleSaveRename}
                  onToggleMergeSelect={store.toggleMergeSelect}
                  onCombineSelected={() => store.handleCombineGroups(Array.from(store.mergeSelectedKeys()))}
                  onUncombine={store.handleUncombineGroup}
                  onToggleSelectGroup={store.toggleSelectGroup}
                  onSetAllToMp3={store.handleSetAllToMp3}
                  onSetAllToVideo={store.handleSetAllToVideo}
                  onSetNamingMode={(gk, mode) => store.setGroupNamingMode((prev) => ({ ...prev, [gk]: mode }))}
                  onReverseGroup={store.handleReverseGroupOrder}
                  onReverseSubGroups={store.handleReverseSubGroupsOrder}
                  onToggleCollapseAll={store.toggleCollapseAllSubGroups}
                  onToggleCollapseSub={store.toggleCollapseSubGroup}
                  onToggleSelectSub={store.toggleSelectSubGroup}
                  onMoveSubOffset={store.handleMoveSubGroupByOffset}
                  onReorderSub={store.handleReorderSubGroup}
                  onDetachSub={store.handleDetachSubGroup}
                  onSelectAuthor={store.handleSelectAuthor}
                  onSetDraggedSub={store.setDraggedSubGroup}
                  onSetDragOverSub={store.setDragOverSubGroupKey}
                  onToggleSelectItem={store.toggleSelect}
                  onMoveItemOffset={store.handleMoveItemByOffset}
                  onReorderItem={store.handleReorderItem}
                  onSetDraggedItem={store.setDraggedItem}
                  onSetDragOverItem={store.setDragOverItemId}
                  onSelectVariant={(id, url) => store.setSelectedVariants((prev) => ({ ...prev, [id]: url }))}
                  onToggleAudio={(id, chk) => store.setAudioExtractMap((prev) => ({ ...prev, [id]: chk }))}
                  onYouTubeFormat={store.setYouTubeItemFormat}
                />
              )}
            </For>
          </div>
        </div>
      </Show>

      <CombineDock
        markedKeys={store.mergeSelectedKeys()}
        groups={store.postGroups()}
        onClear={() => store.setMergeSelectedKeys(new Set<string>())}
        onCombine={store.handleCombineGroups}
      />

      <CookieModal
        open={cookieOpen()}
        platform={cookiePlatform()}
        onClose={() => setCookieOpen(false)}
      />
    </div>
  );
}
