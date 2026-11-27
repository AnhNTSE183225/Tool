import { For, Match, Show, Switch } from "solid-js";
import { OverlayRemoverStore } from "../../stores/overlayRemoverStore";
import { OverlayViewMode } from "../../types/overlayRemover";
import { ChevronLeft, ChevronRight, Crop, Pause, Play, RotateCw, Zap } from "lucide-solid";

function formatTime(secs: number): string {
  const m = Math.floor(secs / 60);
  const s = Math.floor(secs % 60);
  const ms = Math.floor((secs % 1) * 100);
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}.${String(ms).padStart(2, "0")}`;
}

export function OverlayCanvas(props: { store: OverlayRemoverStore }) {
  let videoEl: HTMLVideoElement | undefined;
  let containerEl: HTMLDivElement | undefined;

  const videoW = () => props.store.previewFsm.data()?.width || props.store.videoProbe()?.width || 720;
  const videoH = () => props.store.previewFsm.data()?.height || props.store.videoProbe()?.height || 1280;
  const roiLeftPct = () => Math.min(100, Math.max(0, (props.store.roiX() / videoW()) * 100));
  const roiTopPct = () => Math.min(100, Math.max(0, (props.store.roiY() / videoH()) * 100));
  const roiWidthPct = () => Math.min(100 - roiLeftPct(), Math.max(1, (props.store.roiW() / videoW()) * 100));
  const roiHeightPct = () => Math.min(100 - roiTopPct(), Math.max(1, (props.store.roiH() / videoH()) * 100));

  const startSplitDrag = (e: MouseEvent) => {
    e.preventDefault();
    const onMove = (me: MouseEvent) => {
      if (!containerEl) return;
      const rect = containerEl.getBoundingClientRect();
      const pct = Math.max(0, Math.min(100, ((me.clientX - rect.left) / rect.width) * 100));
      props.store.setSplitPos(pct);
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  const handleSeek = (sec: number) => {
    if (!videoEl) return;
    videoEl.currentTime = sec;
    props.store.setCurrentTime(sec);
    if (props.store.playbackFsm.status() !== "active") {
      void props.store.requestPreview(sec * 1000);
    }
  };

  const stepFrame = (delta: number) => {
    if (!videoEl) return;
    const fps = props.store.videoProbe()?.fps || 30;
    const maxDur = props.store.duration() || 100;
    const next = Math.max(0, Math.min(maxDur, videoEl.currentTime + delta / fps));
    videoEl.currentTime = next;
    props.store.setCurrentTime(next);
    void props.store.requestPreview(next * 1000);
  };

  const togglePlay = () => {
    if (!videoEl) return;
    if (props.store.playbackFsm.status() === "active") videoEl.pause();
    else void videoEl.play();
  };

  return (
    <div class="rounded-2xl border border-slate-800/90 bg-slate-900/50 overflow-hidden shadow-md">
      {/* Top Toolbar */}
      <div class="px-3 py-2 border-b border-slate-800/80 flex items-center justify-between text-xs bg-slate-950/40 flex-wrap gap-2">
        <div class="flex items-center gap-1.5">
          <span class="text-slate-400 text-[11px] font-medium">View:</span>
          <div class="flex items-center gap-1 bg-slate-900 p-0.5 rounded-lg border border-slate-800">
            <For
              each={[
                { id: "split" as OverlayViewMode, label: "Split Slider" },
                { id: "side" as OverlayViewMode, label: "Side-by-Side" },
                { id: "preview" as OverlayViewMode, label: "Restored Only" },
                { id: "original" as OverlayViewMode, label: "Original Only" },
              ]}
            >
              {(tab) => (
                <button
                  type="button"
                  onClick={() => props.store.setViewMode(tab.id)}
                  class={`px-2 py-0.5 rounded text-[11px] font-medium cursor-pointer transition-colors ${
                    props.store.viewMode() === tab.id ? "bg-slate-800 text-white" : "text-slate-400 hover:text-slate-200"
                  }`}
                >
                  {tab.label}
                </button>
              )}
            </For>
          </div>
        </div>

        <div class="flex items-center gap-2">
          <Show when={props.store.useRoi()}>
            <button
              type="button"
              onClick={() => props.store.setShowRoiBox((v) => !v)}
              class={`flex items-center gap-1 px-2 py-0.5 rounded text-[10px] font-mono border cursor-pointer ${
                props.store.showRoiBox()
                  ? "bg-cyan-950/40 border-cyan-500/40 text-cyan-300"
                  : "bg-slate-900 border-slate-800 text-slate-500"
              }`}
            >
              <Crop class="w-3 h-3" />
              <span>ROI Box: {props.store.showRoiBox() ? "ON" : "OFF"}</span>
            </button>
          </Show>
          <Show when={props.store.previewFsm.data()?.latency_ms}>
            <span class="flex items-center gap-1 text-[11px] font-mono text-emerald-400 bg-emerald-950/40 px-2 py-0.5 rounded border border-emerald-500/20">
              <Zap class="w-3 h-3" />
              {props.store.previewFsm.data()!.latency_ms} ms
            </span>
          </Show>
        </div>
      </div>

      {/* Canvas Container */}
      <div
        ref={containerEl}
        class="relative aspect-video bg-black flex items-center justify-center overflow-hidden select-none"
      >
        <video
          ref={videoEl}
          src={
            props.store.videoPath()
              ? `/api/overlay-remover/stream?path=${encodeURIComponent(props.store.videoPath())}`
              : undefined
          }
          class={`w-full h-full object-contain ${
            props.store.playbackFsm.status() !== "active" && props.store.previewFsm.data() ? "hidden" : "block"
          }`}
          onTimeUpdate={() => {
            if (videoEl) props.store.setCurrentTime(videoEl.currentTime);
          }}
          onLoadedMetadata={() => {
            if (videoEl) props.store.setDuration(videoEl.duration);
          }}
          onPlay={() => props.store.playbackFsm.transitionTo("active", "Playing video stream")}
          onPause={() => {
            props.store.playbackFsm.transitionTo("idle", "Paused video stream");
            if (videoEl) void props.store.requestPreview(videoEl.currentTime * 1000);
          }}
          controls={false}
        />

        <Show when={props.store.playbackFsm.status() !== "active" && props.store.previewFsm.data()}>
          <Switch>
            <Match when={props.store.viewMode() === "split"}>
              <div class="relative w-full h-full">
                <img
                  src={props.store.previewFsm.data()!.original_image}
                  alt="Original"
                  class="absolute inset-0 w-full h-full object-contain pointer-events-none"
                />
                <div
                  class="absolute inset-0 w-full h-full overflow-hidden"
                  style={{ "clip-path": `inset(0 0 0 ${props.store.splitPos()}%)` }}
                >
                  <img
                    src={props.store.previewFsm.data()!.preview_image}
                    alt="Restored"
                    class="absolute inset-0 w-full h-full object-contain pointer-events-none"
                  />
                </div>
                <Show when={props.store.useRoi() && props.store.showRoiBox()}>
                  <div
                    class="absolute border border-cyan-400/80 pointer-events-none z-10 shadow-[0_0_8px_rgba(34,211,238,0.4)]"
                    style={{
                      left: `${roiLeftPct()}%`,
                      top: `${roiTopPct()}%`,
                      width: `${roiWidthPct()}%`,
                      height: `${roiHeightPct()}%`,
                    }}
                  >
                    <span class="absolute -top-4 left-0 text-[9px] font-mono bg-cyan-950/90 text-cyan-300 px-1 rounded border border-cyan-500/40">
                      ROI [{props.store.roiW()}×{props.store.roiH()}]
                    </span>
                  </div>
                </Show>
                <div
                  class="absolute top-0 bottom-0 w-0.5 bg-white shadow-[0_0_10px_rgba(255,255,255,0.7)] cursor-ew-resize z-20"
                  style={{ left: `${props.store.splitPos()}%` }}
                  onMouseDown={startSplitDrag}
                >
                  <div class="absolute top-1/2 -translate-y-1/2 -translate-x-1/2 w-7 h-7 rounded-full bg-slate-900 border border-white/80 shadow-lg flex items-center justify-center text-white text-[10px]">
                    ↔
                  </div>
                </div>
                <span class="absolute top-2 left-2 px-2 py-0.5 rounded bg-black/70 text-[10px] font-mono text-slate-300 pointer-events-none z-10">
                  Original
                </span>
                <span class="absolute top-2 right-2 px-2 py-0.5 rounded bg-rose-950/80 border border-rose-500/40 text-[10px] font-mono text-rose-300 pointer-events-none z-10">
                  Restored Preview
                </span>
              </div>
            </Match>

            <Match when={props.store.viewMode() === "side"}>
              <div class="w-full h-full grid grid-cols-2 gap-1 p-1">
                <div class="relative w-full h-full bg-slate-950 flex items-center justify-center overflow-hidden rounded">
                  <img src={props.store.previewFsm.data()!.original_image} alt="Original" class="w-full h-full object-contain" />
                  <span class="absolute top-2 left-2 px-1.5 py-0.5 rounded bg-black/70 text-[10px] font-mono text-slate-300">
                    Original
                  </span>
                </div>
                <div class="relative w-full h-full bg-slate-950 flex items-center justify-center overflow-hidden rounded">
                  <img src={props.store.previewFsm.data()!.preview_image} alt="Restored" class="w-full h-full object-contain" />
                  <span class="absolute top-2 right-2 px-1.5 py-0.5 rounded bg-rose-950/80 border border-rose-500/40 text-[10px] font-mono text-rose-300">
                    Restored Preview
                  </span>
                </div>
              </div>
            </Match>

            <Match when={props.store.viewMode() === "preview"}>
              <div class="relative w-full h-full">
                <img src={props.store.previewFsm.data()!.preview_image} alt="Restored" class="w-full h-full object-contain" />
                <span class="absolute top-2 right-2 px-2 py-0.5 rounded bg-rose-950/80 border border-rose-500/40 text-[10px] font-mono text-rose-300">
                  Restored Only
                </span>
              </div>
            </Match>

            <Match when={props.store.viewMode() === "original"}>
              <div class="relative w-full h-full">
                <img src={props.store.previewFsm.data()!.original_image} alt="Original" class="w-full h-full object-contain" />
                <span class="absolute top-2 left-2 px-2 py-0.5 rounded bg-black/70 text-[10px] font-mono text-slate-300">
                  Original Only
                </span>
              </div>
            </Match>
          </Switch>
        </Show>

        <Show when={props.store.previewFsm.status() === "loading"}>
          <div class="absolute top-3 right-3 bg-slate-900/85 border border-slate-700 px-2.5 py-1 rounded-md flex items-center gap-1.5 text-[11px] text-slate-300 z-30">
            <RotateCw class="w-3 h-3 animate-spin text-rose-400" />
            <span>Computing frame...</span>
          </div>
        </Show>
      </div>

      {/* Scrubber Bar */}
      <div class="p-3 bg-slate-950/60 border-t border-slate-800/80 flex flex-wrap items-center gap-2.5">
        <button
          type="button"
          onClick={togglePlay}
          disabled={!props.store.videoPath()}
          class="h-8 w-8 rounded-lg border border-slate-700 bg-slate-800 hover:bg-slate-700 text-slate-200 flex items-center justify-center cursor-pointer disabled:opacity-40"
        >
          <Show when={props.store.playbackFsm.status() === "active"} fallback={<Play class="w-3.5 h-3.5" />}>
            <Pause class="w-3.5 h-3.5" />
          </Show>
        </button>
        <div class="flex items-center gap-1">
          <button
            type="button"
            onClick={() => stepFrame(-1)}
            disabled={props.store.playbackFsm.status() === "active" || !props.store.videoPath()}
            class="h-8 px-2 rounded text-xs text-slate-400 hover:text-white flex items-center cursor-pointer disabled:opacity-40"
          >
            <ChevronLeft class="w-3.5 h-3.5" /> -1f
          </button>
          <button
            type="button"
            onClick={() => stepFrame(1)}
            disabled={props.store.playbackFsm.status() === "active" || !props.store.videoPath()}
            class="h-8 px-2 rounded text-xs text-slate-400 hover:text-white flex items-center cursor-pointer disabled:opacity-40"
          >
            +1f <ChevronRight class="w-3.5 h-3.5" />
          </button>
        </div>
        <input
          type="range"
          min="0"
          max={props.store.duration() || 100}
          step="0.033"
          value={props.store.currentTime()}
          onInput={(e) => handleSeek(Number(e.currentTarget.value))}
          class="flex-1 min-w-[120px] accent-rose-500 cursor-pointer"
        />
        <span class="text-[11px] font-mono text-slate-400 shrink-0">
          {formatTime(props.store.currentTime())} / {formatTime(props.store.duration())}
        </span>
      </div>
    </div>
  );
}
