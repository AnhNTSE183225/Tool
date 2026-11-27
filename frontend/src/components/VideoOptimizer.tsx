import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { apiGet, apiPost } from "../api/client";
import { toast } from "../stores/toast";
import { FolderOpen, Play, Square, Video } from "lucide-solid";

interface VideoProbe {
  file_path: string;
  filename: string;
  width?: number;
  height?: number;
  fps?: number;
  bitrate_mbps?: number;
  duration_seconds?: number;
  size_mb: number;
  is_hdr?: boolean;
  warnings?: string[];
  error?: string;
}

export function VideoOptimizer() {
  const [ready, setReady] = createSignal(true);
  const [files, setFiles] = createSignal<VideoProbe[]>([]);
  const [resolution, setResolution] = createSignal("1080p");
  const [fps, setFps] = createSignal(30);
  const [crf, setCrf] = createSignal(20);
  const [toneMapHdr, setToneMapHdr] = createSignal(true);
  const [batchId, setBatchId] = createSignal<string | null>(null);
  const [progress, setProgress] = createSignal(0);
  const [statusText, setStatusText] = createSignal("Idle");

  let pollTimer: number | undefined;

  onMount(async () => {
    try {
      const st = await apiGet<{ ready: boolean }>("/api/video/status");
      setReady(st.ready);
    } catch {}
    onCleanup(() => {
      if (pollTimer) window.clearInterval(pollTimer);
    });
  });

  const pickFiles = async () => {
    try {
      const res = await apiPost<{ success: boolean; file_paths: string[] }>("/api/video/pick-files");
      if (res.success && res.file_paths.length) {
        const probed = await apiPost<{ items: VideoProbe[] }>("/api/video/probe-batch", {
          file_paths: res.file_paths,
        });
        setFiles(probed.items);
      }
    } catch (e: any) {
      toast.error(e.message);
    }
  };

  const startBatch = async () => {
    const paths = files().map((f) => f.file_path);
    if (!paths.length) return;
    try {
      const res = await apiPost<{ batch_id: string }>("/api/video/optimize-batch", {
        file_paths: paths,
        target_resolution: resolution(),
        target_fps: fps(),
        crf: crf(),
        tone_map_hdr: toneMapHdr(),
      });
      setBatchId(res.batch_id);
      setProgress(0);
      setStatusText("Optimizing...");

      pollTimer = window.setInterval(async () => {
        if (document.hidden || !batchId()) return;
        try {
          const b = await apiGet<{ status: string; progress: number; completed: number; total: number; current_file: string }>(
            `/api/video/batch/${batchId()}`
          );
          setProgress(b.progress);
          setStatusText(`${b.completed}/${b.total} — ${b.current_file}`);
          if (b.status !== "active") {
            window.clearInterval(pollTimer);
            setBatchId(null);
            toast.success("Batch optimization finished!");
          }
        } catch {}
      }, 800);
    } catch (e: any) {
      toast.error(e.message);
    }
  };

  const cancelBatch = async () => {
    if (!batchId()) return;
    await apiPost(`/api/video/cancel-batch/${batchId()}`);
    if (pollTimer) window.clearInterval(pollTimer);
    setBatchId(null);
    setStatusText("Cancelled");
  };

  return (
    <div class="space-y-4">
      <div class="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800 pb-3">
        <div>
          <h2 class="text-lg font-bold text-white flex items-center gap-2">
            <Video class="w-5 h-5 text-blue-400" />
            Video Optimizer
          </h2>
          <p class="text-xs text-slate-400">H.264 FastStart MP4 conversion with HDR tone mapping</p>
        </div>

        <div class="flex gap-2">
          <button
            onClick={pickFiles}
            class="px-3 py-1.5 rounded-lg border border-slate-700 bg-slate-800 hover:bg-slate-700 text-xs text-slate-200 flex items-center gap-1.5 cursor-pointer"
          >
            <FolderOpen class="w-4 h-4 text-blue-400" />
            Select Videos
          </button>
          <Show when={batchId()} fallback={
            <button
              onClick={startBatch}
              disabled={!files().length || !ready()}
              class="px-4 py-1.5 rounded-lg bg-blue-600 hover:bg-blue-500 text-xs font-semibold text-white flex items-center gap-1.5 cursor-pointer disabled:opacity-40"
            >
              <Play class="w-3.5 h-3.5" />
              Optimize ({files().length})
            </button>
          }>
            <button
              onClick={cancelBatch}
              class="px-4 py-1.5 rounded-lg bg-rose-600 hover:bg-rose-500 text-xs font-semibold text-white flex items-center gap-1.5 cursor-pointer"
            >
              <Square class="w-3.5 h-3.5" />
              Cancel
            </button>
          </Show>
        </div>
      </div>

      <div class="rounded-xl border border-slate-800 bg-slate-900/60 p-4 grid grid-cols-2 sm:grid-cols-4 gap-3 text-xs">
        <div>
          <label class="text-slate-400 block mb-1">Resolution</label>
          <select
            value={resolution()}
            onChange={(e) => setResolution(e.currentTarget.value)}
            class="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-slate-200"
          >
            <option value="1080p">1080p</option>
            <option value="720p">720p</option>
            <option value="4k">4K</option>
            <option value="original">Original</option>
          </select>
        </div>
        <div>
          <label class="text-slate-400 block mb-1">Target FPS</label>
          <input
            type="number"
            value={fps()}
            onInput={(e) => setFps(Number(e.currentTarget.value))}
            class="w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-slate-200"
          />
        </div>
        <div>
          <label class="text-slate-400 block mb-1">CRF Quality ({crf()})</label>
          <input
            type="range"
            min="14"
            max="28"
            value={crf()}
            onInput={(e) => setCrf(Number(e.currentTarget.value))}
            class="w-full accent-blue-500 mt-1"
          />
        </div>
        <div class="flex items-end pb-1">
          <label class="flex items-center gap-2 text-slate-300 cursor-pointer">
            <input type="checkbox" checked={toneMapHdr()} onChange={(e) => setToneMapHdr(e.currentTarget.checked)} />
            HDR → SDR BT.709
          </label>
        </div>
      </div>

      <Show when={batchId()}>
        <div class="rounded-xl border border-blue-500/30 bg-blue-950/20 p-3 space-y-2">
          <div class="flex justify-between text-xs text-blue-200">
            <span class="truncate">{statusText()}</span>
            <span class="font-mono">{progress().toFixed(0)}%</span>
          </div>
          <div class="h-1.5 rounded-full bg-slate-800 overflow-hidden">
            <div class="h-full bg-blue-500 transition-all" style={{ width: `${progress()}%` }} />
          </div>
        </div>
      </Show>

      <div class="flex flex-wrap items-stretch gap-3">
        <For each={files()}>
          {(f) => (
            <div class="flex-1 min-w-[260px] rounded-xl border border-slate-800 bg-slate-900/50 p-3 space-y-1.5 text-xs">
              <div class="font-semibold text-white truncate">{f.filename}</div>
              <div class="text-slate-400 font-mono text-[11px]">
                {f.width}x{f.height} • {f.fps} fps • {f.size_mb} MB
              </div>
              <Show when={f.is_hdr}>
                <span class="inline-block px-1.5 py-0.5 rounded bg-amber-500/20 text-amber-300 text-[10px]">
                  HDR Detected
                </span>
              </Show>
            </div>
          )}
        </For>
      </div>
    </div>
  );
}
