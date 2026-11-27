import { createSignal, For, onMount, Show } from "solid-js";
import { apiGet, apiPost } from "../api/client";
import { createEntityFsm } from "../stores/fsm";
import { toast } from "../stores/toast";
import { resolveEntityStatus } from "../types/fsm";
import { CustomSelect } from "./ui/CustomSelect";
import { CustomSwitch } from "./ui/CustomSwitch";
import { FolderOpen, Play, Square, Video } from "lucide-solid";

interface VideoProbe {
  file_path: string;
  filename: string;
  width?: number;
  height?: number;
  fps?: number;
  size_mb: number;
  is_hdr?: boolean;
}

interface BatchState {
  batchId: string | null;
  progress: number;
  statusText: string;
}

export function VideoOptimizer() {
  const [files, setFiles] = createSignal<VideoProbe[]>([]);
  const [resolution, setResolution] = createSignal("1080p");
  const [fps, setFps] = createSignal(30);
  const [crf, setCrf] = createSignal(20);
  const [toneMapHdr, setToneMapHdr] = createSignal(true);

  const binFsm = createEntityFsm<null>("video-optimizer:binaries", null, "idle");
  const batchFsm = createEntityFsm<BatchState>(
    "video-optimizer:batch",
    { batchId: null, progress: 0, statusText: "Idle" },
    "idle"
  );

  onMount(async () => {
    try {
      const st = await apiGet<{ ready: boolean }>("/api/video/status");
      binFsm.transitionTo(st.ready ? "active" : "disconnected", "Checked ffmpeg/ffprobe availability");
    } catch {
      binFsm.transitionTo("error", "Failed to query video status");
    }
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
      batchFsm.transitionTo("active", "Batch optimization started", {
        batchId: res.batch_id,
        progress: 0,
        statusText: "Optimizing...",
      });

      batchFsm.setIntervalTracked(async () => {
        const bid = batchFsm.data().batchId;
        if (document.hidden || !bid) return;
        try {
          const b = await apiGet<{
            status: string;
            progress: number;
            completed: number;
            total: number;
            current_file: string;
          }>(`/api/video/batch/${bid}`);
          const next = resolveEntityStatus(b);
          batchFsm.setData({
            batchId: next === "active" ? bid : null,
            progress: b.progress,
            statusText: `${b.completed}/${b.total} — ${b.current_file}`,
          });
          if (next !== "active") {
            batchFsm.transitionTo(next, "Batch optimization finished", {
              batchId: null,
              progress: 100,
              statusText: "Completed",
            });
            toast.success("Batch optimization finished!");
          }
        } catch {}
      }, 800);
    } catch (e: any) {
      batchFsm.transitionTo("error", e.message, undefined, e.message);
      toast.error(e.message);
    }
  };

  const cancelBatch = async () => {
    const bid = batchFsm.data().batchId;
    if (!bid) return;
    await apiPost(`/api/video/cancel-batch/${bid}`);
    batchFsm.transitionTo("idle", "Batch cancelled by user", {
      batchId: null,
      progress: 0,
      statusText: "Cancelled",
    });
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
          <Show
            when={batchFsm.status() === "active"}
            fallback={
              <button
                onClick={startBatch}
                disabled={!files().length || binFsm.status() !== "active"}
                class="px-4 py-1.5 rounded-lg bg-blue-600 hover:bg-blue-500 text-xs font-semibold text-white flex items-center gap-1.5 cursor-pointer disabled:opacity-40"
              >
                <Play class="w-3.5 h-3.5" />
                Optimize ({files().length})
              </button>
            }
          >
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
          <CustomSelect
            value={resolution()}
            options={[
              { value: "1080p", label: "1080p" },
              { value: "720p", label: "720p" },
              { value: "4k", label: "4K" },
              { value: "original", label: "Original" },
            ]}
            onChange={setResolution}
            class="w-full"
          />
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
          <CustomSwitch checked={toneMapHdr()} onChange={setToneMapHdr} label="HDR → SDR BT.709" />
        </div>
      </div>

      <Show when={batchFsm.status() === "active"}>
        <div class="rounded-xl border border-blue-500/30 bg-blue-950/20 p-3 space-y-2">
          <div class="flex justify-between text-xs text-blue-200">
            <span class="truncate">{batchFsm.data().statusText}</span>
            <span class="font-mono">{batchFsm.data().progress.toFixed(0)}%</span>
          </div>
          <div class="h-1.5 rounded-full bg-slate-800 overflow-hidden">
            <div class="h-full bg-blue-500 transition-all" style={{ width: `${batchFsm.data().progress}%` }} />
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
