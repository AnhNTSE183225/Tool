import { Show } from "solid-js";
import { computeOrderedFilename } from "../../stores/downloaderStore";
import { OrderNamingMode, UnifiedMediaItem } from "../../types/downloader";
import { CustomSelect } from "../ui/CustomSelect";
import { CustomSwitch } from "../ui/CustomSwitch";
import { Check, ChevronLeft, ChevronRight, Film, GripVertical, Image as ImageIcon } from "lucide-solid";

interface MediaItemCardProps {
  item: UnifiedMediaItem;
  groupKey: string;
  subGroupKey?: string;
  localIdx: number;
  localTotal: number;
  globalIdx: number;
  groupTotal: number;
  namingMode: OrderNamingMode;
  isSelected: boolean;
  selectedVariant: string | undefined;
  extractAudio: boolean;
  draggedItem: { groupKey: string; subGroupKey?: string; itemId: string } | null;
  dragOverItemId: string | null;
  onToggleSelect: (id: string) => void;
  onMoveOffset: (groupKey: string, itemId: string, delta: -1 | 1, subGroupKey?: string) => void;
  onReorderItem: (groupKey: string, fromId: string, toId: string, subGroupKey?: string) => void;
  onDragStart: (val: { groupKey: string; subGroupKey?: string; itemId: string } | null) => void;
  onDragOver: (id: string | null) => void;
  onSelectVariant: (id: string, url: string) => void;
  onToggleAudio: (id: string, checked: boolean) => void;
  onYouTubeFormat: (id: string, fmt: "mp4" | "mp3") => void;
}

