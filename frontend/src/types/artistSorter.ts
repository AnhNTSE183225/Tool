export interface ArtistCategory {
  id: string;
  name: string;
  path: string;
  exists?: boolean;
  sort_order?: number;
  color?: string;
}

export interface CategoryMatch {
  category_id: string;
  category_name: string;
  target_folder: string;
  target_path: string;
  match_type: string;
}

export interface FolderMediaItem {
  name: string;
  relative_path: string;
  url: string;
  is_video?: boolean;
  stream_url?: string | null;
}

export interface ProcessingFolderItem {
  source_folder: string;
  source_path: string;
  thumbnail_url?: string | null;
  thumbnail_name?: string | null;
  is_video?: boolean;
  media_path?: string | null;
  stream_url?: string | null;
  file_count: number;
  dir_count: number;
  is_matched: boolean;
  suggested_category: string;
  matched_target_folder: string;
  match_type: string;
  all_matches: CategoryMatch[];
}

export interface FolderAssignment {
  category_id: string;
  target_folder: string;
  action: "move" | "skip";
}

export interface ProcessLogSummary {
  dryRun: boolean;
  processed: number;
  skipped: number;
  logs: string[];
}

export interface LightboxPayload {
  folder: string;
  activeImageUrl: string;
  activeIsVideo: boolean;
  activeStreamUrl?: string;
  images: FolderMediaItem[];
}

export type ActiveArtistModal = "none" | "categories" | "processingDir" | "processLogs" | "lightbox";
