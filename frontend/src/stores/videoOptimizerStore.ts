import { createMemo, createSignal } from "solid-js";
import { apiGet, apiPost } from "../api/client";
import { createEntityFsm } from "./fsm";
import { toast } from "./toast";
import { resolveEntityStatus } from "../types/fsm";
import { VideoBatchSummary, VideoPreset, VideoProbeInfo, VideoQueueItem } from "../types/videoOptimizer";

export function createVideoOptimizerStore() {
  const [queue, setQueue] = createSignal<VideoQueueItem[]>([]);
  const [manualPath, setManualPath] = createSignal("");
  const [selectedPreset, setSelectedPreset] = createSignal<VideoPreset>("social");
  const [targetRes, setTargetRes] = createSignal("1080p");
  const [targetFps, setTargetFps] = createSignal(30);
  const [crf, setCrf] = createSignal(20);
  const [maxrate, setMaxrate] = createSignal("12M");
  const [bufsize, setBufsize] = createSignal("24M");
  const [autoOrientation, setAutoOrientation] = createSignal(true);
  const [toneMapHdr, setToneMapHdr] = createSignal(true);

  const binFsm = createEntityFsm<null>("video-optimizer:binaries", null, "idle");
  const advancedFsm = createEntityFsm<null>("video-optimizer:advanced", null, "idle");
  const batchFsm = createEntityFsm<VideoBatchSummary>("video-optimizer:batch", {
    batchId: null,
    phase: "idle",
    overallProgress: 0,
    currentIndex: 0,
    currentFile: "",
    speed: "0x",
    fps: 0,
    etaSeconds: 0,
    totalOrigMb: 0,
    totalOutMb: 0,
    totalReductionPercent: 0,
  });

  const totalQueueSizeMb = createMemo(() => {
    const sum = queue().reduce((acc, it) => acc + (it.size_mb || 0), 0);
    return Math.round(sum * 10) / 10;
  });

  const completedCount = createMemo(() => queue().filter((q) => q.status === "completed").length);

  async function checkBinaries() {
    try {
      const st = await apiGet<{ ready: boolean }>("/api/video/status");
      binFsm.transitionTo(st.ready ? "active" : "disconnected", "Checked ffmpeg/ffprobe availability");
    } catch {
      binFsm.transitionTo("error", "Failed to query video status");
    }
  }

  function applyPreset(preset: VideoPreset) {
    setSelectedPreset(preset);
    if (preset === "social") {
      setTargetRes("1080p");
      setTargetFps(30);
      setCrf(20);
      setMaxrate("12M");
      setBufsize("24M");
    } else if (preset === "smooth_60") {
      setTargetRes("1080p");
      setTargetFps(60);
      setCrf(20);
      setMaxrate("16M");
      setBufsize("32M");
    } else if (preset === "high_4k") {
      setTargetRes("4k");
      setTargetFps(30);
      setCrf(20);
      setMaxrate("28M");
      setBufsize("56M");
    }
  }

  async function addFilesToQueue(files: { file_path: string; filename: string; size_mb: number }[]) {
    const existing = new Set(queue().map((q) => q.file_path));
    const fresh = files.filter((f) => f.file_path && !existing.has(f.file_path));
    if (!fresh.length) {
      toast.info("Selected files are already in the queue.");
      return;
    }

    const newItems: VideoQueueItem[] = fresh.map((f) => ({
      file_path: f.file_path,
      filename: f.filename,
      size_mb: f.size_mb || 0,
      status: "queued",
      progress: 0,
    }));
    setQueue((prev) => [...prev, ...newItems]);
    batchFsm.setData((prev) => ({ ...prev, phase: "idle" }));

    try {
      const data = await apiPost<{ items: (VideoProbeInfo & { error?: string })[] }>("/api/video/probe-batch", {
        file_paths: fresh.map((f) => f.file_path),
      });
      if (data.items) {
        setQueue((prev) =>
          prev.map((item) => {
            const m = data.items.find((it) => it && it.file_path === item.file_path);
            if (!m) return item;
            if (m.error) return { ...item, size_mb: m.size_mb || item.size_mb, error: m.error };
            return { ...item, size_mb: m.size_mb || item.size_mb, probe: m };
          })
        );
      }
    } catch {}

    toast.success(`Added ${newItems.length} video(s) to queue`);
  }

  async function handlePickFiles() {
    try {
      const res = await apiPost<{
        success: boolean;
        files?: { file_path: string; filename: string; size_mb: number }[];
        file_paths?: string[];
      }>("/api/video/pick-files");
      if (res.success && res.files?.length) {
        await addFilesToQueue(res.files);
      } else if (res.success && res.file_paths?.length) {
        await addFilesToQueue(
          res.file_paths.map((p) => ({
            file_path: p,
            filename: p.split(/[\\/]/).pop() || p,
            size_mb: 0,
          }))
        );
      }
    } catch (e: any) {
      toast.error(e.message || "Could not open file picker");
    }
  }

  async function handleAddManualPath() {
    const p = manualPath().trim();
    if (!p) return;
    setManualPath("");
    await addFilesToQueue([{ file_path: p, filename: p.split(/[\\/]/).pop() || p, size_mb: 0 }]);
  }

  function removeFromQueue(path: string) {
    if (batchFsm.status() === "active") return;
    setQueue((prev) => prev.filter((it) => it.file_path !== path));
  }

  function clearQueue() {
    if (batchFsm.status() === "active") return;
    setQueue([]);
    batchFsm.transitionTo("idle", "Cleared queue", {
      batchId: null,
      phase: "idle",
      overallProgress: 0,
      currentIndex: 0,
      currentFile: "",
      speed: "0x",
      fps: 0,
      etaSeconds: 0,
      totalOrigMb: 0,
      totalOutMb: 0,
      totalReductionPercent: 0,
    });
  }

  async function startBatch() {
    const paths = queue().map((q) => q.file_path);
    if (!paths.length) return;
    try {
      const res = await apiPost<{ batch_id: string }>("/api/video/optimize-batch", {
        file_paths: paths,
        preset: selectedPreset(),
        target_resolution: targetRes(),
        target_fps: targetFps(),
        crf: crf(),
        maxrate: maxrate(),
        bufsize: bufsize(),
        tone_map_hdr: toneMapHdr(),
      });
      batchFsm.transitionTo("active", "Batch optimization started", {
        batchId: res.batch_id,
        phase: "processing",
        overallProgress: 0,
        currentIndex: 0,
        currentFile: queue()[0]?.filename || "",
        speed: "0x",
        fps: 0,
        etaSeconds: 0,
        totalOrigMb: 0,
        totalOutMb: 0,
        totalReductionPercent: 0,
      });

      batchFsm.setIntervalTracked(async () => {
        const bid = batchFsm.data().batchId;
        if (document.hidden || !bid) return;
        try {
          const b = await apiGet<any>(`/api/video/batch/${bid}`);
          if (Array.isArray(b.items)) {
            setQueue((prev) =>
              prev.map((item, idx) => {
                const upd = b.items[idx];
                return upd
                  ? {
                      ...item,
                      status: upd.status,
                      progress: upd.progress,
                      output_path: upd.output_path,
                      output_size_mb: upd.output_size_mb,
                      reduction_percent: upd.reduction_percent,
                      error: upd.error,
                    }
                  : item;
              })
            );
          }

          const next = resolveEntityStatus(b);
          const wasCanceled = Array.isArray(b.items) && b.items.some((i: any) => i.status === "canceled");
          batchFsm.setData({
            batchId: next === "active" ? bid : null,
            phase: next === "active" ? "processing" : wasCanceled ? "canceled" : "completed",
            overallProgress: b.overall_progress ?? b.progress ?? 0,
            currentIndex: b.current_index ?? 0,
            currentFile: b.current_file ?? "",
            speed: b.speed ?? "0x",
            fps: b.current_fps ?? 0,
            etaSeconds: b.eta_seconds ?? 0,
            totalOrigMb: b.total_orig_mb ?? 0,
            totalOutMb: b.total_out_mb ?? 0,
            totalReductionPercent: b.total_reduction_percent ?? 0,
          });
          if (next !== "active") {
            batchFsm.transitionTo(next, wasCanceled ? "Batch canceled" : "Batch optimization finished");
            if (wasCanceled) toast.info("Batch optimization canceled");
            else toast.success("Batch optimization completed!");
          }
        } catch {}
      }, 750);
    } catch (e: any) {
      batchFsm.transitionTo("error", e.message, undefined, e.message);
      toast.error(e.message || "Failed to start batch optimization");
    }
  }

  async function cancelBatch() {
    const bid = batchFsm.data().batchId;
    if (!bid) return;
    await apiPost(`/api/video/cancel-batch/${bid}`).catch(() => {});
    batchFsm.transitionTo("idle", "Batch canceled", (prev) => ({
      ...prev,
      batchId: null,
      phase: "canceled",
    }));
    toast.info("Batch optimization canceled");
  }

  async function openOutputFolder() {
    const p = queue().find((q) => q.output_path)?.output_path || queue()[0]?.file_path;
    if (!p) return;
    await apiPost("/api/video/open-folder", { file_path: p }).catch(() => toast.error("Could not open folder"));
  }

  return {
    queue,
    manualPath,
    setManualPath,
    selectedPreset,
    targetRes,
    setTargetRes,
    targetFps,
    setTargetFps,
    crf,
    setCrf,
    autoOrientation,
    setAutoOrientation,
    toneMapHdr,
    setToneMapHdr,
    binFsm,
    advancedFsm,
    batchFsm,
    totalQueueSizeMb,
    completedCount,
    checkBinaries,
    applyPreset,
    handlePickFiles,
    handleAddManualPath,
    removeFromQueue,
    clearQueue,
    startBatch,
    cancelBatch,
    openOutputFolder,
    setSelectedPreset,
  };
}
