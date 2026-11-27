import { createSignal, Show } from "solid-js";
import { apiGet, apiPost } from "../api/client";
import { createEntityFsm } from "../stores/fsm";
import { toast } from "../stores/toast";
import { resolveEntityStatus } from "../types/fsm";
import { Eye, FolderOpen, Play, Wand2 } from "lucide-solid";

export function OverlayRemover() {
  const [videoPath, setVideoPath] = createSignal("");
  const [durationMs, setDurationMs] = createSignal(10000);
  const [timestampMs, setTimestampMs] = createSignal(1000);
  const [roi, setRoi] = createSignal<[number, number, number, number]>([100, 100, 240, 120]);
  const [previewOrig, setPreviewOrig] = createSignal<string | null>(null);
  const [previewClean, setPreviewClean] = createSignal<string | null>(null);

  const jobFsm = createEntityFsm<{ jobId: string | null; progress: number }>(
    "overlay-remover:job",
    { jobId: null, progress: 0 },
    "idle"
  );

  const pickVideo = async () => {
    try {
      const res = await apiPost<{ success: boolean; file_path?: string }>("/api/overlay-remover/pick-file");
      if (res.success && res.file_path) {
        setVideoPath(res.file_path);
        const probe = await apiPost<{ duration_seconds: number }>("/api/overlay-remover/probe", {
          path: res.file_path,
        });
        setDurationMs(Math.max(1000, Math.round(probe.duration_seconds * 1000)));
        const detected = await apiPost<{ roi: [number, number, number, number] }>(
          "/api/overlay-remover/detect-settings",
          { path: res.file_path }
        );
        if (detected.roi) setRoi(detected.roi);
      }
    } catch (e: any) {
      toast.error(e.message);
    }
  };

  const renderPreview = async () => {
    if (!videoPath()) return;
    try {
      const res = await apiPost<{ original: string; cleaned: string }>("/api/overlay-remover/preview-frame", {
        path: videoPath(),
        timestamp_ms: timestampMs(),
        roi: roi(),
      });
      setPreviewOrig(res.original);
      setPreviewClean(res.cleaned);
    } catch (e: any) {
      toast.error(e.message);
    }
  };

  const startProcess = async () => {
    if (!videoPath()) return;
    try {
      const res = await apiPost<{ job_id: string }>("/api/overlay-remover/process-video", {
        path: videoPath(),
        roi: roi(),
      });
      jobFsm.transitionTo("active", "Overlay removal started", { jobId: res.job_id, progress: 0 });
      jobFsm.setIntervalTracked(async () => {
        const jid = jobFsm.data().jobId;
        if (document.hidden || !jid) return;
        const st = await apiGet<{ status: string; progress: number; output_path?: string }>(
          `/api/overlay-remover/job-status/${jid}`
        );
        const next = resolveEntityStatus(st);
        jobFsm.setData({ jobId: next === "active" ? jid : null, progress: st.progress });
        if (next !== "active") {
          jobFsm.transitionTo(next, "Overlay job finished", { jobId: null, progress: 100 });
          toast.success(`Saved cleaned video: ${st.output_path || ""}`);
        }
      }, 800);
    } catch (e: any) {
      jobFsm.transitionTo("error", e.message, undefined, e.message);
      toast.error(e.message);
    }
  };

  return (
    <div class="space-y-4">
      <div class="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800 pb-3">
        <div>
          <h2 class="text-lg font-bold text-white flex items-center gap-2">
            <Wand2 class="w-5 h-5 text-rose-400" />
            Overlay Remover
          </h2>
          <p class="text-xs text-slate-400">Live 1-frame preview and static watermark / overlay removal</p>
        </div>

        <div class="flex gap-2">
          <button
            onClick={pickVideo}
            class="px-3 py-1.5 rounded-lg border border-slate-700 bg-slate-800 hover:bg-slate-700 text-xs text-slate-200 flex items-center gap-1.5 cursor-pointer"
          >
            <FolderOpen class="w-4 h-4 text-rose-400" />
            Select Video
          </button>
          <button
            onClick={renderPreview}
            disabled={!videoPath()}
            class="px-3 py-1.5 rounded-lg border border-slate-700 bg-slate-800 hover:bg-slate-700 text-xs text-slate-200 flex items-center gap-1.5 cursor-pointer disabled:opacity-40"
          >
            <Eye class="w-3.5 h-3.5" />
            Preview Frame
          </button>
          <button
            onClick={startProcess}
            disabled={!videoPath() || jobFsm.status() === "active"}
            class="px-4 py-1.5 rounded-lg bg-rose-600 hover:bg-rose-500 text-xs font-semibold text-white flex items-center gap-1.5 cursor-pointer disabled:opacity-40"
          >
            <Play class="w-3.5 h-3.5" />
            Process Video
          </button>
        </div>
      </div>

      <Show when={videoPath()}>
        <div class="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-3 text-xs">
          <div class="font-mono text-slate-300 truncate">{videoPath()}</div>
          <div class="space-y-1">
            <div class="flex justify-between text-slate-400">
              <span>Preview Timestamp</span>
              <span class="font-mono">{(timestampMs() / 1000).toFixed(2)}s</span>
            </div>
            <input
              type="range"
              min="0"
              max={durationMs()}
              value={timestampMs()}
              onInput={(e) => setTimestampMs(Number(e.currentTarget.value))}
              class="w-full accent-rose-500"
            />
          </div>
          <div class="grid grid-cols-4 gap-2">
            {(["X", "Y", "Width", "Height"] as const).map((label, idx) => (
              <div>
                <label class="text-slate-400 block mb-1">{label}</label>
                <input
                  type="number"
                  value={roi()[idx]}
                  onInput={(e) => {
                    const next = [...roi()] as [number, number, number, number];
                    next[idx] = Number(e.currentTarget.value);
                    setRoi(next);
                  }}
                  class="w-full rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-slate-200 font-mono"
                />
              </div>
            ))}
          </div>
        </div>
      </Show>

      <Show when={jobFsm.status() === "active"}>
        <div class="rounded-xl border border-rose-500/30 bg-rose-950/20 p-3 space-y-1.5">
          <div class="flex justify-between text-xs text-rose-200">
            <span>Processing video...</span>
            <span class="font-mono">{jobFsm.data().progress.toFixed(0)}%</span>
          </div>
          <div class="h-1.5 rounded-full bg-slate-800 overflow-hidden">
            <div class="h-full bg-rose-500 transition-all" style={{ width: `${jobFsm.data().progress}%` }} />
          </div>
        </div>
      </Show>

      <Show when={previewOrig() && previewClean()}>
        <div class="grid grid-cols-1 md:grid-cols-2 gap-4">
          <div class="rounded-xl border border-slate-800 bg-slate-900/50 p-2 space-y-1">
            <div class="text-[11px] font-semibold text-slate-400 px-1">Original</div>
            <img src={previewOrig()!} class="w-full rounded-lg" alt="Original frame" />
          </div>
          <div class="rounded-xl border border-slate-800 bg-slate-900/50 p-2 space-y-1">
            <div class="text-[11px] font-semibold text-emerald-400 px-1">Cleaned</div>
            <img src={previewClean()!} class="w-full rounded-lg" alt="Cleaned frame" />
          </div>
        </div>
      </Show>
    </div>
  );
}