export function MediaItemCard(props: MediaItemCardProps) {
  const canReorder = () => props.localTotal > 1;
  const isDraggingThis = () => props.draggedItem?.itemId === props.item.id;
  const isDragOverThis = () =>
    props.dragOverItemId === props.item.id &&
    props.draggedItem !== null &&
    props.draggedItem.groupKey === props.groupKey &&
    (props.draggedItem.subGroupKey || "") === (props.subGroupKey || "") &&
    props.draggedItem.itemId !== props.item.id;

  const isYtMp3 = () =>
    props.item.platform === "youtube" &&
    (props.selectedVariant === "mp3" || props.item.selected_variant_url === "mp3" || props.extractAudio);

  const displayFilename = () => {
    let base = props.item.original_filename || props.item.filename;
    if (props.item.platform === "youtube") {
      base = isYtMp3() ? base.replace(/\.mp4$/i, ".mp3") : base.replace(/\.mp3$/i, ".mp4");
    }
    return computeOrderedFilename(base, props.globalIdx, props.groupTotal, props.namingMode);
  };

  const padWidth = () => (props.groupTotal >= 100 ? 3 : 2);

  return (
    <div
      draggable={canReorder()}
      onDragStart={(e) => {
        if (!canReorder()) return;
        e.stopPropagation();
        props.onDragStart({ groupKey: props.groupKey, subGroupKey: props.subGroupKey, itemId: props.item.id });
        if (e.dataTransfer) {
          e.dataTransfer.effectAllowed = "move";
          e.dataTransfer.setData("text/plain", props.item.id);
        }
      }}
      onDragOver={(e) => {
        const d = props.draggedItem;
        if (!d || d.groupKey !== props.groupKey || (d.subGroupKey || "") !== (props.subGroupKey || "")) return;
        e.preventDefault();
        e.stopPropagation();
        if (props.dragOverItemId !== props.item.id) props.onDragOver(props.item.id);
      }}
      onDragLeave={(e) => {
        e.stopPropagation();
        if (props.dragOverItemId === props.item.id) props.onDragOver(null);
      }}
      onDrop={(e) => {
        const d = props.draggedItem;
        if (!d || d.groupKey !== props.groupKey || (d.subGroupKey || "") !== (props.subGroupKey || "")) return;
        e.preventDefault();
        e.stopPropagation();
        if (d.itemId !== props.item.id) {
          props.onReorderItem(props.groupKey, d.itemId, props.item.id, props.subGroupKey);
        }
        props.onDragStart(null);
        props.onDragOver(null);
      }}
      onDragEnd={(e) => {
        e.stopPropagation();
        props.onDragStart(null);
        props.onDragOver(null);
      }}
      onClick={() => props.onToggleSelect(props.item.id)}
      class={`group relative rounded-xl border overflow-hidden cursor-pointer transition-all duration-200 bg-slate-950 ${
        isDraggingThis()
          ? "opacity-40 scale-95 border-purple-400"
          : isDragOverThis()
          ? "border-purple-400 ring-2 ring-purple-400/70 scale-[1.02]"
          : props.isSelected
          ? "border-indigo-500 ring-2 ring-indigo-500/30"
          : "border-slate-800/80 hover:border-slate-700 opacity-70 hover:opacity-100"
      }`}
    >
      <div class="relative aspect-square w-full bg-slate-950 flex items-center justify-center overflow-hidden">
        <Show
          when={props.item.preview_url}
          fallback={
            <div class="flex flex-col items-center gap-1 text-slate-500">
              <Show when={props.item.type === "video"} fallback={<ImageIcon class="w-7 h-7 text-slate-400" />}>
                <Film class="w-7 h-7 text-slate-400" />
              </Show>
              <span class="text-[10px] font-mono uppercase">{props.item.type}</span>
            </div>
          }
        >
          <img
            src={props.item.preview_url}
            alt={props.item.title || displayFilename()}
            draggable={false}
            class="w-full h-full object-cover group-hover:scale-105 transition-transform duration-300 select-none"
            loading="lazy"
          />
        </Show>

        <div class="absolute top-2 right-2">
          <div
            class={`w-5 h-5 rounded flex items-center justify-center transition-colors shadow-md ${
              props.isSelected ? "bg-indigo-600 text-white" : "bg-black/60 border border-white/30 text-transparent"
            }`}
          >
            <Check class="w-3 h-3 stroke-[3]" />
          </div>
        </div>

        <div class="absolute bottom-2 left-2 flex items-center gap-1 px-1.5 py-0.5 rounded bg-black/80 backdrop-blur-sm text-[10px] font-mono text-slate-200 border border-white/15">
          <Show when={canReorder()}>
            <GripVertical class="w-3 h-3 text-purple-300 cursor-grab" />
          </Show>
          <span>#{String(props.globalIdx + 1).padStart(padWidth(), "0")}</span>
        </div>

        <Show when={canReorder()}>
          <div
            class="absolute bottom-2 right-2 flex items-center gap-0.5 bg-black/80 backdrop-blur-sm rounded border border-white/15 p-0.5"
            onClick={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              disabled={props.localIdx === 0}
              onClick={() => props.onMoveOffset(props.groupKey, props.item.id, -1, props.subGroupKey)}
              class="w-5 h-5 flex items-center justify-center rounded text-slate-200 hover:bg-purple-600/80 disabled:opacity-25 cursor-pointer"
              title="Move earlier"
            >
              <ChevronLeft class="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              disabled={props.localIdx === props.localTotal - 1}
              onClick={() => props.onMoveOffset(props.groupKey, props.item.id, 1, props.subGroupKey)}
              class="w-5 h-5 flex items-center justify-center rounded text-slate-200 hover:bg-purple-600/80 disabled:opacity-25 cursor-pointer"
              title="Move later"
            >
              <ChevronRight class="w-3.5 h-3.5" />
            </button>
          </div>
        </Show>

        <Show when={props.item.type !== "photo"}>
          <div class="absolute top-2 left-2 px-1.5 py-0.5 rounded text-[9px] font-bold uppercase tracking-wider bg-rose-600/90 text-white">
            {props.item.type}
          </div>
        </Show>
      </div>

      <div class="p-2 space-y-1.5 bg-slate-900" onClick={(e) => e.stopPropagation()}>
        <div
          class={`text-[10px] font-mono truncate ${
            props.namingMode !== "off" && props.groupTotal > 1 ? "text-emerald-300 font-medium" : "text-slate-400"
          }`}
          title={displayFilename()}
        >
          {displayFilename()}
        </div>

        <Show
          when={props.item.platform === "youtube"}
          fallback={
            <>
              <Show when={(props.item.variants?.length ?? 0) > 1}>
                <CustomSelect
                  value={props.selectedVariant || props.item.variants![0].url}
                  options={props.item.variants!.map((v) => ({ value: v.url, label: v.quality }))}
                  onChange={(val) => props.onSelectVariant(props.item.id, val)}
                  class="w-full"
                />
              </Show>
              <Show when={props.item.type === "video" || props.item.type === "gif"}>
                <div class="pt-0.5">
                  <CustomSwitch
                    checked={props.extractAudio}
                    onChange={(chk) => props.onToggleAudio(props.item.id, chk)}
                    label="MP3 Audio"
                  />
                </div>
              </Show>
            </>
          }
        >
          <div class="flex rounded bg-slate-950 p-0.5 border border-slate-800">
            <button
              type="button"
              onClick={() => props.onYouTubeFormat(props.item.id, "mp4")}
              class={`flex-1 py-1 px-1.5 text-[10px] font-medium rounded cursor-pointer ${
                !isYtMp3() ? "bg-indigo-600 text-white font-semibold" : "text-slate-400 hover:text-slate-200"
              }`}
            >
              MP4 Video
            </button>
            <button
              type="button"
              onClick={() => props.onYouTubeFormat(props.item.id, "mp3")}
              class={`flex-1 py-1 px-1.5 text-[10px] font-medium rounded cursor-pointer ${
                isYtMp3() ? "bg-amber-600 text-white font-semibold" : "text-slate-400 hover:text-slate-200"
              }`}
            >
              MP3 Audio
            </button>
          </div>
        </Show>
      </div>
    </div>
  );
}
