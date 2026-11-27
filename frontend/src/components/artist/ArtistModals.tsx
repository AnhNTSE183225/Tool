import { For, Show } from "solid-js";
import { ArtistSorterStore } from "../../stores/artistSorterStore";
import { ArtistCategory } from "../../types/artistSorter";
import { CustomSelect } from "../ui/CustomSelect";
import {
  Eye,
  FolderOpen,
  FolderSync,
  Image as ImageIcon,
  Play,
  Plus,
  RotateCw,
  SlidersHorizontal,
  Trash2,
  X,
} from "lucide-solid";

const COLOR_OPTIONS = [
  { value: "purple", label: "Purple" },
  { value: "emerald", label: "Emerald" },
  { value: "blue", label: "Blue" },
  { value: "amber", label: "Amber" },
  { value: "rose", label: "Rose" },
];

function quickCatBtnClass(cat: ArtistCategory): string {
  const c = (cat.color || "").toLowerCase();
  if (cat.id === "fake" || c === "purple") return "bg-purple-600 text-white shadow-sm shadow-purple-600/30";
  if (cat.id === "real" || c === "emerald" || c === "green") return "bg-emerald-600 text-white shadow-sm shadow-emerald-600/30";
  if (c === "amber") return "bg-amber-600 text-white";
  if (c === "rose") return "bg-rose-600 text-white";
  return "bg-blue-600 text-white";
}

function logColorClass(log: string): string {
  if (log.includes("[ERROR]")) return "text-rose-400";
  if (log.includes("[SKIP")) return "text-amber-400";
  if (log.includes("[CLEANUP]")) return "text-purple-400";
  if (log.includes("[MOVED")) return "text-emerald-400";
  if (log.includes("[MERGING")) return "text-cyan-400";
  if (log.includes("[DRY RUN]")) return "text-sky-300";
  return "text-slate-300";
}

interface ArtistModalsProps {
  store: ArtistSorterStore;
}

