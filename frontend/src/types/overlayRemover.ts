export interface ExampleVideo {
  name: string;
  path: string;
  size_mb: number;
}

export interface VideoProbeInfo {
  file_path: string;
  filename: string;
  size_mb: number;
  width: number;
  height: number;
  fps: number;
  total_frames: number;
  duration_seconds: number;
  duration_formatted: string;
  is_portrait: boolean;
}

export interface DetectionResult {
  detected: boolean;
  overlay_type: string;
  overlay_label: string;
  mode: OverlayMode;
  roi: [number, number, number, number] | null;
  roi_pct: [number, number, number, number] | null;
  alpha: number;
  gain: number;
  feather: number;
  knee_limiting: boolean;
  suppress_edges: number;
  denoise_chroma: string;
  denoise_luma: string;
  ambient_model: string;
  confidence: number;
  heatmap: string;
  width: number;
  height: number;
  elapsed_sec: number;
}

export interface PreviewResponse {
  timestamp_ms: number;
  latency_ms: number;
  original_image: string;
  preview_image: string;
  width: number;
  height: number;
}

export type OverlayMode = "alpha_unmix" | "demix" | "inpaint";
export type OverlayViewMode = "split" | "side" | "preview" | "original";

export interface OverlayJobState {
  jobId: string | null;
  progress: number;
  message: string;
  outputPath?: string;
}
