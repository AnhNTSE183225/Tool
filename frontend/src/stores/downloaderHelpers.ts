import {
  OrderNamingMode,
  PostGroup,
  PostSubGroup,
  ProgressSnapshotDTO,
  UnifiedMediaItem,
} from "../types/downloader";

export const EMPTY_PROGRESS: ProgressSnapshotDTO = {
  status: "idle",
  active_count: 0,
  current: 0,
  total: 0,
  current_file: "",
  message: "",
  saved_path: "",
  error: null,
  jobs: [],
};

export function getItemGroupKey(item: UnifiedMediaItem): string {
  return item.combined_group_id || `${item.platform}_${item.post_id}`;
}

export function getItemSubGroupKey(item: UnifiedMediaItem): string {
  return `${item.platform}_${item.original_post_id || item.post_id}`;
}

export function sanitizeArtistFolderHandle(name: string): string {
  return name.replace(/[（(]/g, "[").replace(/[）)]/g, "]");
}

export function getSourcePostUrl(platform: string, postId: string, authorHandle: string): string | null {
  switch (platform) {
    case "x":
      return `https://x.com/i/status/${postId}`;
    case "pixiv":
      return `https://www.pixiv.net/artworks/${postId}`;
    case "tiktok":
      return `https://www.tiktok.com/@${authorHandle}/video/${postId}`;
    case "inkbunny":
      return `https://inkbunny.net/s/${postId}`;
    case "furaffinity":
      return `https://www.furaffinity.net/view/${postId}`;
    case "youtube":
      return `https://www.youtube.com/watch?v=${postId}`;
    default:
      return null;
  }
}

export function computeOrderedFilename(
  baseFilename: string,
  index: number,
  total: number,
  mode: OrderNamingMode
): string {
  if (mode === "off") return baseFilename;
  const pad = total >= 100 ? 3 : 2;
  const num = String(index + 1).padStart(pad, "0");
  const lastDot = baseFilename.lastIndexOf(".");
  const stem = lastDot > 0 ? baseFilename.slice(0, lastDot) : baseFilename;
  const ext = lastDot > 0 ? baseFilename.slice(lastDot) : "";
  return mode === "numeric" ? `${num}${ext}` : `${num}_${stem}${ext}`;
}

export function normalizeInspectedItems(rawItems: UnifiedMediaItem[]): UnifiedMediaItem[] {
  return rawItems.map((item) => {
    let authorHandle = item.author_handle;
    if (item.platform === "pixiv" && item.author_name && (!authorHandle || authorHandle.startsWith("user_"))) {
      authorHandle = item.author_name;
    }
    authorHandle = sanitizeArtistFolderHandle(authorHandle || "");
    const initialFolder =
      item.post_folder_name || (item.platform === "pixiv" ? item.title || item.post_id : undefined);
    return {
      ...item,
      author_handle: authorHandle,
      post_folder_name: initialFolder,
      original_filename: item.filename,
      original_post_id: item.post_id,
      original_post_folder_name: initialFolder,
      original_title: item.title,
      original_author_handle_saved: authorHandle,
      original_total_media_in_post: item.total_media_in_post,
    };
  });
}

