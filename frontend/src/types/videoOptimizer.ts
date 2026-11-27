export interface VideoProbeInfo {
  file_path: string;
  filename: string;
  size_bytes?: number;
  size_mb: number;
  duration_seconds?: number;
  width?: number;
  height?: number;
  display_width?: number;
  display_height?: number;
  is_portrait?: boolean;
  fps?: number;
  bitrate_mbps?: number;
  codec?: string;
  pix_fmt?: string;
  is_hdr?: boolean;
  has_apac?: boolean;
  warnings?: string[];
}

export interface VideoQueueItem {
  file_path: string;
  filename: string;
  size_mb: number;
  status: "queued" | "processing" | "completed" | "failed" | "canceled";
  progress: number;
  output_path?: string;
  output_size_mb?: number;
  reduction_percent?: number;
  error?: string;
  probe?: VideoProbeInfo;
}

export type VideoPreset = "social" | "smooth_60" | "high_4k" | "custom";

export interface VideoBatchSummary {
  batchId: string | null;
  phase: "idle" | "processing" | "completed" | "canceled";
  overallProgress: number;
  currentIndex: number;
  currentFile: string;
  speed: string;
  fps: number;
  etaSeconds: number;
  totalOrigMb: number;
  totalOutMb: number;
  totalReductionPercent: number;
}
