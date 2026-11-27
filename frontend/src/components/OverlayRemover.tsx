import { For, onMount, Show } from "solid-js";
import { createOverlayRemoverStore } from "../stores/overlayRemoverStore";
import { OverlayCanvas } from "./overlay/OverlayCanvas";
import { OverlayControls } from "./overlay/OverlayControls";
import { Check, CheckCircle2, Film, FolderOpen, Layers, RotateCw, Sparkles, Wand2, X } from "lucide-solid";

export function OverlayRemover() {
  const store = createOverlayRemoverStore();

  onMount(() => {
    void store.loadExamples();
  });

  return (
    <div class="space-y-4">
      {/* Top Media Selection Card */}
      <div class="rounded-2xl border border-slate-800 bg-slate-900/60 p-4 space-y-3 shadow-md">
        <div class="flex flex-col sm:flex-row items-stretch sm:items-center justify-between gap-3">
          <div class="flex items-center gap-2.5">
            <div class="w-9 h-9 rounded-lg bg-rose-500/15 border border-rose-500/30 flex items-center justify-center text-rose-400 shrink-0">
              <Wand2 class="w-4 h-4" />
            </div>
            <div>
              <div class="flex flex-wrap items-center gap-2">
                <h2 class="text-base font-bold text-slate-100">Smart Overlay Remover</h2>
                <span class="px-2 py-0.5 rounded-full border border-rose-500/30 text-rose-300 text-[10px] bg-rose-950/30">
                  Live 1-Frame Preview
                </span>
              </div>
              <p class="text-[11px] text-slate-400">
                Select video, auto-detect overlay bounding box, and preview true grounded alpha unmixing.
              </p>
            </div>
          </div>

          <div class="flex flex-wrap items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={() => store.handlePickFile()}
              class="h-8 px-3 rounded-lg border border-slate-700 bg-slate-800 hover:bg-slate-700 text-xs text-slate-200 flex items-center gap-1.5 cursor-pointer"
            >
              <FolderOpen class="w-3.5 h-3.5 text-rose-400" />
              <span>Select Video File</span>
            </button>
            <button
              type="button"
              onClick={() => store.handleAutoDetect()}
              disabled={store.detectFsm.status() === "loading" || !store.videoPath()}
              class="h-8 px-3 rounded-lg bg-rose-600 hover:bg-rose-500 disabled:opacity-40 text-xs font-semibold text-white flex items-center gap-1.5 cursor-pointer"
            >
              <Show when={store.detectFsm.status() === "loading"} fallback={<Sparkles class="w-3.5 h-3.5" />}>
                <RotateCw class="w-3.5 h-3.5 animate-spin" />
              </Show>
              <span>Auto-Detect Best Settings</span>
            </button>
          </div>
        </div>

        {/* Manual Path & Probe Chips */}
        <div class="flex flex-col md:flex-row items-stretch md:items-center gap-2 pt-2 border-t border-slate-800/60">
          <div class="flex-1 flex items-center gap-2 bg-slate-950/70 px-2.5 py-1.5 rounded-lg border border-slate-800 text-xs">
            <Film class="w-3.5 h-3.5 text-slate-400 shrink-0" />
            <input
              type="text"
              value={store.videoPath()}
              onInput={(e) => store.probePath(e.currentTarget.value)}
              onChange={(e) => store.selectVideo(e.currentTarget.value, false)}
              placeholder="Enter or paste video file path (e.g. D:\OverlayUnedited\sample.mp4)"
              class="flex-1 bg-transparent text-slate-200 placeholder:text-slate-500 focus:outline-none font-mono text-[11px]"
            />
            <Show when={store.videoPath()}>
              <button
                type="button"
                onClick={() => store.clearVideo()}
                class="text-slate-500 hover:text-slate-300 px-1 cursor-pointer"
              >
                <X class="w-3 h-3" />
              </button>
            </Show>
          </div>

          <Show when={store.videoProbe()}>
            <div class="flex flex-wrap items-center gap-1.5 text-[11px] font-mono text-slate-300 shrink-0">
              <span class="px-2 py-1 rounded bg-slate-800/80 border border-slate-700/60">
                {store.videoProbe()!.width}&times;{store.videoProbe()!.height}
              </span>
              <span class="px-2 py-1 rounded bg-slate-800/80 border border-slate-700/60">
                {store.videoProbe()!.fps} FPS
              </span>
              <span class="px-2 py-1 rounded bg-slate-800/80 border border-slate-700/60">
                {store.videoProbe()!.duration_formatted}
              </span>
              <span class="px-2 py-1 rounded bg-slate-800/80 border border-slate-700/60">
                {store.videoProbe()!.size_mb} MB
              </span>
              <span
                class={`px-2 py-1 rounded border text-[10px] font-sans ${
                  store.videoProbe()!.is_portrait
                    ? "bg-amber-950/30 border-amber-500/30 text-amber-300"
                    : "bg-blue-950/30 border-blue-500/30 text-blue-300"
                }`}
              >
                {store.videoProbe()!.is_portrait ? "Portrait" : "Landscape"}
              </span>
            </div>
          </Show>
        </div>

        {/* Test Samples Bar */}
        <Show when={store.examples().length > 0}>
          <div class="flex items-center gap-1.5 flex-wrap pt-1 text-[11px]">
            <span class="text-slate-400 font-medium flex items-center gap-1 text-[10px] uppercase tracking-wider">
              <Layers class="w-3 h-3 text-rose-400" /> Test Samples:
            </span>
            <For each={store.examples()}>
              {(ex) => {
                const selected = () => store.videoPath() === ex.path;
                const shortName = () => ex.name.replace(/_video\.mp4$/i, "");
                return (
                  <button
                    type="button"
                    onClick={() => store.selectVideo(ex.path, true)}
                    title={ex.path}
                    class={`px-2 py-0.5 rounded text-[11px] font-medium cursor-pointer transition-all ${
                      selected()
                        ? "bg-rose-500/20 border border-rose-500/50 text-rose-300 font-semibold"
                        : "bg-slate-800/50 border border-slate-800 text-slate-400 hover:text-slate-200 hover:bg-slate-800"
                    }`}
                  >
                    {shortName()} <span class="opacity-60 text-[9px]">({ex.size_mb}M)</span>
                  </button>
                );
              }}
            </For>
          </div>
        </Show>
      </div>

      {/* Auto-Detection Intelligence Banner */}
      <Show when={store.detectionResult()}>
        <div class="rounded-2xl border border-emerald-500/30 bg-emerald-950/15 p-3 flex flex-col md:flex-row items-start md:items-center justify-between gap-3 text-xs">
          <div class="flex items-center gap-3">
            <Show when={store.detectionResult()!.heatmap}>
              <div class="w-16 h-16 rounded border border-emerald-500/40 overflow-hidden bg-black shrink-0">
                <img src={store.detectionResult()!.heatmap} alt="Variance Heatmap" class="w-full h-full object-cover" />
              </div>
            </Show>
            <div class="space-y-1">
              <div class="flex items-center gap-2">
                <span class="font-semibold text-emerald-300 flex items-center gap-1.5">
                  <CheckCircle2 class="w-3.5 h-3.5 text-emerald-400" />
                  {store.detectionResult()!.overlay_label}
                </span>
                <span class="px-2 py-0.5 rounded border border-emerald-500/40 text-emerald-400 text-[10px] bg-emerald-950/40">
                  {(store.detectionResult()!.confidence * 100).toFixed(0)}% Confidence
                </span>
              </div>
              <div class="text-[11px] text-slate-300 flex items-center gap-3 flex-wrap font-mono">
                <Show when={store.detectionResult()!.roi}>
                  <span>
                    ROI: [{store.detectionResult()!.roi!.join(", ")}]
                  </span>
                </Show>
                <span>Mode: <strong class="text-white uppercase">{store.detectionResult()!.mode}</strong></span>
                <span>Alpha: <strong class="text-white">{(store.detectionResult()!.alpha * 100).toFixed(0)}%</strong></span>
              </div>
            </div>
          </div>

          <button
            type="button"
            onClick={() => store.applyDetection(store.detectionResult()!)}
            class="h-7 px-3 rounded-lg border border-emerald-500/40 text-emerald-300 bg-emerald-950/30 hover:bg-emerald-900/50 text-xs flex items-center gap-1 cursor-pointer shrink-0"
          >
            <Check class="w-3.5 h-3.5" /> Apply Settings
          </button>
        </div>
      </Show>

      {/* Main 12-Col Workspace */}
      <div class="grid grid-cols-1 lg:grid-cols-12 gap-4">
        <div class="lg:col-span-7 space-y-3">
          <OverlayCanvas store={store} />

          <Show when={store.jobFsm.status() === "active" || store.jobFsm.data().outputPath}>
            <div class="rounded-xl border border-rose-500/40 bg-rose-950/20 p-3 space-y-2 text-xs">
              <div class="flex items-center justify-between">
                <span class="text-slate-200 font-medium">{store.jobFsm.data().message}</span>
                <span class="font-mono text-rose-300 font-semibold">{store.jobFsm.data().progress.toFixed(1)}%</span>
              </div>
              <div class="h-1.5 rounded-full bg-slate-800 overflow-hidden">
                <div class="h-full bg-rose-500 transition-all" style={{ width: `${store.jobFsm.data().progress}%` }} />
              </div>
              <div class="flex justify-end gap-2">
                <Show when={store.jobFsm.status() === "active"}>
                  <button
                    type="button"
                    onClick={() => store.cancelExport()}
                    class="h-7 px-2.5 rounded text-rose-400 hover:bg-rose-950/50 cursor-pointer"
                  >
                    Cancel Export
                  </button>
                </Show>
                <Show when={store.jobFsm.status() !== "active" && store.jobFsm.data().outputPath}>
                  <button
                    type="button"
                    onClick={() => store.openOutputFolder()}
                    class="h-7 px-3 rounded bg-emerald-600 hover:bg-emerald-500 text-white cursor-pointer flex items-center gap-1"
                  >
                    <FolderOpen class="w-3 h-3" /> Open Output Folder
                  </button>
                </Show>
              </div>
            </div>
          </Show>
        </div>

        <div class="lg:col-span-5">
          <OverlayControls store={store} />
        </div>
      </div>
    </div>
  );
}
