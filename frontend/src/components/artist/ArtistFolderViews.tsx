import { For, Match, Show, Switch } from "solid-js";
import { ArtistSorterStore } from "../../stores/artistSorterStore";
import { ArtistCategory, ProcessingFolderItem } from "../../types/artistSorter";
import {
  AlertCircle,
  ArrowRight,
  CheckCircle2,
  Eye,
  Film,
  Image as ImageIcon,
  Play,
} from "lucide-solid";

function activeCatButtonClass(cat: ArtistCategory): string {
  const c = (cat.color || "").toLowerCase();
  if (cat.id === "fake" || c === "purple") return "bg-purple-600 text-white shadow-sm shadow-purple-600/30";
  if (cat.id === "real" || c === "emerald" || c === "green") return "bg-emerald-600 text-white shadow-sm shadow-emerald-600/30";
  if (c === "amber") return "bg-amber-600 text-white shadow-sm shadow-amber-600/30";
  if (c === "rose") return "bg-rose-600 text-white shadow-sm shadow-rose-600/30";
  return "bg-blue-600 text-white shadow-sm shadow-blue-600/30";
}

interface ArtistFolderViewsProps {
  store: ArtistSorterStore;
}

export function ArtistFolderViews(props: ArtistFolderViewsProps) {
  const getAssign = (item: ProcessingFolderItem) =>
    props.store.assignments()[item.source_folder] || {
      category_id: item.suggested_category,
      target_folder: item.matched_target_folder,
      action: "move" as const,
    };

  return (
    <Switch>
      <Match when={props.store.viewMode() === "grid"}>
        <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-4 p-4">
          <For each={props.store.filteredFolders()}>
            {(item) => {
              const assign = () => getAssign(item);
              const isSkipped = () => assign().action === "skip";

              return (
                <div
                  class={`border rounded-xl overflow-hidden transition-all flex flex-col justify-between ${
                    isSkipped()
                      ? "border-slate-800/60 bg-slate-950/40 opacity-50"
                      : "border-slate-800 bg-slate-900/60 hover:border-slate-700 shadow-md"
                  }`}
                >
                  <div
                    onClick={() => props.store.openLightbox(item)}
                    class="relative h-48 w-full bg-slate-950 overflow-hidden cursor-pointer group"
                    title={item.is_video ? "Click to play video" : "Click to view artwork full size"}
                  >
                    <Show
                      when={item.thumbnail_url}
                      fallback={
                        <div class="w-full h-full flex flex-col items-center justify-center text-slate-600">
                          <ImageIcon class="w-8 h-8 stroke-1 mb-1 text-slate-500" />
                          <span class="text-[10px] text-slate-500">No media preview</span>
                        </div>
                      }
                    >
                      <img
                        src={item.thumbnail_url!}
                        alt={item.source_folder}
                        class="w-full h-full object-cover group-hover:scale-105 transition-transform duration-200"
                        loading="lazy"
                      />
                    </Show>

                    <div class="absolute inset-0 bg-gradient-to-t from-slate-950/90 via-transparent to-transparent" />

                    <Show when={item.is_video}>
                      <div class="absolute bottom-2.5 left-2.5 z-10">
                        <span class="text-[10px] bg-black/80 backdrop-blur border border-cyan-500/40 text-cyan-300 rounded-md shadow-md inline-flex items-center gap-1 px-2 py-0.5">
                          <Film class="w-3 h-3 text-cyan-400" />
                          <span>Video</span>
                        </span>
                      </div>
                    </Show>

                    <div class="absolute top-2.5 right-2.5 z-10">
                      <span class="text-[10px] bg-slate-950/80 backdrop-blur border border-slate-700 text-slate-300 font-mono rounded-md px-2 py-0.5 shadow-sm">
                        {item.file_count} files{item.dir_count > 0 ? ` (${item.dir_count} dirs)` : ""}
                      </span>
                    </div>

                    <div class="absolute inset-0 bg-black/40 opacity-0 group-hover:opacity-100 flex items-center justify-center transition-opacity z-10">
                      <div class="bg-slate-900/90 backdrop-blur px-3 py-1.5 rounded-full border border-purple-500/40 flex items-center gap-1.5 text-xs text-white shadow-xl">
                        <Show
                          when={item.is_video}
                          fallback={
                            <>
                              <Eye class="w-3.5 h-3.5 text-purple-400" />
                              <span>Preview Art</span>
                            </>
                          }
                        >
                          <Play class="w-3.5 h-3.5 text-cyan-400 fill-cyan-400" />
                          <span>Play Video</span>
                        </Show>
                      </div>
                    </div>
                  </div>

                  <div class="p-3.5 space-y-3 flex-1 flex flex-col justify-between">
                    <div>
                      <div class="font-semibold text-sm text-white font-mono truncate" title={item.source_folder}>
                        {item.source_folder}
                      </div>

                      <div class="mt-1">
                        <Show
                          when={item.is_matched}
                          fallback={
                            <span class="inline-flex items-center gap-1 text-[11px] text-amber-400">
                              <AlertCircle class="w-3 h-3 text-amber-400 shrink-0" />
                              New Artist (Unmatched)
                            </span>
                          }
                        >
                          <span
                            class="inline-flex items-center gap-1 text-[11px] text-emerald-400 truncate max-w-full font-medium"
                            title={`${item.matched_target_folder} (${item.match_type})`}
                          >
                            <CheckCircle2 class="w-3 h-3 text-emerald-400 shrink-0" />
                            <span class="truncate">Matched: {item.matched_target_folder}</span>
                          </span>
                        </Show>
                      </div>
                    </div>

                    <div class="space-y-2 pt-2 border-t border-slate-800/80">
                      <div class="grid grid-cols-3 gap-1">
                        <For each={props.store.categories()}>
                          {(cat) => {
                            const selected = () => !isSkipped() && assign().category_id === cat.id;
                            return (
                              <button
                                type="button"
                                onClick={() => props.store.handleSetCategory(item.source_folder, cat.id)}
                                class={`py-1 text-xs font-semibold rounded-md transition-colors cursor-pointer truncate px-1 ${
                                  selected()
                                    ? activeCatButtonClass(cat)
                                    : "bg-slate-950 text-slate-400 hover:text-white border border-slate-800"
                                }`}
                              >
                                {cat.name.split(" ")[0]}
                              </button>
                            );
                          }}
                        </For>
                        <button
                          type="button"
                          onClick={() => props.store.handleToggleSkip(item.source_folder)}
                          class={`py-1 text-xs font-semibold rounded-md transition-colors cursor-pointer ${
                            isSkipped()
                              ? "bg-rose-600/30 text-rose-300 border border-rose-500/30"
                              : "bg-slate-950 text-slate-500 hover:text-slate-300 border border-slate-800"
                          }`}
                        >
                          Skip
                        </button>
                      </div>

                      <div class="flex items-center gap-1.5">
                        <ArrowRight class="w-3 h-3 text-slate-500 shrink-0" />
                        <input
                          type="text"
                          value={assign().target_folder}
                          disabled={isSkipped()}
                          onInput={(e) => props.store.handleSetTargetFolder(item.source_folder, e.currentTarget.value)}
                          placeholder="Target folder name"
                          class="h-7 w-full rounded-lg border border-slate-800 bg-slate-950 px-2 text-xs font-mono text-slate-200 focus:outline-none focus:border-purple-500 disabled:opacity-50"
                        />
                      </div>
                    </div>
                  </div>
                </div>
              );
            }}
          </For>
        </div>
      </Match>

      <Match when={props.store.viewMode() === "list"}>
        <div class="divide-y divide-slate-800/80">
          <For each={props.store.filteredFolders()}>
            {(item) => {
              const assign = () => getAssign(item);
              const isSkipped = () => assign().action === "skip";

              return (
                <div
                  class={`p-3.5 transition-colors flex flex-col lg:flex-row lg:items-center justify-between gap-4 ${
                    isSkipped() ? "bg-slate-950/40 opacity-50" : "hover:bg-slate-800/30"
                  }`}
                >
                  <div class="flex items-start sm:items-center gap-3.5 min-w-0 flex-1">
                    <Show
                      when={item.thumbnail_url}
                      fallback={
                        <div class="w-16 h-16 sm:w-20 sm:h-20 shrink-0 rounded-xl border border-slate-800 bg-slate-950/80 flex flex-col items-center justify-center text-slate-600">
                          <ImageIcon class="w-6 h-6 stroke-1 mb-1 text-slate-500" />
                          <span class="text-[9px] text-slate-500">No media</span>
                        </div>
                      }
                    >
                      <div
                        onClick={() => props.store.openLightbox(item)}
                        class="w-16 h-16 sm:w-20 sm:h-20 shrink-0 rounded-xl overflow-hidden border border-slate-800 bg-slate-950 relative group cursor-pointer shadow-md hover:border-purple-500/80 transition-all"
                        title={item.is_video ? "Click to play video" : "Click to view artwork full size"}
                      >
                        <img
                          src={item.thumbnail_url!}
                          alt={item.source_folder}
                          class="w-full h-full object-cover group-hover:scale-105 transition-transform duration-200"
                          loading="lazy"
                        />
                        <Show when={item.is_video}>
                          <div class="absolute bottom-1 left-1 bg-black/80 rounded px-1 text-[9px] text-cyan-300 flex items-center gap-0.5 border border-cyan-500/30">
                            <Film class="w-2.5 h-2.5 text-cyan-400" />
                          </div>
                        </Show>
                        <div class="absolute inset-0 bg-black/40 opacity-0 group-hover:opacity-100 flex items-center justify-center transition-opacity">
                          <Show when={item.is_video} fallback={<Eye class="w-5 h-5 text-white drop-shadow" />}>
                            <Play class="w-4 h-4 text-cyan-400 fill-cyan-400 drop-shadow" />
                          </Show>
                        </div>
                      </div>
                    </Show>

                    <div class="space-y-1.5 min-w-0">
                      <div class="flex flex-wrap items-center gap-2">
                        <span class="font-semibold text-sm text-white font-mono truncate">{item.source_folder}</span>
                        <span class="px-2 py-0.5 rounded-full text-[10px] bg-slate-800/60 border border-slate-700 text-slate-400 font-mono">
                          {item.file_count} files{item.dir_count > 0 ? ` + ${item.dir_count} dirs` : ""}
                        </span>
                      </div>

                      <div class="flex items-center gap-2">
                        <Show
                          when={item.is_matched}
                          fallback={
                            <span class="inline-flex items-center gap-1 text-[11px] text-amber-400">
                              <AlertCircle class="w-3.5 h-3.5 text-amber-400 shrink-0" />
                              New Artist (Unmatched in archive)
                            </span>
                          }
                        >
                          <span class="inline-flex items-center gap-1 text-[11px] text-emerald-400 font-medium">
                            <CheckCircle2 class="w-3.5 h-3.5 text-emerald-400 shrink-0" />
                            Matched: <span class="font-semibold">{item.matched_target_folder}</span> ({item.match_type})
                          </span>
                        </Show>
                      </div>
                    </div>
                  </div>

                  <div class="flex flex-wrap items-center gap-3 shrink-0">
                    <div class="inline-flex rounded-lg border border-slate-800 bg-slate-950 p-1">
                      <For each={props.store.categories()}>
                        {(cat) => {
                          const selected = () => !isSkipped() && assign().category_id === cat.id;
                          return (
                            <button
                              type="button"
                              onClick={() => props.store.handleSetCategory(item.source_folder, cat.id)}
                              class={`px-3 py-1 text-xs font-semibold rounded-md transition-colors cursor-pointer ${
                                selected() ? activeCatButtonClass(cat) : "text-slate-400 hover:text-white"
                              }`}
                            >
                              {cat.name.split(" ")[0]}
                            </button>
                          );
                        }}
                      </For>
                      <button
                        type="button"
                        onClick={() => props.store.handleToggleSkip(item.source_folder)}
                        class={`px-3 py-1 text-xs font-semibold rounded-md transition-colors cursor-pointer ${
                          isSkipped()
                            ? "bg-rose-600/30 text-rose-300 border border-rose-500/30"
                            : "text-slate-500 hover:text-slate-300"
                        }`}
                      >
                        Skip
                      </button>
                    </div>

                    <div class="flex items-center gap-1.5">
                      <ArrowRight class="w-3.5 h-3.5 text-slate-500 shrink-0" />
                      <input
                        type="text"
                        value={assign().target_folder}
                        disabled={isSkipped()}
                        onInput={(e) => props.store.handleSetTargetFolder(item.source_folder, e.currentTarget.value)}
                        placeholder="Target folder name"
                        class="h-8 rounded-lg border border-slate-800 bg-slate-950 px-2.5 text-xs font-mono text-slate-200 w-48 sm:w-56 focus:outline-none focus:border-purple-500 disabled:opacity-50"
                      />
                    </div>
                  </div>
                </div>
              );
            }}
          </For>
        </div>
      </Match>
    </Switch>
  );
}
