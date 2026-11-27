import { For, Match, onMount, Show, Switch } from "solid-js";
import { createVideoOptimizerStore } from "../stores/videoOptimizerStore";
import { CustomSelect } from "./ui/CustomSelect";
import { CustomSwitch } from "./ui/CustomSwitch";
import {
  CheckCircle2,
  FileVideo,
  FolderOpen,
  Layers,
  Monitor,
  Plus,
  RefreshCw,
  RotateCw,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  Video,
  X,
} from "lucide-solid";

export function VideoOptimizer() {
  const store = createVideoOptimizerStore();

  onMount(() => {
    store.checkBinaries();
  });

  return (
    <div class="space-y-6">
      {/* Header Banner */}
      <div class="flex flex-col md:flex-row md:items-center justify-between gap-4 bg-slate-900/90 border border-slate-800 rounded-2xl p-5 shadow-xl">
        <div class="flex items-center gap-3">
          <div class="w-10 h-10 rounded-xl bg-gradient-to-tr from-blue-600 via-indigo-600 to-purple-600 flex items-center justify-center shadow-lg shadow-indigo-500/20 shrink-0">
            <Video class="w-5 h-5 text-white" />
          </div>
          <div>
            <h2 class="text-lg sm:text-xl font-bold tracking-tight text-white flex flex-wrap items-center gap-2">
              <span>Video Optimizer</span>
              <span class="px-2 py-0.5 rounded-full text-[11px] bg-blue-500/10 text-blue-400 border border-blue-500/20">
                Batch Mode &bull; 4K / HDR Ready
              </span>
            </h2>
            <p class="text-xs text-slate-400 mt-0.5">
              Batch convert high-bitrate MOV/MKV/MP4 files into web-compliant FastStart MP4 inside an{" "}
              <code class="font-mono text-slate-300">optimized</code> sub-folder.
            </p>
          </div>
        </div>

        <span class="inline-flex items-center gap-1.5 text-xs text-slate-300 bg-slate-950/70 border border-slate-800 px-3 py-1.5 rounded-lg self-start md:self-center">
          <span
            class={`w-2 h-2 rounded-full ${
              store.binFsm.status() === "active" ? "bg-emerald-400" : "bg-amber-400"
            }`}
          />
          <span class="font-mono text-[11px]">
            FFmpeg: {store.binFsm.status() === "active" ? "Ready" : "Unavailable"}
          </span>
        </span>
      </div>

      {/* Main 12-col Grid */}
      <div class="grid grid-cols-1 lg:grid-cols-12 gap-6 items-start">
        {/* Left: File Picker & Queue */}
        <div class="lg:col-span-7 space-y-5">
          <div class="rounded-2xl border border-slate-800 bg-slate-900/60 p-4 space-y-4 shadow-md">
            <div class="flex items-center justify-between">
              <h3 class="text-sm font-semibold text-white flex items-center gap-2">
                <FolderOpen class="w-4 h-4 text-blue-400" />
                Select Media
              </h3>
              <Show when={store.queue().length > 0}>
                <button
                  type="button"
                  onClick={() => store.clearQueue()}
                  disabled={store.batchFsm.status() === "active"}
                  class="text-xs text-slate-400 hover:text-rose-400 flex items-center gap-1 cursor-pointer disabled:opacity-40"
                >
                  <Trash2 class="w-3 h-3" /> Clear Queue
                </button>
              </Show>
            </div>

            <div class="flex flex-col sm:flex-row items-center justify-between gap-3 p-4 rounded-xl border border-slate-800 bg-slate-950/40">
              <div class="flex items-center gap-3">
                <div class="w-10 h-10 rounded-xl bg-blue-600/10 border border-blue-500/20 flex items-center justify-center shrink-0 text-blue-400">
                  <FolderOpen class="w-5 h-5" />
                </div>
                <div>
                  <p class="text-xs font-semibold text-white">Browse Video Files</p>
                  <p class="text-[11px] text-slate-400 mt-0.5">Select one or multiple files directly</p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => store.handlePickFiles()}
                class="w-full sm:w-auto h-9 px-4 rounded-lg bg-blue-600 hover:bg-blue-500 text-white text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer shrink-0"
              >
                <FolderOpen class="w-3.5 h-3.5" /> Browse Files...
              </button>
            </div>

            <div class="flex items-center gap-2">
              <input
                type="text"
                placeholder="Or enter full video path: D:\videos\clip.mov"
                value={store.manualPath()}
                onInput={(e) => store.setManualPath(e.currentTarget.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") store.handleAddManualPath();
                }}
                class="flex-1 h-9 rounded-lg border border-slate-800 bg-slate-950/60 px-3 font-mono text-xs text-slate-200 focus:outline-none focus:border-blue-500"
              />
              <button
                type="button"
                onClick={() => store.handleAddManualPath()}
                disabled={!store.manualPath().trim()}
                class="h-9 px-3 rounded-lg bg-blue-600 hover:bg-blue-500 disabled:opacity-40 text-xs font-semibold text-white flex items-center gap-1 cursor-pointer shrink-0"
              >
                <Plus class="w-3.5 h-3.5" /> Add
              </button>
            </div>
          </div>

          <Show when={store.queue().length > 0}>
            <div class="rounded-2xl border border-slate-800 bg-slate-900/60 p-4 space-y-3 shadow-md">
              <div class="flex items-center justify-between">
                <h3 class="text-sm font-semibold text-white flex items-center gap-2">
                  <Layers class="w-4 h-4 text-emerald-400" />
                  Batch Queue ({store.queue().length} items &bull; {store.totalQueueSizeMb()} MB total)
                </h3>
                <span class="text-[11px] text-slate-400 font-mono">
                  {store.completedCount()} / {store.queue().length} completed
                </span>
              </div>

              <div class="space-y-2 max-h-80 overflow-y-auto pr-1">
                <For each={store.queue()}>
                  {(item, idx) => {
                    const isProcessing = () => item.status === "processing";
                    const isDone = () => item.status === "completed";
                    const isFailed = () => item.status === "failed";
                    const dims = () => {
                      const w = item.probe?.display_width ?? item.probe?.width;
                      const h = item.probe?.display_height ?? item.probe?.height;
                      return w && h ? `${w}×${h}` : null;
                    };

                    return (
                      <div
                        class={`p-3 rounded-xl border transition-all ${
                          isProcessing()
                            ? "bg-blue-950/30 border-blue-500/50"
                            : isDone()
                            ? "bg-emerald-950/20 border-emerald-500/30"
                            : isFailed()
                            ? "bg-rose-950/20 border-rose-500/30"
                            : "bg-slate-950/40 border-slate-800"
                        }`}
                      >
                        <div class="flex items-center justify-between gap-2">
                          <div class="flex items-center gap-2.5 min-w-0">
                            <span class="text-[11px] font-mono text-slate-500 w-4 text-right shrink-0">
                              {idx() + 1}.
                            </span>
                            <FileVideo
                              class={`w-4 h-4 shrink-0 ${
                                isDone()
                                  ? "text-emerald-400"
                                  : isProcessing()
                                  ? "text-blue-400 animate-pulse"
                                  : "text-slate-400"
                              }`}
                            />
                            <div class="min-w-0">
                              <p class="text-xs font-semibold text-white font-mono truncate" title={item.filename}>
                                {item.filename}
                              </p>
                              <div class="flex flex-wrap items-center gap-2 text-[10px] text-slate-400 mt-0.5">
                                <span>{item.size_mb} MB</span>
                                <Show when={dims()}>
                                  <span>&bull; {dims()}</span>
                                </Show>
                                <Show when={item.probe?.fps}>
                                  <span>&bull; {item.probe!.fps} FPS</span>
                                </Show>
                                <Show when={item.probe?.is_portrait}>
                                  <span class="px-1 rounded bg-purple-500/20 text-purple-300 text-[9px]">9:16</span>
                                </Show>
                                <Show when={item.probe?.is_hdr}>
                                  <span class="px-1 rounded bg-amber-500/20 text-amber-300 text-[9px]">HDR</span>
                                </Show>
                              </div>
                            </div>
                          </div>

                          <div class="flex items-center gap-2 shrink-0">
                            <Show when={isProcessing()}>
                              <span class="flex items-center gap-1 text-xs text-blue-400 font-mono">
                                <RefreshCw class="w-3 h-3 animate-spin" />
                                {item.progress.toFixed(0)}%
                              </span>
                            </Show>
                            <Show when={isDone()}>
                              <span class="flex items-center gap-1.5 text-xs text-emerald-400 font-mono">
                                <CheckCircle2 class="w-3.5 h-3.5" />
                                {item.output_size_mb} MB
                                <span class="px-1 rounded bg-emerald-500/20 text-emerald-300 text-[9px]">
                                  -{item.reduction_percent}%
                                </span>
                              </span>
                            </Show>
                            <Show when={isFailed()}>
                              <span class="text-[10px] text-rose-400 font-mono max-w-[120px] truncate" title={item.error}>
                                {item.error || "Failed"}
                              </span>
                            </Show>
                            <Show when={item.status === "queued"}>
                              <span class="px-1.5 py-0.5 rounded bg-slate-800 text-slate-300 text-[10px]">Queued</span>
                            </Show>
                            <Show when={store.batchFsm.status() !== "active"}>
                              <button
                                type="button"
                                onClick={() => store.removeFromQueue(item.file_path)}
                                class="text-slate-500 hover:text-rose-400 p-1 cursor-pointer"
                              >
                                <X class="w-3.5 h-3.5" />
                              </button>
                            </Show>
                          </div>
                        </div>
                        <Show when={isProcessing()}>
                          <div class="mt-2 h-1.5 rounded-full bg-slate-800 overflow-hidden">
                            <div class="h-full bg-blue-500 transition-all" style={{ width: `${item.progress}%` }} />
                          </div>
                        </Show>
                      </div>
                    );
                  }}
                </For>
              </div>
            </div>
          </Show>
        </div>

        {/* Right: Profiles, Custom Tuning & Batch Runner */}
        <div class="lg:col-span-5 rounded-2xl border border-slate-800 bg-slate-900/60 p-4 space-y-4 shadow-md">
          <div>
            <h3 class="text-sm font-semibold text-white flex items-center gap-2">
              <SlidersHorizontal class="w-4 h-4 text-indigo-400" />
              Batch Optimization Profile
            </h3>
            <p class="text-xs text-slate-400 mt-0.5">
              Outputs automatically save to an <code class="font-mono text-slate-300">optimized</code> sub-folder.
            </p>
          </div>

          <div class="space-y-2">
            <button
              type="button"
              onClick={() => store.applyPreset("social")}
              class={`w-full p-3 rounded-xl border text-left transition-all cursor-pointer ${
                store.selectedPreset() === "social"
                  ? "bg-blue-600/15 border-blue-500 ring-1 ring-blue-500/30"
                  : "bg-slate-950/40 border-slate-800 hover:border-slate-700"
              }`}
            >
              <div class="flex items-center justify-between">
                <span class="text-xs font-bold text-white flex items-center gap-1.5">
                  <Sparkles class="w-3.5 h-3.5 text-blue-400" /> Social Media Ready
                </span>
                <span class="px-1.5 py-0.5 rounded bg-blue-500/20 text-blue-300 text-[10px]">Recommended</span>
              </div>
              <p class="text-[11px] text-slate-400 mt-1">1080p &bull; 30 FPS &bull; H.264 &bull; CRF 20 &bull; Max 12 Mbps</p>
            </button>

            <button
              type="button"
              onClick={() => store.applyPreset("smooth_60")}
              class={`w-full p-3 rounded-xl border text-left transition-all cursor-pointer ${
                store.selectedPreset() === "smooth_60"
                  ? "bg-purple-600/15 border-purple-500 ring-1 ring-purple-500/30"
                  : "bg-slate-950/40 border-slate-800 hover:border-slate-700"
              }`}
            >
              <div class="flex items-center justify-between">
                <span class="text-xs font-bold text-white flex items-center gap-1.5">
                  <RotateCw class="w-3.5 h-3.5 text-purple-400" /> High Motion (60 FPS)
                </span>
                <span class="px-1.5 py-0.5 rounded bg-purple-500/20 text-purple-300 text-[10px]">60 FPS</span>
              </div>
              <p class="text-[11px] text-slate-400 mt-1">1080p &bull; 60 FPS &bull; H.264 &bull; CRF 20 &bull; Max 16 Mbps</p>
            </button>

            <button
              type="button"
              onClick={() => store.applyPreset("high_4k")}
              class={`w-full p-3 rounded-xl border text-left transition-all cursor-pointer ${
                store.selectedPreset() === "high_4k"
                  ? "bg-emerald-600/15 border-emerald-500 ring-1 ring-emerald-500/30"
                  : "bg-slate-950/40 border-slate-800 hover:border-slate-700"
              }`}
            >
              <div class="flex items-center justify-between">
                <span class="text-xs font-bold text-white flex items-center gap-1.5">
                  <Monitor class="w-3.5 h-3.5 text-emerald-400" /> 4K Web Friendly
                </span>
                <span class="px-1.5 py-0.5 rounded bg-emerald-500/20 text-emerald-300 text-[10px]">UHD 4K</span>
              </div>
              <p class="text-[11px] text-slate-400 mt-1">4K (2160p) &bull; 30 FPS &bull; H.264 &bull; CRF 20 &bull; Max 28 Mbps</p>
            </button>
          </div>

          <div class="grid grid-cols-1 sm:grid-cols-2 gap-2 pt-2 border-t border-slate-800/60">
            <div class="p-2.5 rounded-lg bg-slate-950/40 border border-slate-800">
              <CustomSwitch checked={store.autoOrientation()} onChange={store.setAutoOrientation} label="Auto-Orientation" />
            </div>
            <div class="p-2.5 rounded-lg bg-slate-950/40 border border-slate-800">
              <CustomSwitch checked={store.toneMapHdr()} onChange={store.setToneMapHdr} label="Tone-Map HDR → SDR" />
            </div>
          </div>

          <div>
            <button
              type="button"
              onClick={() =>
                store.advancedFsm.transitionTo(
                  store.advancedFsm.status() === "active" ? "idle" : "active",
                  "Toggle custom tuning"
                )
              }
              class="text-xs text-slate-400 hover:text-slate-200 flex items-center gap-1.5 font-medium cursor-pointer"
            >
              <SlidersHorizontal class="w-3 h-3 text-blue-400" />
              <span>
                {store.advancedFsm.status() === "active"
                  ? "Hide Fine-Tuning"
                  : "Custom Tuning (CRF, Resolution, Bitrate)"}
              </span>
            </button>

            <Show when={store.advancedFsm.status() === "active"}>
              <div class="mt-2.5 p-3 rounded-lg bg-slate-950/60 border border-slate-800 space-y-3 text-xs">
                <div class="grid grid-cols-2 gap-3">
                  <div>
                    <label class="text-[11px] text-slate-300 block mb-1">Resolution</label>
                    <CustomSelect
                      value={store.targetRes()}
                      options={[
                        { value: "1080p", label: "1080p Full HD" },
                        { value: "720p", label: "720p HD" },
                        { value: "4k", label: "4K Ultra HD" },
                        { value: "source", label: "Source Native" },
                      ]}
                      onChange={(val) => {
                        store.setSelectedPreset("custom");
                        store.setTargetRes(val);
                      }}
                      class="w-full"
                    />
                  </div>
                  <div>
                    <label class="text-[11px] text-slate-300 block mb-1">Frame Rate</label>
                    <CustomSelect
                      value={String(store.targetFps())}
                      options={[
                        { value: "30", label: "30 FPS (Recommended)" },
                        { value: "60", label: "60 FPS" },
                        { value: "0", label: "Source FPS" },
                      ]}
                      onChange={(val) => {
                        store.setSelectedPreset("custom");
                        store.setTargetFps(Number(val));
                      }}
                      class="w-full"
                    />
                  </div>
                </div>
                <div>
                  <div class="flex justify-between mb-1">
                    <span class="text-[11px] text-slate-300">
                      CRF Quality: <strong class="text-blue-400 font-mono">{store.crf()}</strong>
                    </span>
                    <span class="text-[10px] text-slate-500">16 (High) &bull; 20 (Optimal)</span>
                  </div>
                  <input
                    type="range"
                    min="16"
                    max="26"
                    value={store.crf()}
                    onInput={(e) => {
                      store.setSelectedPreset("custom");
                      store.setCrf(Number(e.currentTarget.value));
                    }}
                    class="w-full accent-blue-500"
                  />
                </div>
              </div>
            </Show>
          </div>

          <div class="pt-2 border-t border-slate-800/60">
            <Switch>
              <Match when={store.batchFsm.data().phase === "idle"}>
                <button
                  type="button"
                  onClick={() => store.startBatch()}
                  disabled={store.queue().length === 0 || store.binFsm.status() !== "active"}
                  class="w-full py-3 rounded-xl text-sm font-semibold bg-gradient-to-r from-blue-600 via-indigo-600 to-purple-600 hover:from-blue-500 hover:to-indigo-500 text-white shadow-lg shadow-indigo-500/20 disabled:opacity-40 flex items-center justify-center gap-2 cursor-pointer"
                >
                  <Sparkles class="w-4 h-4" />
                  <span>
                    {store.queue().length > 0
                      ? `Optimize ${store.queue().length} Video${store.queue().length > 1 ? "s" : ""} into 'optimized' sub-folder`
                      : "Add Videos to Queue to Begin"}
                  </span>
                </button>
              </Match>

              <Match when={store.batchFsm.data().phase === "processing"}>
                <div class="space-y-3 p-4 rounded-xl bg-slate-950/70 border border-blue-500/40">
                  <div class="flex items-center justify-between text-xs">
                    <span class="text-blue-300 font-medium flex items-center gap-2 truncate">
                      <RefreshCw class="w-3.5 h-3.5 animate-spin text-blue-400 shrink-0" />
                      Processing ({store.batchFsm.data().currentIndex + 1}/{store.queue().length}):{" "}
                      <strong class="text-white font-mono truncate">{store.batchFsm.data().currentFile}</strong>
                    </span>
                    <span class="font-mono font-bold text-white text-sm shrink-0">
                      {store.batchFsm.data().overallProgress.toFixed(0)}%
                    </span>
                  </div>
                  <div class="h-2 rounded-full bg-slate-800 overflow-hidden">
                    <div
                      class="h-full bg-blue-500 transition-all"
                      style={{ width: `${store.batchFsm.data().overallProgress}%` }}
                    />
                  </div>
                  <div class="flex flex-wrap items-center justify-between gap-2 text-[11px] text-slate-400 font-mono">
                    <span>Speed: {store.batchFsm.data().speed}</span>
                    <span>FPS: {store.batchFsm.data().fps.toFixed(0)}</span>
                    <span>ETA: {store.batchFsm.data().etaSeconds}s</span>
                    <button
                      type="button"
                      onClick={() => store.cancelBatch()}
                      class="px-2.5 py-1 rounded bg-rose-600 hover:bg-rose-500 text-white font-sans cursor-pointer"
                    >
                      Cancel Batch
                    </button>
                  </div>
                </div>
              </Match>

              <Match when={store.batchFsm.data().phase === "completed"}>
                <div class="p-4 rounded-xl bg-emerald-950/30 border border-emerald-500/40 space-y-3">
                  <div class="flex items-center justify-between">
                    <span class="flex items-center gap-2 text-emerald-400 font-semibold text-xs">
                      <CheckCircle2 class="w-4 h-4" />
                      Saved to 'optimized' sub-folder!
                    </span>
                    <span class="px-2 py-0.5 rounded bg-emerald-500/20 text-emerald-300 text-[10px] font-mono">
                      Saved {store.batchFsm.data().totalReductionPercent}%
                    </span>
                  </div>
                  <div class="grid grid-cols-2 gap-2 p-2.5 rounded-lg bg-slate-950/60 border border-slate-800 text-xs font-mono">
                    <div>
                      <span class="text-[10px] text-slate-500 block">Total Original</span>
                      <strong class="text-slate-300">{store.batchFsm.data().totalOrigMb} MB</strong>
                    </div>
                    <div>
                      <span class="text-[10px] text-emerald-400 block">Total Optimized</span>
                      <strong class="text-emerald-400">{store.batchFsm.data().totalOutMb} MB</strong>
                    </div>
                  </div>
                  <div class="flex items-center justify-between gap-2">
                    <button
                      type="button"
                      onClick={() => store.clearQueue()}
                      class="h-8 px-3 rounded-lg border border-slate-700 text-xs text-slate-300 hover:bg-slate-800 cursor-pointer"
                    >
                      New Batch
                    </button>
                    <button
                      type="button"
                      onClick={() => store.openOutputFolder()}
                      class="h-8 px-3 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-xs font-semibold text-white flex items-center gap-1.5 cursor-pointer"
                    >
                      <FolderOpen class="w-3.5 h-3.5" /> Open 'optimized' Folder
                    </button>
                  </div>
                </div>
              </Match>

              <Match when={store.batchFsm.data().phase === "canceled"}>
                <div class="p-4 rounded-xl bg-amber-950/30 border border-amber-500/40 text-amber-300 text-xs flex items-center justify-between">
                  <span>Batch processing was canceled.</span>
                  <button
                    type="button"
                    onClick={() => store.clearQueue()}
                    class="h-7 px-2.5 rounded border border-amber-500/40 hover:bg-amber-950/50 cursor-pointer"
                  >
                    Reset
                  </button>
                </div>
              </Match>
            </Switch>
          </div>
        </div>
      </div>
    </div>
  );
}
