import { createMemo, createSignal } from "solid-js";
import { apiDownloadBlob, apiGet, apiPost } from "../api/client";
import { OrderNamingMode, PostGroup, PostSubGroup, ProgressSnapshotDTO, UnifiedMediaItem } from "../types/downloader";
import { resolveEntityStatus } from "../types/fsm";
import {
  buildPostGroups,
  combineGroupsInList,
  computeOrderedFilename,
  EMPTY_PROGRESS,
  getItemGroupKey,
  getItemSubGroupKey,
  getSourcePostUrl,
  normalizeInspectedItems,
  prepareDownloadItems,
  reorderItemsInList,
  reorderSubGroupsInList,
  sanitizeArtistFolderHandle,
} from "./downloaderHelpers";
import { createEntityFsm } from "./fsm";
import { toast } from "./toast";

export {
  computeOrderedFilename,
  getItemGroupKey,
  getItemSubGroupKey,
  getSourcePostUrl,
  sanitizeArtistFolderHandle,
};

export function createDownloaderStore() {
  const inspectFsm = createEntityFsm<UnifiedMediaItem[]>("downloader:inspect", [], "idle");
  const downloadFsm = createEntityFsm<ProgressSnapshotDTO>("downloader:jobs", EMPTY_PROGRESS, "idle");

  const [inputText, setInputText] = createSignal("");
  const [selectedIds, setSelectedIds] = createSignal<Set<string>>(new Set());
  const [selectedVariants, setSelectedVariants] = createSignal<Record<string, string>>({});
  const [audioExtractMap, setAudioExtractMap] = createSignal<Record<string, boolean>>({});
  const [platformFilter, setPlatformFilter] = createSignal("all");

  const [folderMode, setFolderMode] = createSignal("smart");
  const [includeAtSymbol, setIncludeAtSymbol] = createSignal(false);
  const [subfolder, setSubfolder] = createSignal("");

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
      all: items().length, x: 0, pixiv: 0, tiktok: 0, inkbunny: 0, furaffinity: 0, youtube: 0, generic: 0,
    };
    for (const it of items()) if (c[it.platform] !== undefined) c[it.platform]++;
    return c;
  });

  const hasVideos = createMemo(() =>
    items().some((i) => i.type === "video" || i.type === "gif" || i.platform === "youtube")
  );
  const postGroups = createMemo<PostGroup[]>(() => buildPostGroups(filteredItems()));

  async function pollProgress() {
    if (document.hidden) return;
    try {
      const data = await apiGet<ProgressSnapshotDTO>("/api/downloader/progress");
      const nextStatus = resolveEntityStatus(data);
      const wasActive = downloadFsm.status() === "active";
      downloadFsm.transitionTo(nextStatus, nextStatus === "active" ? "Background job active" : "Progress poll synced", data);
      if (wasActive && nextStatus === "idle" && data.message) toast.success(data.message);
    } catch {}
  }

  function startAdaptiveProgressPolling() {
    downloadFsm.clearTimers();
    pollProgress();
    downloadFsm.setIntervalTracked(() => { if (!document.hidden) pollProgress(); }, 1500);
  }

  async function inspect() {
    if (!inputText().trim()) return;
    inspectFsm.transitionTo("loading", "Inspecting URLs");
    try {
      const res = await apiPost<{ success: boolean; items?: UnifiedMediaItem[]; summary?: Record<string, number>; error?: string }>(
        "/api/downloader/inspect",
        { url: inputText().trim() }
      );
      if (!res.success || !res.items?.length) {
        const msg = res.error || "Failed to extract media.";
        inspectFsm.transitionTo("error", msg, [], msg);
        toast.error(msg);
        return;
      }
      const normalized = normalizeInspectedItems(res.items);
      const vMap: Record<string, string> = {};
      for (const it of normalized) if (it.variants?.length) vMap[it.id] = it.variants[0].url;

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

  function toggleSetEntry(setter: typeof setSelectedIds, id: string) {
    setter((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id); else next.add(id);
      return next;
    });
  }

  function toggleSelectGroupItems(groupItems: UnifiedMediaItem[], select: boolean) {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      for (const item of groupItems) if (select) next.add(item.id); else next.delete(item.id);
      return next;
    });
  }

  const toggleSelect = (id: string) => toggleSetEntry(setSelectedIds, id);
  const toggleSelectGroup = (group: PostGroup, select: boolean) => toggleSelectGroupItems(group.items, select);
  const toggleSelectSubGroup = (subGroup: PostSubGroup, select: boolean) => toggleSelectGroupItems(subGroup.items, select);
  const selectAll = () => setSelectedIds(new Set(filteredItems().map((i) => i.id)));
  const clearSelection = () => setSelectedIds(new Set<string>());

  function invertSelection() {
    setSelectedIds((prev) => {
      const next = new Set<string>();
      for (const i of filteredItems()) if (!prev.has(i.id)) next.add(i.id);
      return next;
    });
  }

  function handleSelectAuthor(groupKey: string, newHandle: string) {
    inspectFsm.setData((prev) => prev.map((it) => (getItemGroupKey(it) === groupKey ? { ...it, author_handle: newHandle } : it)));
    toast.info(`Save folder updated to @${newHandle}`);
  }

  const toggleMergeSelect = (groupKey: string) => toggleSetEntry(setMergeSelectedKeys, groupKey);

  function handleCombineGroups(keysToMerge: string[]) {
    const mergeSet = new Set(keysToMerge);
    if (mergeSet.size < 2) {
      toast.error("Select at least 2 link groups to combine.");
      return;
    }
    const matchedGroups = postGroups().filter((g) => mergeSet.has(g.groupKey));
    if (matchedGroups.length < 2) return;
    const primary = matchedGroups[0];
    const nextId = combinedCounter();
    const newGroupId = `combined_${nextId}`;
    setCombinedCounter((c) => c + 1);
    const primaryFolder = primary.postFolderName || (primary.title ? primary.title.slice(0, 60).trim() : `Combined_${nextId}`);

    inspectFsm.setData((prev) => combineGroupsInList(prev, matchedGroups, mergeSet, newGroupId, primaryFolder));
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
    setGroupNamingMode((prev) => { const n = { ...prev }; delete n[groupKey]; return n; });
    setMergeSelectedKeys((prev) => { const n = new Set(prev); n.delete(groupKey); return n; });
    setEditingPostKey(null);
    toast.info("Split combined collection back into individual links.");
  }

  function toggleCollapseSubGroup(groupKey: string, subGroupKey: string) {
    toggleSetEntry(setCollapsedSubGroups, `${groupKey}::${subGroupKey}`);
  }

  function toggleCollapseAllSubGroups(group: PostGroup, collapse: boolean) {
    setCollapsedSubGroups((prev) => {
      const next = new Set(prev);
      for (const sg of group.subGroups) {
        const key = `${group.groupKey}::${sg.subGroupKey}`;
        if (collapse) next.add(key); else next.delete(key);
      }
      return next;
    });
  }

  function ensurePrefixMode(groupKey: string) {
    const cur = groupNamingMode()[groupKey];
    if (!cur || cur === "off") setGroupNamingMode((prev) => ({ ...prev, [groupKey]: "prefix" }));
  }

  function handleReorderSubGroup(groupKey: string, fromSubKey: string, toSubKey: string) {
    if (fromSubKey === toSubKey) return;
    inspectFsm.setData((prev) => reorderSubGroupsInList(prev, groupKey, fromSubKey, toSubKey));
    ensurePrefixMode(groupKey);
  }

  function handleMoveSubGroupByOffset(groupKey: string, subGroupKey: string, delta: -1 | 1) {
    const grp = postGroups().find((g) => g.groupKey === groupKey);
    if (!grp) return;
    const idx = grp.subGroups.findIndex((sg) => sg.subGroupKey === subGroupKey);
    const target = idx + delta;
    if (idx !== -1 && target >= 0 && target < grp.subGroups.length) {
      handleReorderSubGroup(groupKey, subGroupKey, grp.subGroups[target].subGroupKey);
    }
  }

  function handleReverseSubGroupsOrder(groupKey: string) {
    inspectFsm.setData((prev) => reorderSubGroupsInList(prev, groupKey, ""));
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
    setCollapsedSubGroups((prev) => { const n = new Set(prev); n.delete(`${groupKey}::${subGroupKey}`); return n; });
    toast.info("Removed part from combined collection.");
  }

  function handleReorderItem(groupKey: string, fromItemId: string, toItemId: string, subGroupKey?: string) {
    if (fromItemId === toItemId) return;
    inspectFsm.setData((prev) => reorderItemsInList(prev, groupKey, fromItemId, toItemId, subGroupKey));
    ensurePrefixMode(groupKey);
  }

  function handleMoveItemByOffset(groupKey: string, itemId: string, delta: -1 | 1, subGroupKey?: string) {
    const grp = postGroups().find((g) => g.groupKey === groupKey);
    if (!grp) return;
    const list = subGroupKey ? grp.subGroups.find((sg) => sg.subGroupKey === subGroupKey)?.items || [] : grp.items;
    const idx = list.findIndex((i) => i.id === itemId);
    const target = idx + delta;
    if (idx !== -1 && target >= 0 && target < list.length) handleReorderItem(groupKey, itemId, list[target].id, subGroupKey);
  }

  function handleReverseGroupOrder(groupKey: string, subGroupKey?: string) {
    inspectFsm.setData((prev) => reorderItemsInList(prev, groupKey, "", undefined, subGroupKey));
    ensurePrefixMode(groupKey);
  }

  function applyAudioFormat(targetIds: Set<string>, isMp3: boolean) {
    const ytFmt = isMp3 ? "mp3" : "mp4";
    const matchExt = isMp3 ? /\.mp4$/i : /\.mp3$/i;
    const nextExt = isMp3 ? ".mp3" : ".mp4";
    setSelectedVariants((prev) => {
      const next = { ...prev };
      for (const it of items()) if (targetIds.has(it.id) && it.platform === "youtube") next[it.id] = ytFmt;
      return next;
    });
    setAudioExtractMap((prev) => {
      const next = { ...prev };
      for (const it of items()) if (targetIds.has(it.id) && (it.type === "video" || it.type === "gif" || it.platform === "youtube")) next[it.id] = isMp3;
      return next;
    });
    inspectFsm.setData((prev) =>
      prev.map((it) => {
        if (!targetIds.has(it.id)) return it;
        if (it.platform === "youtube") {
          return {
            ...it,
            selected_variant_url: ytFmt,
            extract_audio: isMp3,
            filename: it.filename.replace(matchExt, nextExt),
            original_filename: (it.original_filename || it.filename).replace(matchExt, nextExt),
          };
        }
        return it.type === "video" || it.type === "gif" ? { ...it, extract_audio: isMp3 } : it;
      })
    );
  }

  const setYouTubeItemFormat = (itemId: string, fmt: "mp4" | "mp3") => applyAudioFormat(new Set([itemId]), fmt === "mp3");
  function handleSetAllToMp3(targetGroupKey?: string) {
    const list = targetGroupKey ? items().filter((i) => getItemGroupKey(i) === targetGroupKey) : items();
    applyAudioFormat(new Set(list.map((i) => i.id)), true);
    toast.success(targetGroupKey ? "Post set to MP3 Audio!" : "All videos & YouTube items set to MP3!");
  }
  function handleSetAllToVideo(targetGroupKey?: string) {
    const list = targetGroupKey ? items().filter((i) => getItemGroupKey(i) === targetGroupKey) : items();
    applyAudioFormat(new Set(list.map((i) => i.id)), false);
    toast.info(targetGroupKey ? "Post reset to Video." : "All items reset to Video (MP4).");
  }

  function handleSaveRename(groupKey: string) {
    const trimmedArtist = sanitizeArtistFolderHandle(editArtistName().trim().replace(/^@/, ""));
    const trimmedFolder = editFolderName().trim();
    if (!trimmedArtist) { toast.error("Artist / Folder name cannot be empty."); return; }
    inspectFsm.setData((prev) =>
      prev.map((item) => getItemGroupKey(item) === groupKey ? { ...item, author_handle: trimmedArtist, post_folder_name: trimmedFolder || undefined } : item)
    );
    setEditingPostKey(null);
    toast.success(`Target folder updated to: @${trimmedArtist}${trimmedFolder ? ` / ${trimmedFolder}` : ""}`);
  }

  async function handleDownloadLocal() {
    const prepared = prepareDownloadItems(items(), selectedIds(), selectedVariants(), audioExtractMap(), groupNamingMode());
    if (!prepared.length) { toast.error("No items selected for download."); return; }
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
    const prepared = prepareDownloadItems(items(), selectedIds(), selectedVariants(), audioExtractMap(), groupNamingMode());
    if (!prepared.length) { toast.error("No items selected for ZIP."); return; }
    toast.info("Building ZIP bundle...");
    try {
      await apiDownloadBlob("/api/downloader/download-zip", { items: prepared, folder_mode: folderMode(), include_at_symbol: includeAtSymbol() }, `media_bundle_${Date.now()}.zip`);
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
    inspectFsm, downloadFsm, inputText, setInputText, items, filteredItems, postGroups, counts, hasVideos,
    selectedIds, selectedVariants, setSelectedVariants, audioExtractMap, setAudioExtractMap,
    platformFilter, setPlatformFilter, folderMode, setFolderMode, includeAtSymbol, setIncludeAtSymbol,
    subfolder, setSubfolder, editingPostKey, setEditingPostKey, editArtistName, setEditArtistName,
    editFolderName, setEditFolderName, mergeSelectedKeys, setMergeSelectedKeys,
    groupNamingMode, setGroupNamingMode, collapsedSubGroups,
    draggedSubGroup, setDraggedSubGroup, dragOverSubGroupKey, setDragOverSubGroupKey,
    draggedItem, setDraggedItem, dragOverItemId, setDragOverItemId,
    inspect, clearResults, toggleSelect, toggleSelectGroup, toggleSelectSubGroup,
    selectAll, invertSelection, clearSelection, handleSelectAuthor, toggleMergeSelect,
    handleCombineGroups, handleUncombineGroup, toggleCollapseSubGroup, toggleCollapseAllSubGroups,
    handleReorderSubGroup, handleMoveSubGroupByOffset, handleReverseSubGroupsOrder, handleDetachSubGroup,
    handleReorderItem, handleMoveItemByOffset, handleReverseGroupOrder,
    setYouTubeItemFormat, handleSetAllToMp3, handleSetAllToVideo, handleSaveRename,
    handleDownloadLocal, handleDownloadZip, handleCancelJob, handleClearJobs,
    pollProgress, startAdaptiveProgressPolling,
  };
}