export function ArtistModals(props: ArtistModalsProps) {
  const close = () => props.store.setActiveModal("none");

  const activeIndex = () => {
    const lb = props.store.lightboxFsm.data();
    const idx = lb.images.findIndex((img) => img.url === lb.activeImageUrl);
    return idx >= 0 ? idx + 1 : 1;
  };

  const activeFilename = () => {
    const raw = props.store.lightboxFsm.data().activeImageUrl;
    if (!raw || !raw.includes("path=")) return "";
    try {
      return decodeURIComponent(raw.split("path=")[1] || "")
        .split(/[\\/]/)
        .pop() || "";
    } catch {
      return "";
    }
  };

  return (
    <>
      {/* Dry-Run & Execution Logs Modal */}
      <Show when={props.store.activeModal() === "processLogs"}>
        <div
          class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4"
          onClick={close}
        >
          <div
            class="w-full max-w-2xl rounded-2xl border border-slate-800 bg-slate-900 text-slate-100 p-5 shadow-2xl space-y-4"
            onClick={(e) => e.stopPropagation()}
          >
            <div class="flex items-start justify-between gap-2">
              <div>
                <h3 class="flex items-center gap-2 text-base font-semibold text-white">
                  <Show
                    when={props.store.processFsm.data().dryRun}
                    fallback={<FolderSync class="w-5 h-5 text-purple-400" />}
                  >
                    <Eye class="w-5 h-5 text-blue-400" />
                  </Show>
                  {props.store.processFsm.data().dryRun
                    ? "Dry-Run Simulation Preview"
                    : "Execution Progress & Logs"}
                </h3>
                <p class="text-xs text-slate-400 mt-0.5">
                  {props.store.processFsm.data().dryRun
                    ? "Simulated folder operations. No files will be moved or deleted."
                    : "Real-time log of moved files, merged directories, and cleaned up source folders."}
                </p>
              </div>
              <button type="button" onClick={close} class="text-slate-400 hover:text-white cursor-pointer">
                <X class="w-4 h-4" />
              </button>
            </div>

            <div class="bg-slate-950 border border-slate-800 rounded-xl p-4 font-mono text-xs max-h-80 overflow-y-auto space-y-1">
              <Show
                when={props.store.processFsm.status() !== "active"}
                fallback={
                  <div class="flex items-center gap-2 text-slate-400 py-4">
                    <RotateCw class="w-4 h-4 animate-spin text-purple-400" />
                    <span>Processing directory synchronization...</span>
                  </div>
                }
              >
                <Show
                  when={props.store.processFsm.data().logs.length > 0}
                  fallback={<span class="text-slate-500">No logs generated.</span>}
                >
                  <For each={props.store.processFsm.data().logs}>
                    {(log) => <div class={logColorClass(log)}>{log}</div>}
                  </For>
                </Show>
              </Show>
            </div>

            <div class="flex flex-wrap items-center justify-between gap-2 pt-1">
              <Show
                when={props.store.processFsm.data().dryRun}
                fallback={
                  <span class="text-xs text-emerald-400 font-medium">
                    Operation completed ({props.store.processFsm.data().processed} processed,{" "}
                    {props.store.processFsm.data().skipped} skipped)
                  </span>
                }
              >
                <button
                  type="button"
                  disabled={props.store.processFsm.status() === "active"}
                  onClick={() => props.store.runProcess(false)}
                  class="px-3.5 py-2 rounded-lg bg-purple-600 hover:bg-purple-500 disabled:opacity-50 text-white text-xs font-semibold cursor-pointer"
                >
                  Proceed &amp; Execute Real Move
                </button>
              </Show>
              <button
                type="button"
                onClick={close}
                class="px-3.5 py-1.5 rounded-lg border border-slate-700 hover:bg-slate-800 text-xs text-slate-300 cursor-pointer"
              >
                Close
              </button>
            </div>
          </div>
        </div>
      </Show>

      {/* Categories Management Modal */}
      <Show when={props.store.activeModal() === "categories"}>
        <div
          class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4"
          onClick={close}
        >
          <div
            class="w-full max-w-lg rounded-2xl border border-slate-800 bg-slate-900 text-slate-100 p-5 shadow-2xl space-y-4"
            onClick={(e) => e.stopPropagation()}
          >
            <div class="flex items-start justify-between gap-2">
              <div>
                <h3 class="flex items-center gap-2 text-base font-semibold text-white">
                  <SlidersHorizontal class="w-5 h-5 text-purple-400" />
                  Manage Target Categories
                </h3>
                <p class="text-xs text-slate-400 mt-0.5">
                  Configure destination categories (e.g. Fake, Real, or custom archive paths).
                </p>
              </div>
              <button type="button" onClick={close} class="text-slate-400 hover:text-white cursor-pointer">
                <X class="w-4 h-4" />
              </button>
            </div>

            <div class="space-y-4">
              <div class="space-y-2 max-h-56 overflow-y-auto pr-1">
                <span class="text-xs font-semibold text-slate-300 block">Active Categories</span>
                <For each={props.store.categories()}>
                  {(c) => (
                    <div class="flex items-center justify-between gap-2 p-2.5 rounded-lg border border-slate-800 bg-slate-950/60">
                      <div class="min-w-0">
                        <div class="flex items-center gap-2">
                          <span class="text-xs font-semibold text-white">{c.name}</span>
                          <span class="text-[10px] font-mono text-slate-500">({c.id})</span>
                        </div>
                        <p class="text-[11px] font-mono text-slate-400 truncate" title={c.path}>
                          {c.path}
                        </p>
                      </div>
                      <button
                        type="button"
                        onClick={() => props.store.handleDeleteCategory(c.id)}
                        class="h-7 w-7 flex items-center justify-center rounded-md text-slate-500 hover:text-rose-400 hover:bg-rose-950/30 cursor-pointer shrink-0"
                        title="Delete category"
                      >
                        <Trash2 class="w-3.5 h-3.5" />
                      </button>
                    </div>
                  )}
                </For>
              </div>

              <div class="border-t border-slate-800 pt-3 space-y-2.5">
                <span class="text-xs font-semibold text-slate-300 block">Add or Update Category</span>
                <div class="grid grid-cols-1 sm:grid-cols-3 gap-2">
                  <input
                    type="text"
                    placeholder="ID (e.g. 3d)"
                    value={props.store.newCatId()}
                    onInput={(e) => props.store.setNewCatId(e.currentTarget.value)}
                    class="h-8 rounded-lg border border-slate-800 bg-slate-950 px-2.5 text-xs font-mono text-white focus:outline-none focus:border-purple-500"
                  />
                  <input
                    type="text"
                    placeholder="Display Name"
                    value={props.store.newCatName()}
                    onInput={(e) => props.store.setNewCatName(e.currentTarget.value)}
                    class="h-8 rounded-lg border border-slate-800 bg-slate-950 px-2.5 text-xs text-white focus:outline-none focus:border-purple-500"
                  />
                  <CustomSelect
                    value={props.store.newCatColor()}
                    options={COLOR_OPTIONS}
                    onChange={props.store.setNewCatColor}
                    class="w-full"
                  />
                </div>
                <div class="flex gap-2">
                  <input
                    type="text"
                    placeholder="Destination Path (e.g. D:\Archive\3D)"
                    value={props.store.newCatPath()}
                    onInput={(e) => props.store.setNewCatPath(e.currentTarget.value)}
                    class="h-8 flex-1 rounded-lg border border-slate-800 bg-slate-950 px-2.5 text-xs font-mono text-white focus:outline-none focus:border-purple-500"
                  />
                  <button
                    type="button"
                    onClick={() =>
                      props.store.browseDirectory(props.store.newCatPath(), (p) =>
                        props.store.setNewCatPath(p)
                      )
                    }
                    class="h-8 px-3 rounded-lg border border-slate-700 bg-slate-800 hover:bg-slate-700 text-xs text-slate-200 cursor-pointer shrink-0"
                  >
                    Browse
                  </button>
                </div>
                <button
                  type="button"
                  onClick={() => props.store.handleAddCategory()}
                  class="w-full h-8 rounded-lg bg-purple-600 hover:bg-purple-500 text-white text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer"
                >
                  <Plus class="w-3.5 h-3.5" /> Add Category
                </button>
              </div>
            </div>

            <div class="flex justify-end pt-1">
              <button
                type="button"
                onClick={close}
                class="px-3.5 py-1.5 rounded-lg border border-slate-700 hover:bg-slate-800 text-xs text-slate-300 cursor-pointer"
              >
                Done
              </button>
            </div>
          </div>
        </div>
      </Show>

      {/* Processing Directory Modal */}
      <Show when={props.store.activeModal() === "processingDir"}>
        <div
          class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4"
          onClick={close}
        >
          <div
            class="w-full max-w-md rounded-2xl border border-slate-800 bg-slate-900 text-slate-100 p-5 shadow-2xl space-y-4"
            onClick={(e) => e.stopPropagation()}
          >
            <div class="flex items-start justify-between gap-2">
              <div>
                <h3 class="flex items-center gap-2 text-base font-semibold text-white">
                  <FolderOpen class="w-5 h-5 text-blue-400" />
                  Change Processing Directory
                </h3>
                <p class="text-xs text-slate-400 mt-0.5">
                  Specify the directory containing author folders to sort.
                </p>
              </div>
              <button type="button" onClick={close} class="text-slate-400 hover:text-white cursor-pointer">
                <X class="w-4 h-4" />
              </button>
            </div>

            <div class="flex gap-2">
              <input
                type="text"
                value={props.store.procDirInput()}
                onInput={(e) => props.store.setProcDirInput(e.currentTarget.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") props.store.handleSaveProcessingDir();
                }}
                placeholder="e.g. D:\Processing"
                class="flex-1 h-9 rounded-lg border border-slate-800 bg-slate-950 px-3 font-mono text-xs text-white focus:outline-none focus:border-blue-500"
              />
              <button
                type="button"
                onClick={() =>
                  props.store.browseDirectory(props.store.procDirInput(), (p) =>
                    props.store.setProcDirInput(p)
                  )
                }
                class="h-9 px-3 rounded-lg border border-slate-700 bg-slate-800 hover:bg-slate-700 text-xs text-slate-200 cursor-pointer shrink-0"
              >
                Browse
              </button>
            </div>

            <div class="flex justify-end gap-2">
              <button
                type="button"
                onClick={close}
                class="px-3.5 py-1.5 rounded-lg border border-slate-700 hover:bg-slate-800 text-xs text-slate-300 cursor-pointer"
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={() => props.store.handleSaveProcessingDir()}
                class="px-3.5 py-1.5 rounded-lg bg-blue-600 hover:bg-blue-500 text-xs font-semibold text-white cursor-pointer"
              >
                Save &amp; Rescan
              </button>
            </div>
          </div>
        </div>
      </Show>

      {/* Artwork & Video Lightbox Carousel Modal */}
      <Show when={props.store.activeModal() === "lightbox"}>
        <div
          class="fixed inset-0 z-50 flex items-center justify-center bg-black/80 backdrop-blur-sm p-4"
          onClick={close}
        >
          <div
            class="w-full max-w-4xl max-h-[92vh] rounded-2xl border border-slate-800 bg-slate-900/95 backdrop-blur text-slate-100 flex flex-col p-4 shadow-2xl"
            onClick={(e) => e.stopPropagation()}
          >
            <div class="pb-2.5 border-b border-slate-800 flex flex-col sm:flex-row sm:items-center sm:justify-between gap-2">
              <div>
                <h3 class="flex items-center gap-2 text-base font-semibold text-white font-mono">
                  <ImageIcon class="w-5 h-5 text-purple-400" />
                  {props.store.lightboxFsm.data().folder}
                </h3>
                <p class="text-xs text-slate-400">
                  {props.store.lightboxFsm.data().images.length > 0
                    ? `Showing media ${activeIndex()} of ${props.store.lightboxFsm.data().images.length}`
                    : "Previewing folder artwork"}
                </p>
              </div>

              <div class="flex flex-wrap items-center gap-1.5">
                <For each={props.store.categories()}>
                  {(cat) => {
                    const folder = () => props.store.lightboxFsm.data().folder;
                    const assign = () => props.store.assignments()[folder()];
                    const selected = () => assign()?.action !== "skip" && assign()?.category_id === cat.id;
                    return (
                      <button
                        type="button"
                        onClick={() => props.store.handleSetCategory(folder(), cat.id)}
                        class={`h-7 px-3 rounded-md text-xs font-semibold cursor-pointer transition-colors ${
                          selected()
                            ? quickCatBtnClass(cat)
                            : "bg-slate-800 text-slate-300 hover:text-white"
                        }`}
                      >
                        {cat.name.split(" ")[0]}
                      </button>
                    );
                  }}
                </For>
                <button
                  type="button"
                  onClick={() => props.store.handleToggleSkip(props.store.lightboxFsm.data().folder)}
                  class={`h-7 px-2.5 rounded-md text-xs font-semibold cursor-pointer transition-colors ${
                    props.store.assignments()[props.store.lightboxFsm.data().folder]?.action === "skip"
                      ? "bg-rose-600/30 text-rose-300 border border-rose-500/30"
                      : "text-slate-400 hover:text-rose-400 border border-slate-800"
                  }`}
                >
                  Skip
                </button>
                <button
                  type="button"
                  onClick={close}
                  class="ml-1 h-7 w-7 flex items-center justify-center rounded-md text-slate-400 hover:text-white hover:bg-slate-800 cursor-pointer"
                >
                  <X class="w-4 h-4" />
                </button>
              </div>
            </div>

            <div class="relative flex-1 min-h-[300px] max-h-[58vh] flex items-center justify-center bg-slate-950/80 rounded-xl overflow-hidden border border-slate-800 my-2.5 p-1">
              <Show
                when={props.store.lightboxFsm.data().activeIsVideo && props.store.lightboxFsm.data().activeStreamUrl}
                fallback={
                  <Show
                    when={props.store.lightboxFsm.data().activeImageUrl}
                    fallback={
                      <Show
                        when={props.store.lightboxFsm.status() === "loading"}
                        fallback={
                          <div class="flex flex-col items-center gap-2 text-slate-500 py-12">
                            <ImageIcon class="w-10 h-10 text-slate-600 stroke-1" />
                            <span class="text-xs">No previewable media found</span>
                          </div>
                        }
                      >
                        <div class="flex flex-col items-center gap-2 text-slate-500 py-12">
                          <RotateCw class="w-8 h-8 animate-spin text-purple-400" />
                          <span class="text-xs">Loading media...</span>
                        </div>
                      </Show>
                    }
                  >
                    <img
                      src={props.store.lightboxFsm.data().activeImageUrl}
                      alt={props.store.lightboxFsm.data().folder}
                      class="max-h-[56vh] max-w-full object-contain mx-auto select-none rounded shadow-2xl"
                    />
                  </Show>
                }
              >
                <video
                  src={props.store.lightboxFsm.data().activeStreamUrl}
                  controls
                  autoplay
                  loop
                  playsinline
                  poster={props.store.lightboxFsm.data().activeImageUrl || undefined}
                  class="max-h-[56vh] max-w-full rounded shadow-2xl"
                />
              </Show>
            </div>

            <Show when={props.store.lightboxFsm.data().images.length > 1}>
              <div class="pt-2 border-t border-slate-800/80 flex items-center gap-2 overflow-x-auto pb-1">
                <For each={props.store.lightboxFsm.data().images}>
                  {(img) => {
                    const active = () => img.url === props.store.lightboxFsm.data().activeImageUrl;
                    return (
                      <button
                        type="button"
                        onClick={() => props.store.selectLightboxMedia(img)}
                        class={`relative w-14 h-14 shrink-0 rounded-lg overflow-hidden border transition-all cursor-pointer ${
                          active()
                            ? "border-purple-500 ring-2 ring-purple-500/40 scale-105"
                            : "border-slate-800 opacity-60 hover:opacity-100"
                        }`}
                      >
                        <img src={img.url} alt={img.name} class="w-full h-full object-cover" loading="lazy" />
                        <Show when={img.is_video}>
                          <div class="absolute inset-0 bg-black/40 flex items-center justify-center pointer-events-none">
                            <Play class="w-4 h-4 text-cyan-400 fill-cyan-400 drop-shadow" />
                          </div>
                        </Show>
                      </button>
                    );
                  }}
                </For>
              </div>
            </Show>

            <div class="mt-1 pt-2 border-t border-slate-800/60 flex items-center justify-between gap-2">
              <span class="text-[11px] text-slate-500 truncate max-w-xs font-mono">{activeFilename()}</span>
              <button
                type="button"
                onClick={close}
                class="h-8 px-3.5 rounded-lg border border-slate-800 hover:bg-slate-800 text-xs text-slate-300 cursor-pointer"
              >
                Close
              </button>
            </div>
          </div>
        </div>
      </Show>
    </>
  );
}
