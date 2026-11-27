import { EntityStatus } from "./fsm";

export type PlatformId =
  | "x"
  | "pixiv"
  | "tiktok"
  | "inkbunny"
  | "furaffinity"
  | "youtube"
  | "generic";

export type AuthPlatformId = "x" | "pixiv" | "inkbunny" | "furaffinity";

export type OrderNamingMode = "off" | "prefix" | "numeric";

export interface UnifiedMediaVariant {
  quality: string;
  url: string;
  bitrate?: number;
  width?: number;
  height?: number;
}

export interface UnifiedMediaItem {
  id: string;
  platform: PlatformId;
  post_id: string;
  author_name: string;
  author_handle: string;
  author_avatar?: string;
  title: string;
  post_folder_name?: string;
  full_text?: string;
  detected_handles?: string[];
  original_author_handle?: string;
  original_author_name?: string;
  type: "photo" | "video" | "gif" | "audio";
  url: string;
  preview_url?: string;
  filename: string;
  duration?: number;
  variants?: UnifiedMediaVariant[];
  selected_variant_url?: string;
  extract_audio?: boolean;
  total_media_in_post?: number;
  // Client-side metadata for combining & ordered renaming
  original_filename?: string;
  combined_group_id?: string;
  original_post_id?: string;
  original_post_folder_name?: string;
  original_title?: string;
  original_author_handle_saved?: string;
  original_total_media_in_post?: number;
}

export interface SourceLinkInfo {
  platform: string;
  postId: string;
  url: string | null;
}

export interface PostSubGroup {
  subGroupKey: string;
  platform: PlatformId;
  postId: string;
  title: string;
  fullText?: string;
  authorHandle: string;
  url: string | null;
  startIndex: number;
  items: UnifiedMediaItem[];
}

export interface PostGroup {
  groupKey: string;
  isCombined: boolean;
  platforms: string[];
  sourceLinks: SourceLinkInfo[];
  subGroups: PostSubGroup[];
  platform: PlatformId;
  postId: string;
  authorName: string;
  authorHandle: string;
  originalAuthorHandle?: string;
  originalAuthorName?: string;
  title: string;
  fullText?: string;
  detectedHandles: string[];
  postFolderName?: string;
  items: UnifiedMediaItem[];
}

export interface DownloadJobDTO {
  job_id: string;
  status: EntityStatus;
  progress: number;
  current: number;
  total: number;
  success_count: number;
  failed_count: number;
  current_file: string;
  message: string;
  saved_path: string;
  label: string;
  error?: string | null;
}

export interface ProgressSnapshotDTO {
  status: EntityStatus;
  active_count: number;
  current: number;
  total: number;
  current_file: string;
  message: string;
  saved_path: string;
  error: string | null;
  jobs: DownloadJobDTO[];
}

export interface ProviderStatusDTO {
  provider: string;
  name: string;
  status: EntityStatus;
  username?: string | null;
  r18_viewable?: boolean;
  message: string;
}

export interface HistoryItemDTO {
  id: number;
  platform: string;
  author: string;
  title: string;
  file_path: string;
  created_at?: string;
}
