import { For, Show } from "solid-js";
import { getSourcePostUrl } from "../../stores/downloaderStore";
import { OrderNamingMode, PostGroup, PostSubGroup } from "../../types/downloader";
import { MediaItemCard } from "./MediaItemCard";
import { PlatformIcon } from "./PlatformLogos";
import {
  ArrowUpDown,
  Check,
  ChevronDown,
  ChevronRight,
  ChevronUp,
  ExternalLink,
  Film,
  Folder,
  GripVertical,
  Layers,
  ListOrdered,
  Merge,
  Palette,
  Pencil,
  Sparkles,
  Split,
  User,
  Volume2,
  X,
} from "lucide-solid";

interface PostGroupCardProps {
  group: PostGroup;
  totalGroupCount: number;
  includeAtSymbol: boolean;
  selectedIds: Set<string>;
  selectedVariants: Record<string, string>;
  audioExtractMap: Record<string, boolean>;
  mergeSelectedKeys: Set<string>;
  namingMode: OrderNamingMode;
  isEditing: boolean;
  editArtistName: string;
  editFolderName: string;
  collapsedSubGroups: Set<string>;
  draggedSubGroup: { groupKey: string; subGroupKey: string } | null;
  dragOverSubGroupKey: string | null;
  draggedItem: { groupKey: string; subGroupKey?: string; itemId: string } | null;
  dragOverItemId: string | null;
  onStartEdit: (group: PostGroup) => void;
  onCancelEdit: () => void;
  onChangeEditArtist: (v: string) => void;
  onChangeEditFolder: (v: string) => void;
  onSaveRename: (groupKey: string) => void;
  onToggleMergeSelect: (groupKey: string) => void;
  onCombineSelected: () => void;
  onUncombine: (groupKey: string) => void;
  onToggleSelectGroup: (group: PostGroup, select: boolean) => void;
  onSetAllToMp3: (groupKey: string) => void;
  onSetAllToVideo: (groupKey: string) => void;
  onSetNamingMode: (groupKey: string, mode: OrderNamingMode) => void;
  onReverseGroup: (groupKey: string, subGroupKey?: string) => void;
  onReverseSubGroups: (groupKey: string) => void;
  onToggleCollapseAll: (group: PostGroup, collapse: boolean) => void;
  onToggleCollapseSub: (groupKey: string, subKey: string) => void;
  onToggleSelectSub: (sub: PostSubGroup, select: boolean) => void;
  onMoveSubOffset: (groupKey: string, subKey: string, delta: -1 | 1) => void;
  onReorderSub: (groupKey: string, fromKey: string, toKey: string) => void;
  onDetachSub: (groupKey: string, subKey: string) => void;
  onSelectAuthor: (groupKey: string, handle: string) => void;
  onSetDraggedSub: (v: { groupKey: string; subGroupKey: string } | null) => void;
  onSetDragOverSub: (v: string | null) => void;
  onToggleSelectItem: (id: string) => void;
  onMoveItemOffset: (groupKey: string, itemId: string, delta: -1 | 1, subKey?: string) => void;
  onReorderItem: (groupKey: string, fromId: string, toId: string, subKey?: string) => void;
  onSetDraggedItem: (v: { groupKey: string; subGroupKey?: string; itemId: string } | null) => void;
  onSetDragOverItem: (v: string | null) => void;
  onSelectVariant: (id: string, url: string) => void;
  onToggleAudio: (id: string, checked: boolean) => void;
  onYouTubeFormat: (id: string, fmt: "mp4" | "mp3") => void;
}

