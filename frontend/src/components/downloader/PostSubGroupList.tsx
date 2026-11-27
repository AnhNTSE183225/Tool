import { For, Show } from "solid-js";
import { OrderNamingMode, PostGroup, PostSubGroup } from "../../types/downloader";
import { MediaItemCard } from "./MediaItemCard";
import { ChevronDown, ChevronRight, ChevronUp, GripVertical, X } from "lucide-solid";

interface PostSubGroupListProps {
  group: PostGroup;
  selectedIds: Set<string>;
  selectedVariants: Record<string, string>;
  audioExtractMap: Record<string, boolean>;
  namingMode: OrderNamingMode;
  collapsedSubGroups: Set<string>;
  draggedSubGroup: { groupKey: string; subGroupKey: string } | null;
  dragOverSubGroupKey: string | null;
  draggedItem: { groupKey: string; subGroupKey?: string; itemId: string } | null;
  dragOverItemId: string | null;
  onToggleCollapseSub: (groupKey: string, subKey: string) => void;
  onToggleSelectSub: (sub: PostSubGroup, select: boolean) => void;
  onMoveSubOffset: (groupKey: string, subKey: string, delta: -1 | 1) => void;
  onReorderSub: (groupKey: string, fromKey: string, toKey: string) => void;
  onDetachSub: (groupKey: string, subKey: string) => void;
  onReverseGroup: (groupKey: string, subGroupKey?: string) => void;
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

export function PostSubGroupList(props: PostSubGroupListProps) {
  const g = () => props.group;

  return (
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
  );
}