export function buildPostGroups(items: UnifiedMediaItem[]): PostGroup[] {
  const groups: PostGroup[] = [];
  const groupMap = new Map<string, PostGroup>();

  for (const item of items) {
    const groupKey = getItemGroupKey(item);
    const isCombined = Boolean(item.combined_group_id);
    const srcPostId = item.original_post_id || item.post_id;
    const srcUrl = getSourcePostUrl(
      item.platform,
      srcPostId,
      item.original_author_handle_saved || item.author_handle
    );

    let group = groupMap.get(groupKey);
    if (!group) {
      group = {
        groupKey,
        isCombined,
        platforms: [item.platform],
        sourceLinks: [{ platform: item.platform, postId: srcPostId, url: srcUrl }],
        subGroups: [],
        platform: item.platform,
        postId: isCombined ? item.combined_group_id! : item.post_id,
        authorName: item.author_name,
        authorHandle: item.author_handle,
        originalAuthorHandle: item.original_author_handle,
        originalAuthorName: item.original_author_name,
        title: item.title,
        fullText: item.full_text,
        detectedHandles: [...(item.detected_handles || [])],
        postFolderName: item.post_folder_name,
        items: [],
      };
      groupMap.set(groupKey, group);
      groups.push(group);
    } else {
      if (!group.platforms.includes(item.platform)) group.platforms.push(item.platform);
      if (!group.sourceLinks.some((s) => s.platform === item.platform && s.postId === srcPostId)) {
        group.sourceLinks.push({ platform: item.platform, postId: srcPostId, url: srcUrl });
      }
      for (const h of item.detected_handles || []) {
        if (!group.detectedHandles.some((e) => e.toLowerCase() === h.toLowerCase())) {
          group.detectedHandles.push(h);
        }
      }
    }
    group.items.push(item);
  }

  for (const group of groups) {
    const subList: PostSubGroup[] = [];
    const subMap = new Map<string, PostSubGroup>();
    for (const item of group.items) {
      const subKey = getItemSubGroupKey(item);
      const srcPostId = item.original_post_id || item.post_id;
      const srcAuthor = item.original_author_handle_saved || item.author_handle;
      let sg = subMap.get(subKey);
      if (!sg) {
        sg = {
          subGroupKey: subKey,
          platform: item.platform,
          postId: srcPostId,
          title: item.original_title || item.title || `Post #${srcPostId}`,
          fullText: item.full_text,
          authorHandle: srcAuthor,
          url: getSourcePostUrl(item.platform, srcPostId, srcAuthor),
          startIndex: 0,
          items: [],
        };
        subMap.set(subKey, sg);
        subList.push(sg);
      }
      sg.items.push(item);
    }
    let runningIdx = 0;
    for (const sg of subList) {
      sg.startIndex = runningIdx;
      runningIdx += sg.items.length;
    }
    group.subGroups = subList;
  }

  return groups;
}

export function combineGroupsInList(
  prevItems: UnifiedMediaItem[],
  matchedGroups: PostGroup[],
  mergeSet: Set<string>,
  newGroupId: string,
  primaryFolder: string
): UnifiedMediaItem[] {
  const firstInsertIndex = prevItems.findIndex((it) => mergeSet.has(getItemGroupKey(it)));
  if (firstInsertIndex === -1) return prevItems;
  const primary = matchedGroups[0];
  const mergedItems: UnifiedMediaItem[] = [];
  for (const grp of matchedGroups) {
    for (const it of prevItems) {
      if (getItemGroupKey(it) === grp.groupKey) mergedItems.push(it);
    }
  }
  const totalMerged = mergedItems.length;
  const updatedMerged = mergedItems.map((it) => ({
    ...it,
    combined_group_id: newGroupId,
    author_handle: primary.authorHandle,
    post_folder_name: primaryFolder,
    total_media_in_post: totalMerged,
  }));

  const before: UnifiedMediaItem[] = [];
  const after: UnifiedMediaItem[] = [];
  prevItems.forEach((it, idx) => {
    if (mergeSet.has(getItemGroupKey(it))) return;
    if (idx < firstInsertIndex) before.push(it);
    else after.push(it);
  });
  return [...before, ...updatedMerged, ...after];
}

export function reorderSubGroupsInList(
  prevItems: UnifiedMediaItem[],
  groupKey: string,
  fromSubKey: string,
  toSubKey?: string
): UnifiedMediaItem[] {
  const slotIndices: number[] = [];
  prevItems.forEach((it, idx) => {
    if (getItemGroupKey(it) === groupKey) slotIndices.push(idx);
  });
  if (slotIndices.length < 2) return prevItems;

  const blocks: { subKey: string; items: UnifiedMediaItem[] }[] = [];
  const blockMap = new Map<string, { subKey: string; items: UnifiedMediaItem[] }>();
  for (const idx of slotIndices) {
    const it = prevItems[idx];
    const sk = getItemSubGroupKey(it);
    let b = blockMap.get(sk);
    if (!b) {
      b = { subKey: sk, items: [] };
      blockMap.set(sk, b);
      blocks.push(b);
    }
    b.items.push(it);
  }

  if (toSubKey === undefined) {
    blocks.reverse();
  } else {
    const fromIdx = blocks.findIndex((b) => b.subKey === fromSubKey);
    const toIdx = blocks.findIndex((b) => b.subKey === toSubKey);
    if (fromIdx === -1 || toIdx === -1 || fromIdx === toIdx) return prevItems;
    const [moved] = blocks.splice(fromIdx, 1);
    blocks.splice(toIdx, 0, moved);
  }

  const flattened = blocks.flatMap((b) => b.items);
  const next = [...prevItems];
  slotIndices.forEach((slot, i) => {
    next[slot] = flattened[i];
  });
  return next;
}