export function PostGroupCard(props: PostGroupCardProps) {
  const g = () => props.group;
  const allSelected = () => g().items.length > 0 && g().items.every((i) => props.selectedIds.has(i.id));
  const someSelected = () => g().items.some((i) => props.selectedIds.has(i.id));
  const selectedCount = () => g().items.filter((i) => props.selectedIds.has(i.id)).length;
  const postUrl = () => (g().isCombined ? null : getSourcePostUrl(g().platform, g().postId, g().authorHandle));
  const authorLabel = () => (props.includeAtSymbol ? `@${g().authorHandle}` : g().authorHandle);
  const folderPreview = () =>
    g().postFolderName || (g().platform === "pixiv" ? g().title || g().postId : g().postId);
  const isMergeChecked = () => props.mergeSelectedKeys.has(g().groupKey);
  const canReorder = () => g().items.length > 1;
  const hasGroupVideos = () => g().items.some((i) => i.type === "video" || i.type === "gif" || i.platform === "youtube");
  const allSubCollapsed = () =>
    g().subGroups.every((sg) => props.collapsedSubGroups.has(`${g().groupKey}::${sg.subGroupKey}`));

  return (
    <div
      class={`rounded-2xl border bg-slate-900/90 shadow-xl overflow-hidden transition-all duration-200 ${
        isMergeChecked()
          ? "border-purple-500 ring-2 ring-purple-500/30"
          : g().isCombined
          ? "border-purple-500/40"
          : "border-slate-800 hover:border-slate-700/80"
      }`}
    >
      {/* Header Bar */}
      <div class="p-4 sm:p-5 border-b border-slate-800/80 bg-slate-950/60 flex flex-col md:flex-row md:items-center justify-between gap-4">
        <div class="space-y-1.5 min-w-0 flex-1">
          <div class="flex flex-wrap items-center gap-2">
            <Show
              when={g().isCombined}
              fallback={
                <span class="px-2.5 py-0.5 rounded-full text-[10px] font-bold uppercase tracking-wider bg-black/60 border border-white/10 flex items-center gap-1.5">
                  <PlatformIcon platform={g().platform} class="w-3 h-3" />
                  <span class="capitalize">{g().platform}</span>
                </span>
              }
            >
              <span class="px-2.5 py-0.5 rounded-full text-[10px] font-bold uppercase tracking-wider bg-purple-600/25 border border-purple-400/40 text-purple-200 flex items-center gap-1.5">
                <Merge class="w-3 h-3 text-purple-300" />
                <span>Combined ({g().sourceLinks.length} links)</span>
              </span>
            </Show>

            <Show
              when={g().isCombined}
              fallback={
                <Show when={postUrl()} fallback={<span class="font-mono text-xs text-slate-400">#{g().postId}</span>}>
                  <a
                    href={postUrl()!}
                    target="_blank"
                    rel="noopener noreferrer"
                    class="font-mono text-xs text-indigo-400 hover:text-indigo-300 hover:underline flex items-center gap-1"
                  >
                    <span>#{g().postId}</span>
                    <ExternalLink class="w-3 h-3" />
                  </a>
                </Show>
              }
            >
              <div class="flex flex-wrap items-center gap-1.5">
                <For each={g().sourceLinks}>
                  {(src) => (
                    <Show when={src.url} fallback={<span class="font-mono text-[10px] text-slate-400">#{src.postId}</span>}>
                      <a
                        href={src.url!}
                        target="_blank"
                        rel="noopener noreferrer"
                        class="px-1.5 py-0.5 rounded bg-slate-900 border border-slate-800 font-mono text-[10px] text-indigo-400 hover:text-indigo-300 flex items-center gap-1"
                      >
                        <PlatformIcon platform={src.platform} class="w-2.5 h-2.5" />
                        <span>#{src.postId}</span>
                      </a>
                    </Show>
                  )}
                </For>
              </div>
            </Show>

            <span class="px-2 py-0.5 rounded-full text-[10px] bg-slate-800/60 border border-slate-700/60 text-slate-300 font-medium inline-flex items-center gap-1">
              <Layers class="w-3 h-3 text-indigo-400" />
              {g().items.length} {g().items.length === 1 ? "item" : "items"}
            </span>

            <Show when={props.namingMode !== "off" && canReorder()}>
              <span class="px-2 py-0.5 rounded-full text-[10px] font-medium bg-indigo-500/15 text-indigo-300 border border-indigo-500/30 inline-flex items-center gap-1">
                <ListOrdered class="w-3 h-3" />
                {props.namingMode === "prefix" ? "01_name" : "01.ext"}
              </span>
            </Show>

            <Show when={g().originalAuthorHandle && g().authorHandle !== g().originalAuthorHandle}>
              <span class="px-2 py-0.5 rounded-full text-[10px] font-medium bg-emerald-500/10 text-emerald-400 border border-emerald-500/30">
                Credited Artist
              </span>
            </Show>
          </div>

          <h3 class="text-sm sm:text-base font-semibold text-white tracking-tight truncate" title={g().title}>
            {g().isCombined
              ? g().postFolderName || `Combined Collection (${g().items.length} items)`
              : g().title || `Post #${g().postId}`}
          </h3>
        </div>

        {/* Right Actions */}
        <div class="flex flex-wrap items-center gap-2 shrink-0 self-start md:self-center">
          <Show when={props.totalGroupCount >= 2}>
            <button
              type="button"
              onClick={() => props.onToggleMergeSelect(g().groupKey)}
              class={`flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg border text-xs font-medium cursor-pointer ${
                isMergeChecked()
                  ? "bg-purple-600/30 border-purple-400/70 text-purple-200"
                  : "bg-slate-900 border-slate-800 text-slate-400 hover:text-purple-300"
              }`}
            >
              <Merge class="w-3.5 h-3.5" />
              <span>{isMergeChecked() ? "Marked" : "Combine"}</span>
            </button>

            <Show when={isMergeChecked() && props.mergeSelectedKeys.size >= 2}>
              <button
                type="button"
                onClick={props.onCombineSelected}
                class="flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-purple-600 hover:bg-purple-500 text-white text-xs font-semibold cursor-pointer"
              >
                <Check class="w-3.5 h-3.5 stroke-[3]" />
                <span>Combine Now ({props.mergeSelectedKeys.size})</span>
              </button>
            </Show>
          </Show>

          <Show when={g().isCombined}>
            <button
              type="button"
              onClick={() => props.onUncombine(g().groupKey)}
              class="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg border border-rose-500/30 bg-rose-950/20 hover:bg-rose-950/40 text-rose-300 text-xs font-medium cursor-pointer"
            >
              <Split class="w-3.5 h-3.5" />
              <span>Split</span>
            </button>
          </Show>

          <button
            type="button"
            onClick={() => props.onToggleSelectGroup(g(), !allSelected())}
            class={`flex items-center gap-2 px-3 py-1.5 rounded-lg border text-xs font-medium cursor-pointer ${
              allSelected()
                ? "bg-indigo-600/20 border-indigo-500/50 text-indigo-300"
                : "bg-slate-900 border-slate-800 text-slate-300"
            }`}
          >
            <Check class="w-3.5 h-3.5" />
            <span>
              {allSelected() ? "All Selected" : someSelected() ? `Selected (${selectedCount()}/${g().items.length})` : "Select All"}
            </span>
          </button>

          <Show when={hasGroupVideos()}>
            <div class="flex items-center gap-1 border-l border-slate-800 pl-2">
              <button
                type="button"
                onClick={() => props.onSetAllToMp3(g().groupKey)}
                class="px-2 py-1 rounded bg-amber-950/25 hover:bg-amber-950/50 text-amber-400 text-[10px] font-medium flex items-center gap-1 border border-amber-500/30 cursor-pointer"
              >
                <Volume2 class="w-3 h-3" />
                MP3 All
              </button>
              <button
                type="button"
                onClick={() => props.onSetAllToVideo(g().groupKey)}
                class="px-2 py-1 rounded bg-slate-900 hover:bg-slate-800 text-slate-300 text-[10px] font-medium flex items-center gap-1 border border-slate-800 cursor-pointer"
              >
                <Film class="w-3 h-3 text-indigo-400" />
                Video
              </button>
            </div>
          </Show>
        </div>
      </div>

      {/* Save Folder, Rename, Ordering & Mention Toolbar */}
      <div class="px-4 sm:px-5 py-3 bg-slate-950/40 border-b border-slate-800/60 flex flex-wrap items-center justify-between gap-3 text-xs">
        <div class="flex flex-wrap items-center gap-2 min-w-0 flex-1">
          <span class="text-slate-400 font-medium flex items-center gap-1.5 text-[11px] shrink-0">
            <Folder class="w-3.5 h-3.5 text-indigo-400" />
            Save Folder:
          </span>

          <Show
            when={props.isEditing}
            fallback={
              <div class="flex items-center gap-2">
                <div class="flex items-center gap-1 font-mono text-[11px] bg-slate-900/90 border border-slate-800 rounded-lg px-2.5 py-1 text-slate-200">
                  <span class="text-indigo-400 font-semibold">{authorLabel()}</span>
                  <Show when={g().isCombined || g().platform === "pixiv" || g().items.length > 1}>
                    <span class="text-slate-600">/</span>
                    <span class="text-emerald-400 font-medium truncate max-w-[200px]" title={folderPreview()}>
                      {folderPreview()}
                    </span>
                  </Show>
                </div>
                <button
                  type="button"
                  onClick={() => props.onStartEdit(g())}
                  class="px-2 py-1 rounded hover:bg-slate-800 text-slate-400 hover:text-indigo-300 flex items-center gap-1 text-[11px] font-medium cursor-pointer"
                >
                  <Pencil class="w-3 h-3 text-indigo-400" />
                  <span>Rename Folder</span>
                </button>
              </div>
            }
          >
            <div class="flex flex-wrap items-center gap-2">
              <div class="flex items-center gap-1">
                <span class="text-slate-500 font-mono text-[11px]">@</span>
                <input
                  type="text"
                  value={props.editArtistName}
                  onInput={(e) => props.onChangeEditArtist(e.currentTarget.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") props.onSaveRename(g().groupKey);
                    if (e.key === "Escape") props.onCancelEdit();
                  }}
                  class="bg-slate-900 border border-slate-700 rounded px-2 py-1 text-xs text-white w-36 focus:outline-none focus:border-indigo-500"
                />
              </div>
              <Show when={g().isCombined || g().platform === "pixiv" || g().items.length > 1}>
                <div class="flex items-center gap-1">
                  <span class="text-slate-500 font-mono text-[11px]">/</span>
                  <input
                    type="text"
                    value={props.editFolderName}
                    onInput={(e) => props.onChangeEditFolder(e.currentTarget.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") props.onSaveRename(g().groupKey);
                      if (e.key === "Escape") props.onCancelEdit();
                    }}
                    placeholder="Subfolder / Title"
                    class="bg-slate-900 border border-slate-700 rounded px-2 py-1 text-xs text-white w-44 focus:outline-none focus:border-indigo-500"
                  />
                </div>
              </Show>
              <button
                type="button"
                onClick={() => props.onSaveRename(g().groupKey)}
                class="h-7 px-2.5 rounded bg-emerald-600 hover:bg-emerald-500 text-white text-[11px] flex items-center gap-1 cursor-pointer"
              >
                <Check class="w-3 h-3" />
                Save
              </button>
              <button
                type="button"
                onClick={props.onCancelEdit}
                class="h-7 px-2 rounded text-slate-400 hover:text-white cursor-pointer"
              >
                <X class="w-3 h-3" />
              </button>
            </div>
          </Show>
        </div>

        {/* File Order Controls */}
        <Show when={canReorder()}>
          <div class="flex flex-wrap items-center gap-2 shrink-0">
            <span class="text-[10px] text-slate-400 font-medium flex items-center gap-1">
              <ListOrdered class="w-3 h-3 text-purple-400" />
              File Order:
            </span>
            <div class="flex items-center rounded-lg bg-slate-950 border border-slate-800 p-0.5 text-[10px]">
              <For
                each={[
                  { id: "prefix" as const, label: "01_name" },
                  { id: "numeric" as const, label: "01.ext" },
                  { id: "off" as const, label: "Original" },
                ]}
              >
                {(opt) => (
                  <button
                    type="button"
                    onClick={() => props.onSetNamingMode(g().groupKey, opt.id)}
                    class={`px-2 py-0.5 rounded font-mono cursor-pointer ${
                      props.namingMode === opt.id ? "bg-purple-600 text-white font-semibold" : "text-slate-400 hover:text-white"
                    }`}
                  >
                    {opt.label}
                  </button>
                )}
              </For>
            </div>

            <button
              type="button"
              onClick={() =>
                g().isCombined ? props.onReverseSubGroups(g().groupKey) : props.onReverseGroup(g().groupKey)
              }
              class="px-2 py-1 rounded-lg bg-slate-900 hover:bg-slate-800 border border-slate-800 text-slate-400 hover:text-purple-300 text-[10px] font-medium flex items-center gap-1 cursor-pointer"
            >
              <ArrowUpDown class="w-3 h-3" />
              <span>{g().isCombined ? "Reverse Parts" : "Reverse"}</span>
            </button>

            <Show when={g().isCombined && g().subGroups.length > 1}>
              <button
                type="button"
                onClick={() => props.onToggleCollapseAll(g(), !allSubCollapsed())}
                class="px-2 py-1 rounded-lg bg-slate-900 hover:bg-slate-800 border border-slate-800 text-slate-400 hover:text-indigo-300 text-[10px] font-medium flex items-center gap-1 cursor-pointer"
              >
                <Show when={allSubCollapsed()} fallback={<ChevronUp class="w-3 h-3" />}>
                  <ChevronDown class="w-3 h-3" />
                </Show>
                <span>{allSubCollapsed() ? "Expand All" : "Collapse All"}</span>
              </button>
            </Show>
          </div>
        </Show>

        {/* Mention Quick Selectors */}
        <Show when={g().detectedHandles.length > 0}>
          <div class="flex flex-wrap items-center gap-1.5 shrink-0">
            <span class="text-[10px] text-amber-400 font-semibold uppercase flex items-center gap-1">
              <Sparkles class="w-3 h-3" />
              Mention:
            </span>
            <Show when={g().originalAuthorHandle}>
              <button
                type="button"
                onClick={() => props.onSelectAuthor(g().groupKey, g().originalAuthorHandle!)}
                class={`px-2 py-0.5 rounded text-[11px] flex items-center gap-1 border cursor-pointer ${
                  g().authorHandle === g().originalAuthorHandle
                    ? "bg-indigo-600 text-white border-indigo-500"
                    : "bg-slate-900 text-slate-400 border-slate-800"
                }`}
              >
                <User class="w-2.5 h-2.5" />
                @{g().originalAuthorHandle} (Poster)
              </button>
            </Show>
            <For each={g().detectedHandles}>
              {(h) => {
                const chosen = () => g().authorHandle.toLowerCase() === h.toLowerCase();
                return (
                  <button
                    type="button"
                    onClick={() => props.onSelectAuthor(g().groupKey, h)}
                    class={`px-2 py-0.5 rounded text-[11px] flex items-center gap-1 border cursor-pointer ${
                      chosen()
                        ? "bg-emerald-600 text-white border-emerald-500 font-semibold"
                        : "bg-slate-900 text-emerald-400 border-emerald-500/30"
                    }`}
                  >
                    <Palette class="w-2.5 h-2.5" />
                    @{h}
                  </button>
                );
              }}
            </For>
          </div>
        </Show>
      </div>

      {/* Full Text */}
      <Show when={g().fullText && !g().isCombined}>
        <div class="px-4 sm:px-5 py-2.5 bg-slate-950/20 border-b border-slate-800/40">
          <div class="text-[11px] text-slate-300 leading-relaxed max-h-20 overflow-y-auto whitespace-pre-wrap select-text">
            {g().fullText}
          </div>
        </div>
      </Show>

      {/* Media Body */}
      <div class="p-4 sm:p-5">
        <Show
          when={g().isCombined}
          fallback={
            <div class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-3">
              <For each={g().items}>
                {(item, idx) => (
                  <MediaItemCard
                    item={item}
                    groupKey={g().groupKey}
                    localIdx={idx()}
                    localTotal={g().items.length}
                    globalIdx={idx()}
                    groupTotal={g().items.length}
                    namingMode={props.namingMode}
                    isSelected={props.selectedIds.has(item.id)}
                    selectedVariant={props.selectedVariants[item.id]}
                    extractAudio={!!props.audioExtractMap[item.id]}
                    draggedItem={props.draggedItem}
                    dragOverItemId={props.dragOverItemId}
                    onToggleSelect={props.onToggleSelectItem}
                    onMoveOffset={props.onMoveItemOffset}
                    onReorderItem={props.onReorderItem}
                    onDragStart={props.onSetDraggedItem}
                    onDragOver={props.onSetDragOverItem}
                    onSelectVariant={props.onSelectVariant}
                    onToggleAudio={props.onToggleAudio}
                    onYouTubeFormat={props.onYouTubeFormat}
                  />
                )}
              </For>
            </div>
          }
        >
          <div class="space-y-4">
            <For each={g().subGroups}>
              {(sg, sgIdx) => {
                const isCollapsed = () => props.collapsedSubGroups.has(`${g().groupKey}::${sg.subGroupKey}`);
                const sgAllSel = () => sg.items.every((i) => props.selectedIds.has(i.id));
                const padW = () => (g().items.length >= 100 ? 3 : 2);
                const rangeLabel = () => {
                  const s = String(sg.startIndex + 1).padStart(padW(), "0");
                  const e = String(sg.startIndex + sg.items.length).padStart(padW(), "0");
                  return sg.items.length === 1 ? `File #${s}` : `Files #${s}–#${e}`;
                };

                return (
                  <div
                    onDragOver={(e) => {
                      if (!props.draggedSubGroup || props.draggedSubGroup.groupKey !== g().groupKey) return;
                      e.preventDefault();
                      props.onSetDragOverSub(sg.subGroupKey);
                    }}
                    onDrop={(e) => {
                      if (!props.draggedSubGroup || props.draggedSubGroup.groupKey !== g().groupKey) return;
                      e.preventDefault();
                      if (props.draggedSubGroup.subGroupKey !== sg.subGroupKey) {
                        props.onReorderSub(g().groupKey, props.draggedSubGroup.subGroupKey, sg.subGroupKey);
                      }
                      props.onSetDraggedSub(null);
                      props.onSetDragOverSub(null);
                    }}
                    class={`rounded-xl border overflow-hidden ${
                      props.dragOverSubGroupKey === sg.subGroupKey
                        ? "border-purple-400 ring-2 ring-purple-400/50 bg-purple-950/15"
                        : "border-slate-800/90 bg-slate-950/50"
                    }`}
                  >
                    <div
                      draggable={g().subGroups.length > 1}
                      onDragStart={() =>
                        props.onSetDraggedSub({ groupKey: g().groupKey, subGroupKey: sg.subGroupKey })
                      }
                      onDragEnd={() => {
                        props.onSetDraggedSub(null);
                        props.onSetDragOverSub(null);
                      }}
                      class="px-3.5 py-2.5 bg-slate-900/80 border-b border-slate-800/80 flex flex-wrap items-center justify-between gap-2 select-none"
                    >
                      <div class="flex items-center gap-2 min-w-0 flex-1">
                        <Show when={g().subGroups.length > 1}>
                          <GripVertical class="w-4 h-4 text-purple-300/80 cursor-grab shrink-0" />
                        </Show>
                        <button
                          type="button"
                          onClick={() => props.onToggleCollapseSub(g().groupKey, sg.subGroupKey)}
                          class="p-1 rounded hover:bg-slate-800 text-slate-400 hover:text-white cursor-pointer"
                        >
                          <Show when={isCollapsed()} fallback={<ChevronDown class="w-4 h-4" />}>
                            <ChevronRight class="w-4 h-4" />
                          </Show>
                        </button>
                        <span class="px-2 py-0.5 rounded-md bg-purple-600/25 border border-purple-500/40 font-mono text-[10px] font-bold text-purple-200">
                          Part #{String(sgIdx() + 1).padStart(2, "0")}
                        </span>
                        <span class="text-xs font-semibold text-white truncate">{sg.title}</span>
                        <span class="px-1.5 py-0.5 rounded bg-emerald-500/10 border border-emerald-500/30 text-emerald-300 font-mono text-[10px]">
                          {rangeLabel()}
                        </span>
                      </div>

                      <div class="flex items-center gap-1.5 shrink-0">
                        <Show when={g().subGroups.length > 1}>
                          <button
                            type="button"
                            disabled={sgIdx() === 0}
                            onClick={() => props.onMoveSubOffset(g().groupKey, sg.subGroupKey, -1)}
                            class="w-6 h-6 flex items-center justify-center rounded bg-slate-950 border border-slate-800 text-slate-300 disabled:opacity-25 cursor-pointer"
                          >
                            <ChevronUp class="w-3.5 h-3.5" />
                          </button>
                          <button
                            type="button"
                            disabled={sgIdx() === g().subGroups.length - 1}
                            onClick={() => props.onMoveSubOffset(g().groupKey, sg.subGroupKey, 1)}
                            class="w-6 h-6 flex items-center justify-center rounded bg-slate-950 border border-slate-800 text-slate-300 disabled:opacity-25 cursor-pointer"
                          >
                            <ChevronDown class="w-3.5 h-3.5" />
                          </button>
                        </Show>
                        <Show when={sg.items.length > 1}>
                          <button
                            type="button"
                            onClick={() => props.onReverseGroup(g().groupKey, sg.subGroupKey)}
                            class="px-2 py-1 rounded bg-slate-950 border border-slate-800 text-[10px] text-slate-300 cursor-pointer"
                          >
                            Reverse
                          </button>
                        </Show>
                        <button
                          type="button"
                          onClick={() => props.onToggleSelectSub(sg, !sgAllSel())}
                          class="px-2 py-1 rounded bg-slate-950 border border-slate-800 text-[10px] text-slate-300 cursor-pointer"
                        >
                          {sgAllSel() ? "Selected" : "Select"}
                        </button>
                        <button
                          type="button"
                          onClick={() => props.onDetachSub(g().groupKey, sg.subGroupKey)}
                          class="w-6 h-6 flex items-center justify-center rounded bg-slate-950 border border-slate-800 text-slate-400 hover:text-rose-300 cursor-pointer"
                        >
                          <X class="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </div>

                    <Show when={!isCollapsed()}>
                      <div class="p-3 sm:p-4 grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-3">
                        <For each={sg.items}>
                          {(item, localIdx) => (
                            <MediaItemCard
                              item={item}
                              groupKey={g().groupKey}
                              subGroupKey={sg.subGroupKey}
                              localIdx={localIdx()}
                              localTotal={sg.items.length}
                              globalIdx={sg.startIndex + localIdx()}
                              groupTotal={g().items.length}
                              namingMode={props.namingMode}
                              isSelected={props.selectedIds.has(item.id)}
                              selectedVariant={props.selectedVariants[item.id]}
                              extractAudio={!!props.audioExtractMap[item.id]}
                              draggedItem={props.draggedItem}
                              dragOverItemId={props.dragOverItemId}
                              onToggleSelect={props.onToggleSelectItem}
                              onMoveOffset={props.onMoveItemOffset}
                              onReorderItem={props.onReorderItem}
                              onDragStart={props.onSetDraggedItem}
                              onDragOver={props.onSetDragOverItem}
                              onSelectVariant={props.onSelectVariant}
                              onToggleAudio={props.onToggleAudio}
                              onYouTubeFormat={props.onYouTubeFormat}
                            />
                          )}
                        </For>
                      </div>
                    </Show>
                  </div>
                );
              }}
            </For>
          </div>
        </Show>
      </div>
    </div>
  );
}
