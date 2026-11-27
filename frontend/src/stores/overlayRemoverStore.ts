import { createSignal } from "solid-js";
import { apiGet, apiPost } from "../api/client";
import { createEntityFsm } from "./fsm";
import { toast } from "./toast";
import { resolveEntityStatus } from "../types/fsm";
import {
  DetectionResult,
  ExampleVideo,
  OverlayJobState,
  OverlayMode,
  OverlayViewMode,
  PreviewResponse,
  VideoProbeInfo,
} from "../types/overlayRemover";

export function createOverlayRemoverStore() {
  const [videoPath, setVideoPath] = createSignal("");
  const [videoProbe, setVideoProbe] = createSignal<VideoProbeInfo | null>(null);
  const [examples, setExamples] = createSignal<ExampleVideo[]>([]);
  const [detectionResult, setDetectionResult] = createSignal<DetectionResult | null>(null);

  const [viewMode, setViewMode] = createSignal<OverlayViewMode>("split");
  const [splitPos, setSplitPos] = createSignal(50);
  const [showRoiBox, setShowRoiBox] = createSignal(true);
  const [currentTime, setCurrentTime] = createSignal(0);
  const [duration, setDuration] = createSignal(0);

  const [mode, setMode] = createSignal<OverlayMode>("alpha_unmix");
  const [alpha, setAlpha] = createSignal(0.65);
  const [gain, setGain] = createSignal(1.0);
  const [feather, setFeather] = createSignal(14);
  const [kneeLimiting, setKneeLimiting] = createSignal(true);
  const [suppressEdges, setSuppressEdges] = createSignal(0.7);
  const [ambientModel, setAmbientModel] = createSignal("surface");
  const [denoiseChroma, setDenoiseChroma] = createSignal("medium");
  const [denoiseLuma, setDenoiseLuma] = createSignal("subtle");
  const [desaturate, setDesaturate] = createSignal(0.75);
  const [inpaintRadius, setInpaintRadius] = createSignal(3);
  const [inpaintMethod, setInpaintMethod] = createSignal("ns");

  const [useRoi, setUseRoi] = createSignal(true);
  const [roiX, setRoiX] = createSignal(60);
  const [roiY, setRoiY] = createSignal(184);
  const [roiW, setRoiW] = createSignal(600);
  const [roiH, setRoiH] = createSignal(903);

  const playbackFsm = createEntityFsm<null>("overlay:playback", null, "idle");
  const detectFsm = createEntityFsm<null>("overlay:detect", null, "idle");
  const previewFsm = createEntityFsm<PreviewResponse | null>("overlay:preview", null, "idle");
  const jobFsm = createEntityFsm<OverlayJobState>("overlay:job", {
    jobId: null,
    progress: 0,
    message: "",
  });

  let previewAbort: AbortController | null = null;
  let debounceTimer: number | undefined;

  async function probePath(path: string) {
    if (!path.trim()) {
      setVideoProbe(null);
      return;
    }
    try {
      const data = await apiPost<VideoProbeInfo>("/api/overlay-remover/probe", { path: path.trim() });
      setVideoProbe(data);
      setDuration(data.duration_seconds || 0);
      setRoiW((prev) => Math.min(prev, data.width));
      setRoiH((prev) => Math.min(prev, data.height));
    } catch {}
  }

  function applyDetection(data: DetectionResult) {
    setMode(data.mode);
    setAlpha(data.alpha);
    setGain(data.gain);
    setFeather(data.feather);
    setKneeLimiting(data.knee_limiting);
    setSuppressEdges(data.suppress_edges ?? 0.7);
    setDenoiseChroma(data.denoise_chroma);
    setDenoiseLuma(data.denoise_luma);
    if (data.roi && data.roi.length === 4) {
      setUseRoi(true);
      setRoiX(data.roi[0]);
      setRoiY(data.roi[1]);
      setRoiW(data.roi[2]);
      setRoiH(data.roi[3]);
    } else {
      setUseRoi(false);
    }
  }

  async function handleAutoDetect(pathOverride?: string) {
    const target = (pathOverride ?? videoPath()).trim();
    if (!target) {
      toast.error("Please select a video file first.");
      return;
    }
    detectFsm.transitionTo("loading", "Running temporal overlay detection");
    try {
      const data = await apiPost<DetectionResult>("/api/overlay-remover/detect-settings", {
        path: target,
        num_samples: 30,
      });
      setDetectionResult(data);
      applyDetection(data);
      detectFsm.transitionTo("idle", "Overlay detection finished");
      toast.success(`Detected ${data.overlay_label} (${data.elapsed_sec}s)`);
    } catch (e: any) {
      detectFsm.transitionTo("error", e.message, null, e.message);
      toast.error(e.message || "Detection failed");
    }
  }

  async function selectVideo(path: string, autoDetect = true) {
    setVideoPath(path);
    previewFsm.setData(null);
    setCurrentTime(0);
    await probePath(path);
    if (autoDetect) {
      await handleAutoDetect(path);
    }
    await requestPreview(0);
  }

  async function handlePickFile() {
    try {
      const res = await apiPost<{ success: boolean; file_path?: string; filename?: string }>(
        "/api/overlay-remover/pick-file"
      );
      if (res.success && res.file_path) {
        await selectVideo(res.file_path, true);
        toast.success(`Selected: ${res.filename || res.file_path}`);
      }
    } catch (e: any) {
      toast.error(e.message || "Failed to open file picker");
    }
  }

  async function loadExamples() {
    try {
      const res = await apiGet<{ examples: ExampleVideo[] }>("/api/overlay-remover/examples");
      setExamples(res.examples || []);
      if (res.examples?.length && !videoPath()) {
        const pref = res.examples.find((ex) => ex.name.includes("03_hhbsjsjnil")) || res.examples[0];
        await selectVideo(pref.path, true);
      }
    } catch {}
  }

  async function requestPreview(forcedTimeMs?: number) {
    const path = videoPath().trim();
    if (!path) return;
    if (previewAbort) previewAbort.abort();
    const ctrl = new AbortController();
    previewAbort = ctrl;

    const tsMs = forcedTimeMs !== undefined ? forcedTimeMs : currentTime() * 1000;
    previewFsm.transitionTo("loading", "Rendering preview frame");
    try {
      const res = await fetch("/api/overlay-remover/preview-frame", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        signal: ctrl.signal,
        body: JSON.stringify({
          path,
          timestamp_ms: Math.max(0, tsMs),
          mode: mode(),
          alpha: alpha(),
          gain: gain(),
          feather: feather(),
          knee_limiting: kneeLimiting(),
          suppress_edges: suppressEdges(),
          denoise_chroma: denoiseChroma(),
          denoise_luma: denoiseLuma(),
          ambient_model: ambientModel(),
          desaturate: desaturate(),
          inpaint_radius: inpaintRadius(),
          roi: useRoi() ? [roiX(), roiY(), roiW(), roiH()] : null,
        }),
      });
      if (!res.ok) throw new Error("Preview frame failed");
      const data: PreviewResponse = await res.json();
      previewFsm.transitionTo("idle", "Frame preview ready", data);
    } catch (e: any) {
      if (e.name !== "AbortError") {
        previewFsm.transitionTo("idle", "Preview aborted");
      }
    }
  }

  function schedulePreviewRefresh() {
    if (playbackFsm.status() === "active" || !videoPath().trim()) return;
    if (debounceTimer) window.clearTimeout(debounceTimer);
    debounceTimer = window.setTimeout(() => {
      void requestPreview();
    }, 60);
  }

  async function startExport() {
    const path = videoPath().trim();
    if (!path) return;
    jobFsm.transitionTo("active", "Starting full video export", {
      jobId: null,
      progress: 0,
      message: "Initializing background restoration...",
    });
    try {
      const res = await apiPost<{ job_id: string; output_path: string }>(
        "/api/overlay-remover/process-video",
        {
          path,
          mode: mode(),
          alpha: alpha(),
          gain: gain(),
          feather: feather(),
          knee_limiting: kneeLimiting(),
          suppress_edges: suppressEdges(),
          denoise_chroma: denoiseChroma(),
          denoise_luma: denoiseLuma(),
          ambient_model: ambientModel(),
          desaturate: desaturate(),
          inpaint_radius: inpaintRadius(),
          roi: useRoi() ? [roiX(), roiY(), roiW(), roiH()] : null,
        }
      );
      jobFsm.setData({
        jobId: res.job_id,
        progress: 0,
        message: "Processing video...",
        outputPath: res.output_path,
      });
      toast.success("Video restoration started in background!");

      jobFsm.setIntervalTracked(async () => {
        const jid = jobFsm.data().jobId;
        if (document.hidden || !jid) return;
        try {
          const st = await apiGet<{ status: string; progress: number; output_path?: string; error?: string }>(
            `/api/overlay-remover/job-status/${jid}`
          );
          const next = resolveEntityStatus(st);
          jobFsm.setData({
            jobId: next === "active" ? jid : null,
            progress: st.progress || 0,
            message: next === "active" ? `Processing video: ${(st.progress || 0).toFixed(1)}%` : "Completed",
            outputPath: st.output_path,
          });
          if (next !== "active") {
            jobFsm.transitionTo(next, "Overlay export finished", undefined, st.error);
            if (next === "error") toast.error(st.error || "Video processing failed");
            else toast.success(`Saved restored video: ${st.output_path || ""}`);
          }
        } catch {}
      }, 800);
    } catch (e: any) {
      jobFsm.transitionTo("error", e.message, undefined, e.message);
      toast.error(e.message || "Export failed");
    }
  }

  async function cancelExport() {
    const jid = jobFsm.data().jobId;
    if (!jid) return;
    await apiPost(`/api/overlay-remover/cancel-job/${jid}`).catch(() => {});
    jobFsm.transitionTo("idle", "Export cancelled", {
      jobId: null,
      progress: 0,
      message: "Cancelled",
    });
    toast.info("Cancelled restoration job");
  }

  async function openOutputFolder() {
    const p = jobFsm.data().outputPath || videoPath();
    if (!p) return;
    await apiPost("/api/overlay-remover/open-folder", { path: p }).catch(() => {});
  }

  return {
    videoPath,
    videoProbe,
    examples,
    detectionResult,
    viewMode,
    setViewMode,
    splitPos,
    setSplitPos,
    showRoiBox,
    setShowRoiBox,
    currentTime,
    setCurrentTime,
    duration,
    setDuration,
    mode,
    setMode,
    alpha,
    setAlpha,
    gain,
    setGain,
    feather,
    setFeather,
    kneeLimiting,
    setKneeLimiting,
    suppressEdges,
    setSuppressEdges,
    ambientModel,
    setAmbientModel,
    denoiseChroma,
    setDenoiseChroma,
    denoiseLuma,
    setDenoiseLuma,
    desaturate,
    setDesaturate,
    inpaintRadius,
    setInpaintRadius,
    inpaintMethod,
    setInpaintMethod,
    useRoi,
    setUseRoi,
    roiX,
    setRoiX,
    roiY,
    setRoiY,
    roiW,
    setRoiW,
    roiH,
    setRoiH,
    playbackFsm,
    detectFsm,
    previewFsm,
    jobFsm,
    probePath,
    applyDetection,
    handleAutoDetect,
    selectVideo,
    handlePickFile,
    loadExamples,
    requestPreview,
    schedulePreviewRefresh,
    startExport,
    cancelExport,
    openOutputFolder,
    clearVideo: () => {
      setVideoPath("");
      setVideoProbe(null);
      setDetectionResult(null);
      previewFsm.setData(null);
    },
  };
}

export type OverlayRemoverStore = ReturnType<typeof createOverlayRemoverStore>;
