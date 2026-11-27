import { createMemo, createSignal } from "solid-js";
import { apiDownloadBlob, apiGet, apiPost } from "../api/client";
import {
  OrderNamingMode,
  PostGroup,
  PostSubGroup,
  ProgressSnapshotDTO,
  UnifiedMediaItem,
} from "../types/downloader";
import { resolveEntityStatus } from "../types/fsm";
import { createEntityFsm } from "./fsm";
import { toast } from "./toast";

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

const EMPTY_PROGRESS: ProgressSnapshotDTO = {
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

export function createDownloaderStore() {
  const inspectFsm = createEntityFsm<UnifiedMediaItem[]>("downloader:inspect", [], "idle");
  const downloadFsm = createEntityFsm<ProgressSnapshotDTO>("downloader:jobs", EMPTY_PROGRESS, "idle");

  const [inputText, setInputText] = createSignal("");
  const [selectedIds, setSelectedIds] = createSignal<Set<string>>(new Set());
  const [selectedVariants, setSelectedVariants] = createSignal<Record<string, string>>({});
  const [audioExtractMap, setAudioExtractMap] = createSignal<Record<string, boolean>>({});
  const [platformFilter, setPlatformFilter] = createSignal("all");

  // Folder organization
  const [folderMode, setFolderMode] = createSignal("smart");
  const [includeAtSymbol, setIncludeAtSymbol] = createSignal(false);
  const [subfolder, setSubfolder] = createSignal("");

  // Rename, combine & 2-level reordering state
  const [editingPostKey, setEditingPostKey] = createSignal<string | null>(null);
  const [editArtistName, setEditArtistName] = createSignal("");
  const [editFolderName, setEditFolderName] = createSignal("");
  const [mergeSelectedKeys, setMergeSelectedKeys] = createSignal<Set<string>>(new Set());
  const [groupNamingMode, setGroupNamingMode] = createSignal<Record<string, OrderNamingMode>>({});
  const [combinedCounter, setCombinedCounter] = createSignal(1);
  const [collapsedSubGroups, setCollapsedSubGroups] = createSignal<Set<string>>(new Set());

  const [draggedSubGroup, setDraggedSubGroup] = createSignal<{ groupKey: string; subGroupKey: string } | null>(null);
  const [dragOverSubGroupKey, setDragOverSubGroupKey] = createSignal<string | null>(null);
  const [draggedItem, setDraggedItem] = createSignal<{ groupKey: string; subGroupKey?: string; itemId: string } | null>(null);
  const [dragOverItemId, setDragOverItemId] = createSignal<string | null>(null);

  const items = inspectFsm.data;

  const filteredItems = createMemo(() => {
    const f = platformFilter();
    return f === "all" ? items() : items().filter((i) => i.platform === f);
  });

  const counts = createMemo(() => {
    const c: Record<string, number> = {
      all: items().length,
      x: 0,
      pixiv: 0,
      tiktok: 0,
      inkbunny: 0,
      furaffinity: 0,
      youtube: 0,
      generic: 0,
    };
    for (const it of items()) {
      if (c[it.platform] !== undefined) c[it.platform]++;
    }
    return c;
  });

  const hasVideos = createMemo(() =>
    items().some((i) => i.type === "video" || i.type === "gif" || i.platform === "youtube")
  );

  const postGroups = createMemo<PostGroup[]>(() => {
    const groups: PostGroup[] = [];
    const groupMap = new Map<string, PostGroup>();

    for (const item of filteredItems()) {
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
  });

  async function pollProgress() {
    if (document.hidden) return;
    try {
      const data = await apiGet<ProgressSnapshotDTO>("/api/downloader/progress");
      const nextStatus = resolveEntityStatus(data);
      const wasActive = downloadFsm.status() === "active";
      downloadFsm.transitionTo(
        nextStatus,
        nextStatus === "active" ? "Background job active" : "Progress poll synced",
        data
      );
      if (wasActive && nextStatus === "idle" && data.message) {
        toast.success(data.message);
      }
    } catch {}
  }

  function startAdaptiveProgressPolling() {
    downloadFsm.clearTimers();
    pollProgress();
    downloadFsm.setIntervalTracked(() => {
      if (!document.hidden) pollProgress();
    }, 1500);
  }

  async function inspect() {
    if (!inputText().trim()) return;
    inspectFsm.transitionTo("loading", "Inspecting URLs");
    try {
      const res = await apiPost<{
        success: boolean;
        items?: UnifiedMediaItem[];
        summary?: Record<string, number>;
        error?: string;
      }>("/api/downloader/inspect", { url: inputText().trim() });

      if (!res.success || !res.items?.length) {
        const msg = res.error || "Failed to extract media.";
        inspectFsm.transitionTo("error", msg, [], msg);
        toast.error(msg);
        return;
      }

      const normalized: UnifiedMediaItem[] = res.items.map((item) => {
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

      const vMap: Record<string, string> = {};
      for (const it of normalized) {
        if (it.variants?.length) vMap[it.id] = it.variants[0].url;
      }

      setSelectedIds(new Set(normalized.map((i) => i.id)));
      setSelectedVariants(vMap);
      setAudioExtractMap({});
      setMergeSelectedKeys(new Set<string>());
      setGroupNamingMode({});
      setCollapsedSubGroups(new Set<string>());
      setEditingPostKey(null);
      setPlatformFilter("all");

      inspectFsm.transitionTo("idle", `Extracted ${normalized.length} media item(s)`, normalized);
      const s = res.summary || {};
      toast.success(
        `Extracted ${normalized.length} items (${s.x || 0} X, ${s.pixiv || 0} Pixiv, ${s.tiktok || 0} TikTok, ${s.inkbunny || 0} Inkbunny, ${s.furaffinity || 0} FA, ${s.youtube || 0} YT)`
      );
    } catch (e: any) {
      inspectFsm.transitionTo("error", e.message, [], e.message);
      toast.error(e.message);
    }
  }

  function clearResults() {
    inspectFsm.transitionTo("idle", "Cleared inspection results", []);
    setSelectedIds(new Set<string>());
    setMergeSelectedKeys(new Set<string>());
    setGroupNamingMode({});
    setCollapsedSubGroups(new Set<string>());
    setEditingPostKey(null);
    setInputText("");
  }

  function toggleSelect(id: string) {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }

  function toggleSelectGroup(group: PostGroup, select: boolean) {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      for (const item of group.items) {
        if (select) next.add(item.id);
        else next.delete(item.id);
      }
      return next;
    });
  }

  function toggleSelectSubGroup(subGroup: PostSubGroup, select: boolean) {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      for (const item of subGroup.items) {
        if (select) next.add(item.id);
        else next.delete(item.id);
      }
      return next;
    });
  }

  function selectAll() {
    setSelectedIds(new Set(filteredItems().map((i) => i.id)));
  }

  function invertSelection() {
    setSelectedIds((prev) => {
      const next = new Set<string>();
      for (const i of filteredItems()) {
        if (!prev.has(i.id)) next.add(i.id);
      }
      return next;
    });
  }

  function clearSelection() {
    setSelectedIds(new Set<string>());
  }

  function handleSelectAuthor(groupKey: string, newHandle: string) {
    inspectFsm.setData((prev) =>
      prev.map((item) => (getItemGroupKey(item) === groupKey ? { ...item, author_handle: newHandle } : item))
    );
    toast.info(`Save folder updated to @${newHandle}`);
  }

  function toggleMergeSelect(groupKey: string) {
    setMergeSelectedKeys((prev) => {
      const next = new Set(prev);
      if (next.has(groupKey)) next.delete(groupKey);
      else next.add(groupKey);
      return next;
    });
  }

  function handleCombineGroups(keysToMerge: string[]) {
    const uniqueKeys = Array.from(new Set(keysToMerge));
    if (uniqueKeys.length < 2) {
      toast.error("Select at least 2 link groups to combine.");
      return;
    }
    const mergeSet = new Set(uniqueKeys);
    const matchedGroups = postGroups().filter((g) => mergeSet.has(g.groupKey));
    if (matchedGroups.length < 2) return;

    const primary = matchedGroups[0];
    const nextId = combinedCounter();
    const newGroupId = `combined_${nextId}`;
    setCombinedCounter((c) => c + 1);

    const primaryFolder =
      primary.postFolderName ||
      (primary.title ? primary.title.slice(0, 60).trim() : `Combined_${nextId}`);

    inspectFsm.setData((prevItems) => {
      const firstInsertIndex = prevItems.findIndex((it) => mergeSet.has(getItemGroupKey(it)));
      if (firstInsertIndex === -1) return prevItems;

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
    });

    setGroupNamingMode((prev) => ({ ...prev, [newGroupId]: "prefix" }));
    setMergeSelectedKeys(new Set<string>());
    setEditingPostKey(null);
    toast.success(`Combined ${matchedGroups.length} links into one ordered collection.`);
  }

  function handleUncombineGroup(groupKey: string) {
    inspectFsm.setData((prev) =>
      prev.map((item) =>
        getItemGroupKey(item) === groupKey
          ? {
              ...item,
              combined_group_id: undefined,
              post_folder_name: item.original_post_folder_name,
              author_handle: item.original_author_handle_saved || item.author_handle,
              total_media_in_post: item.original_total_media_in_post,
            }
          : item
      )
    );
    setGroupNamingMode((prev) => {
      const next = { ...prev };
      delete next[groupKey];
      return next;
    });
    setMergeSelectedKeys((prev) => {
      const next = new Set(prev);
      next.delete(groupKey);
      return next;
    });
    setEditingPostKey(null);
    toast.info("Split combined collection back into individual links.");
  }

  function toggleCollapseSubGroup(groupKey: string, subGroupKey: string) {
    const key = `${groupKey}::${subGroupKey}`;
    setCollapsedSubGroups((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  }

  function toggleCollapseAllSubGroups(group: PostGroup, collapse: boolean) {
    setCollapsedSubGroups((prev) => {
      const next = new Set(prev);
      for (const sg of group.subGroups) {
        const key = `${group.groupKey}::${sg.subGroupKey}`;
        if (collapse) next.add(key);
        else next.delete(key);
      }
      return next;
    });
  }

  function ensurePrefixMode(groupKey: string) {
    const cur = groupNamingMode()[groupKey];
    if (!cur || cur === "off") {
      setGroupNamingMode((prev) => ({ ...prev, [groupKey]: "prefix" }));
    }
  }

  function handleReorderSubGroup(groupKey: string, fromSubKey: string, toSubKey: string) {
    if (fromSubKey === toSubKey) return;
    inspectFsm.setData((prevItems) => {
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

      const fromIdx = blocks.findIndex((b) => b.subKey === fromSubKey);
      const toIdx = blocks.findIndex((b) => b.subKey === toSubKey);
      if (fromIdx === -1 || toIdx === -1 || fromIdx === toIdx) return prevItems;
      const [moved] = blocks.splice(fromIdx, 1);
      blocks.splice(toIdx, 0, moved);

      const flattened = blocks.flatMap((b) => b.items);
      const next = [...prevItems];
      slotIndices.forEach((slot, i) => {
        next[slot] = flattened[i];
      });
      return next;
    });
    ensurePrefixMode(groupKey);
  }

  function handleMoveSubGroupByOffset(groupKey: string, subGroupKey: string, delta: -1 | 1) {
    const grp = postGroups().find((g) => g.groupKey === groupKey);
    if (!grp) return;
    const idx = grp.subGroups.findIndex((sg) => sg.subGroupKey === subGroupKey);
    const target = idx + delta;
    if (idx === -1 || target < 0 || target >= grp.subGroups.length) return;
    handleReorderSubGroup(groupKey, subGroupKey, grp.subGroups[target].subGroupKey);
  }

  function handleReverseSubGroupsOrder(groupKey: string) {
    inspectFsm.setData((prevItems) => {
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
      blocks.reverse();
      const flattened = blocks.flatMap((b) => b.items);
      const next = [...prevItems];
      slotIndices.forEach((slot, i) => {
        next[slot] = flattened[i];
      });
      return next;
    });
    ensurePrefixMode(groupKey);
  }

  function handleDetachSubGroup(groupKey: string, subGroupKey: string) {
    inspectFsm.setData((prevItems) => {
      const remainingSubKeys = new Set<string>();
      let remainingItemCount = 0;
      for (const it of prevItems) {
        if (getItemGroupKey(it) === groupKey && getItemSubGroupKey(it) !== subGroupKey) {
          remainingSubKeys.add(getItemSubGroupKey(it));
          remainingItemCount++;
        }
      }
      const dissolve = remainingSubKeys.size <= 1;
      return prevItems.map((item) => {
        if (getItemGroupKey(item) !== groupKey) return item;
        if (getItemSubGroupKey(item) === subGroupKey || dissolve) {
          return {
            ...item,
            combined_group_id: undefined,
            post_folder_name: item.original_post_folder_name,
            author_handle: item.original_author_handle_saved || item.author_handle,
            total_media_in_post: item.original_total_media_in_post,
          };
        }
        return { ...item, total_media_in_post: remainingItemCount };
      });
    });
    setCollapsedSubGroups((prev) => {
      const next = new Set(prev);
      next.delete(`${groupKey}::${subGroupKey}`);
      return next;
    });
    toast.info("Removed part from combined collection.");
  }

  function handleReorderItem(groupKey: string, fromItemId: string, toItemId: string, subGroupKey?: string) {
    if (fromItemId === toItemId) return;
    inspectFsm.setData((prevItems) => {
      const slotIndices: number[] = [];
      prevItems.forEach((it, idx) => {
        if (getItemGroupKey(it) === groupKey && (!subGroupKey || getItemSubGroupKey(it) === subGroupKey)) {
          slotIndices.push(idx);
        }
      });
      const groupItems = slotIndices.map((idx) => prevItems[idx]);
      const fromIdx = groupItems.findIndex((it) => it.id === fromItemId);
      const toIdx = groupItems.findIndex((it) => it.id === toItemId);
      if (fromIdx === -1 || toIdx === -1 || fromIdx === toIdx) return prevItems;
      const [moved] = groupItems.splice(fromIdx, 1);
      groupItems.splice(toIdx, 0, moved);
      const next = [...prevItems];
      slotIndices.forEach((slot, i) => {
        next[slot] = groupItems[i];
      });
      return next;
    });
    ensurePrefixMode(groupKey);
  }

  function handleMoveItemByOffset(groupKey: string, itemId: string, delta: -1 | 1, subGroupKey?: string) {
    const grp = postGroups().find((g) => g.groupKey === groupKey);
    if (!grp) return;
    const list = subGroupKey
      ? grp.subGroups.find((sg) => sg.subGroupKey === subGroupKey)?.items || []
      : grp.items;
    const idx = list.findIndex((i) => i.id === itemId);
    const target = idx + delta;
    if (idx === -1 || target < 0 || target >= list.length) return;
    handleReorderItem(groupKey, itemId, list[target].id, subGroupKey);
  }

  function handleReverseGroupOrder(groupKey: string, subGroupKey?: string) {
    inspectFsm.setData((prevItems) => {
      const slotIndices: number[] = [];
      prevItems.forEach((it, idx) => {
        if (getItemGroupKey(it) === groupKey && (!subGroupKey || getItemSubGroupKey(it) === subGroupKey)) {
          slotIndices.push(idx);
        }
      });
      if (slotIndices.length < 2) return prevItems;
      const reversed = slotIndices.map((idx) => prevItems[idx]).reverse();
      const next = [...prevItems];
      slotIndices.forEach((slot, i) => {
        next[slot] = reversed[i];
      });
      return next;
    });
    ensurePrefixMode(groupKey);
  }

  function setYouTubeItemFormat(itemId: string, fmt: "mp4" | "mp3") {
    setSelectedVariants((prev) => ({ ...prev, [itemId]: fmt }));
    setAudioExtractMap((prev) => ({ ...prev, [itemId]: fmt === "mp3" }));
    inspectFsm.setData((prev) =>
      prev.map((it) => {
        if (it.id !== itemId) return it;
        const fname = fmt === "mp3" ? it.filename.replace(/\.mp4$/i, ".mp3") : it.filename.replace(/\.mp3$/i, ".mp4");
        const orig = (it.original_filename || it.filename);
        const origFmt = fmt === "mp3" ? orig.replace(/\.mp4$/i, ".mp3") : orig.replace(/\.mp3$/i, ".mp4");
        return {
          ...it,
          filename: fname,
          original_filename: origFmt,
          selected_variant_url: fmt,
          extract_audio: fmt === "mp3",
        };
      })
    );
  }

  function handleSetAllToMp3(targetGroupKey?: string) {
    const targetItems = targetGroupKey
      ? items().filter((i) => getItemGroupKey(i) === targetGroupKey)
      : items();
    const targetIds = new Set(targetItems.map((i) => i.id));

    setSelectedVariants((prev) => {
      const next = { ...prev };
      for (const it of targetItems) {
        if (it.platform === "youtube") next[it.id] = "mp3";
      }
      return next;
    });
    setAudioExtractMap((prev) => {
      const next = { ...prev };
      for (const it of targetItems) {
        if (it.type === "video" || it.type === "gif" || it.platform === "youtube") next[it.id] = true;
      }
      return next;
    });
    inspectFsm.setData((prev) =>
      prev.map((it) => {
        if (!targetIds.has(it.id)) return it;
        if (it.platform === "youtube") {
          return {
            ...it,
            selected_variant_url: "mp3",
            extract_audio: true,
            filename: it.filename.replace(/\.mp4$/i, ".mp3"),
            original_filename: (it.original_filename || it.filename).replace(/\.mp4$/i, ".mp3"),
          };
        }
        if (it.type === "video" || it.type === "gif") {
          return { ...it, extract_audio: true };
        }
        return it;
      })
    );
    toast.success(targetGroupKey ? "Post set to MP3 Audio!" : "All videos & YouTube items set to MP3!");
  }

  function handleSetAllToVideo(targetGroupKey?: string) {
    const targetItems = targetGroupKey
      ? items().filter((i) => getItemGroupKey(i) === targetGroupKey)
      : items();
    const targetIds = new Set(targetItems.map((i) => i.id));

    setSelectedVariants((prev) => {
      const next = { ...prev };
      for (const it of targetItems) {
        if (it.platform === "youtube") next[it.id] = "mp4";
      }
      return next;
    });
    setAudioExtractMap((prev) => {
      const next = { ...prev };
      for (const it of targetItems) next[it.id] = false;
      return next;
    });
    inspectFsm.setData((prev) =>
      prev.map((it) => {
        if (!targetIds.has(it.id)) return it;
        if (it.platform === "youtube") {
          return {
            ...it,
            selected_variant_url: "mp4",
            extract_audio: false,
            filename: it.filename.replace(/\.mp3$/i, ".mp4"),
            original_filename: (it.original_filename || it.filename).replace(/\.mp3$/i, ".mp4"),
          };
        }
        if (it.type === "video" || it.type === "gif") {
          return { ...it, extract_audio: false };
        }
        return it;
      })
    );
    toast.info(targetGroupKey ? "Post reset to Video." : "All items reset to Video (MP4).");
  }

  function handleSaveRename(groupKey: string) {
    const trimmedArtist = sanitizeArtistFolderHandle(editArtistName().trim().replace(/^@/, ""));
    const trimmedFolder = editFolderName().trim();
    if (!trimmedArtist) {
      toast.error("Artist / Folder name cannot be empty.");
      return;
    }
    inspectFsm.setData((prev) =>
      prev.map((item) =>
        getItemGroupKey(item) === groupKey
          ? { ...item, author_handle: trimmedArtist, post_folder_name: trimmedFolder || undefined }
          : item
      )
    );
    setEditingPostKey(null);
    toast.success(`Target folder updated to: @${trimmedArtist}${trimmedFolder ? ` / ${trimmedFolder}` : ""}`);
  }

  function prepareItemsForDownload() {
    const groupMap = new Map<string, UnifiedMediaItem[]>();
    for (const item of items()) {
      const key = getItemGroupKey(item);
      const list = groupMap.get(key);
      if (list) list.push(item);
      else groupMap.set(key, [item]);
    }

    const vMap = selectedVariants();
    const aMap = audioExtractMap();
    const nMap = groupNamingMode();
    const sel = selectedIds();

    return items()
      .filter((i) => sel.has(i.id))
      .map((item) => {
        const groupKey = getItemGroupKey(item);
        const groupItems = groupMap.get(groupKey) || [item];
        const itemIdx = Math.max(0, groupItems.findIndex((x) => x.id === item.id));
        const namingMode: OrderNamingMode = nMap[groupKey] || "off";
        const isYtMp3 =
          item.platform === "youtube" &&
          (vMap[item.id] === "mp3" || item.selected_variant_url === "mp3" || !!aMap[item.id]);

        let baseName = item.original_filename || item.filename;
        if (item.platform === "youtube") {
          baseName = isYtMp3 ? baseName.replace(/\.mp4$/i, ".mp3") : baseName.replace(/\.mp3$/i, ".mp4");
        }
        const orderedFilename = computeOrderedFilename(baseName, itemIdx, groupItems.length, namingMode);

        return {
          ...item,
          post_id: item.combined_group_id ? item.combined_group_id : item.post_id,
          filename: orderedFilename,
          selected_variant_url: vMap[item.id] || item.selected_variant_url || item.url,
          extract_audio:
            !!aMap[item.id] || vMap[item.id] === "mp3" || item.selected_variant_url === "mp3" || !!item.extract_audio,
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

  async function handleDownloadLocal() {
    const prepared = prepareItemsForDownload();
    if (!prepared.length) {
      toast.error("No items selected for download.");
      return;
    }
    downloadFsm.transitionTo("active", `Starting download of ${prepared.length} items`);
    try {
      await apiPost("/api/downloader/download-local", {
        items: prepared,
        folder_mode: folderMode(),
        include_at_symbol: includeAtSymbol(),
        subfolder: subfolder().trim() || undefined,
      });
      toast.info("Download started in background...");
      startAdaptiveProgressPolling();
    } catch (e: any) {
      downloadFsm.transitionTo("error", e.message, undefined, e.message);
      toast.error(e.message);
    }
  }

  async function handleDownloadZip() {
    const prepared = prepareItemsForDownload();
    if (!prepared.length) {
      toast.error("No items selected for ZIP.");
      return;
    }
    toast.info("Building ZIP bundle...");
    try {
      await apiDownloadBlob(
        "/api/downloader/download-zip",
        {
          items: prepared,
          folder_mode: folderMode(),
          include_at_symbol: includeAtSymbol(),
        },
        `media_bundle_${Date.now()}.zip`
      );
      toast.success("ZIP archive downloaded!");
    } catch (e: any) {
      toast.error(e.message);
    }
  }

  async function handleCancelJob(jobId: string) {
    await apiPost(`/api/downloader/cancel/${encodeURIComponent(jobId)}`);
    toast.info("Stopping download after current file...");
    pollProgress();
  }

  async function handleClearJobs(jobId?: string) {
    const url = jobId ? `/api/downloader/jobs/clear?job_id=${encodeURIComponent(jobId)}` : "/api/downloader/jobs/clear";
    await apiPost(url);
    pollProgress();
  }

  return {
    inspectFsm,
    downloadFsm,
    inputText,
    setInputText,
    items,
    filteredItems,
    postGroups,
    counts,
    hasVideos,
    selectedIds,
    selectedVariants,
    setSelectedVariants,
    audioExtractMap,
    setAudioExtractMap,
    platformFilter,
    setPlatformFilter,
    folderMode,
    setFolderMode,
    includeAtSymbol,
    setIncludeAtSymbol,
    subfolder,
    setSubfolder,
    editingPostKey,
    setEditingPostKey,
    editArtistName,
    setEditArtistName,
    editFolderName,
    setEditFolderName,
    mergeSelectedKeys,
    setMergeSelectedKeys,
    groupNamingMode,
    setGroupNamingMode,
    collapsedSubGroups,
    draggedSubGroup,
    setDraggedSubGroup,
    dragOverSubGroupKey,
    setDragOverSubGroupKey,
    draggedItem,
    setDraggedItem,
    dragOverItemId,
    setDragOverItemId,
    inspect,
    clearResults,
    toggleSelect,
    toggleSelectGroup,
    toggleSelectSubGroup,
    selectAll,
    invertSelection,
    clearSelection,
    handleSelectAuthor,
    toggleMergeSelect,
    handleCombineGroups,
    handleUncombineGroup,
    toggleCollapseSubGroup,
    toggleCollapseAllSubGroups,
    handleReorderSubGroup,
    handleMoveSubGroupByOffset,
    handleReverseSubGroupsOrder,
    handleDetachSubGroup,
    handleReorderItem,
    handleMoveItemByOffset,
    handleReverseGroupOrder,
    setYouTubeItemFormat,
    handleSetAllToMp3,
    handleSetAllToVideo,
    handleSaveRename,
    handleDownloadLocal,
    handleDownloadZip,
    handleCancelJob,
    handleClearJobs,
    pollProgress,
    startAdaptiveProgressPolling,
  };
}