export function reorderItemsInList(
  prevItems: UnifiedMediaItem[],
  groupKey: string,
  fromItemId: string,
  toItemId?: string,
  subGroupKey?: string
): UnifiedMediaItem[] {
  const slotIndices: number[] = [];
  prevItems.forEach((it, idx) => {
    if (getItemGroupKey(it) === groupKey && (!subGroupKey || getItemSubGroupKey(it) === subGroupKey)) {
      slotIndices.push(idx);
    }
  });
  if (slotIndices.length < 2) return prevItems;
  const groupItems = slotIndices.map((idx) => prevItems[idx]);

  if (toItemId === undefined) {
    groupItems.reverse();
  } else {
    const fromIdx = groupItems.findIndex((it) => it.id === fromItemId);
    const toIdx = groupItems.findIndex((it) => it.id === toItemId);
    if (fromIdx === -1 || toIdx === -1 || fromIdx === toIdx) return prevItems;
    const [moved] = groupItems.splice(fromIdx, 1);
    groupItems.splice(toIdx, 0, moved);
  }

  const next = [...prevItems];
  slotIndices.forEach((slot, i) => {
    next[slot] = groupItems[i];
  });
  return next;
}

export function prepareDownloadItems(
  allItems: UnifiedMediaItem[],
  selectedIds: Set<string>,
  selectedVariants: Record<string, string>,
  audioExtractMap: Record<string, boolean>,
  groupNamingMode: Record<string, OrderNamingMode>
) {
  const groupMap = new Map<string, UnifiedMediaItem[]>();
  for (const item of allItems) {
    const key = getItemGroupKey(item);
    const list = groupMap.get(key);
    if (list) list.push(item);
    else groupMap.set(key, [item]);
  }

  return allItems
    .filter((i) => selectedIds.has(i.id))
    .map((item) => {
      const groupKey = getItemGroupKey(item);
      const groupItems = groupMap.get(groupKey) || [item];
      const itemIdx = Math.max(0, groupItems.findIndex((x) => x.id === item.id));
      const namingMode: OrderNamingMode = groupNamingMode[groupKey] || "off";
      const isYtMp3 =
        item.platform === "youtube" &&
        (selectedVariants[item.id] === "mp3" || item.selected_variant_url === "mp3" || !!audioExtractMap[item.id]);

      let baseName = item.original_filename || item.filename;
      if (item.platform === "youtube") {
        baseName = isYtMp3 ? baseName.replace(/\.mp4$/i, ".mp3") : baseName.replace(/\.mp3$/i, ".mp4");
      }
      const orderedFilename = computeOrderedFilename(baseName, itemIdx, groupItems.length, namingMode);

      return {
        ...item,
        post_id: item.combined_group_id ? item.combined_group_id : item.post_id,
        filename: orderedFilename,
        selected_variant_url: selectedVariants[item.id] || item.selected_variant_url || item.url,
        extract_audio:
          !!audioExtractMap[item.id] ||
          selectedVariants[item.id] === "mp3" ||
          item.selected_variant_url === "mp3" ||
          !!item.extract_audio,
        post_folder_name:
          item.post_folder_name ||
          (item.combined_group_id
            ? item.combined_group_id
            : item.platform === "pixiv"
            ? item.title || item.post_id
            : undefined),
        total_media_in_post: item.combined_group_id ? groupItems.length : item.total_media_in_post,
      };
    });
}
