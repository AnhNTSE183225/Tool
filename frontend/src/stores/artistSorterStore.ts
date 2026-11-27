import { createMemo, createSignal } from "solid-js";
import { apiDelete, apiGet, apiPost } from "../api/client";
import { createEntityFsm } from "./fsm";
import { toast } from "./toast";
import {
  ActiveArtistModal,
  ArtistCategory,
  FolderAssignment,
  FolderMediaItem,
  LightboxPayload,
  ProcessingFolderItem,
  ProcessLogSummary,
} from "../types/artistSorter";

export function createArtistSorterStore() {
  const [processingDir, setProcessingDir] = createSignal("D:\\Processing");
  const [processingDirExists, setProcessingDirExists] = createSignal(true);
  const [categories, setCategories] = createSignal<ArtistCategory[]>([]);
  const [assignments, setAssignments] = createSignal<Record<string, FolderAssignment>>({});
  const [searchFilter, setSearchFilter] = createSignal("");
  const [viewMode, setViewMode] = createSignal<"grid" | "list">("grid");
  const [activeModal, setActiveModal] = createSignal<ActiveArtistModal>("none");

  const [procDirInput, setProcDirInput] = createSignal("D:\\Processing");
  const [newCatId, setNewCatId] = createSignal("");
  const [newCatName, setNewCatName] = createSignal("");
  const [newCatPath, setNewCatPath] = createSignal("");
  const [newCatColor, setNewCatColor] = createSignal("purple");

  const configFsm = createEntityFsm<null>("artist-sorter:config", null, "idle");
  const scanFsm = createEntityFsm<ProcessingFolderItem[]>("artist-sorter:scan", [], "idle");
  const processFsm = createEntityFsm<ProcessLogSummary>("artist-sorter:process", {
    dryRun: true,
    processed: 0,
    skipped: 0,
    logs: [],
  });
  const lightboxFsm = createEntityFsm<LightboxPayload>("artist-sorter:lightbox", {
    folder: "",
    activeImageUrl: "",
    activeIsVideo: false,
    images: [],
  });

  const filteredFolders = createMemo(() => {
    const q = searchFilter().trim().toLowerCase();
    const list = scanFsm.data();
    if (!q) return list;
    return list.filter(
      (f) =>
        f.source_folder.toLowerCase().includes(q) ||
        f.matched_target_folder.toLowerCase().includes(q)
    );
  });

  async function fetchConfig() {
    configFsm.transitionTo("loading", "Loading Artist Sorter configuration");
    try {
      const data = await apiGet<{
        processing_dir: string;
        processing_dir_exists: boolean;
        categories: ArtistCategory[];
      }>("/api/artists/config");
      const dir = data.processing_dir || "D:\\Processing";
      setProcessingDir(dir);
      setProcDirInput(dir);
      setProcessingDirExists(data.processing_dir_exists);
      setCategories(data.categories || []);
      configFsm.transitionTo("idle", "Artist Sorter configuration loaded", null);
    } catch (e: any) {
      configFsm.transitionTo("error", e.message, null, e.message);
      toast.error(e.message || "Failed to load Artist Sorter configuration");
    }
  }

  async function handleScan() {
    scanFsm.transitionTo("loading", "Scanning processing directory");
    try {
      const data = await apiGet<{
        success: boolean;
        error?: string;
        processing_dir: string;
        processing_dir_exists?: boolean;
        folders: ProcessingFolderItem[];
        categories?: ArtistCategory[];
      }>("/api/artists/scan");

      if (data.processing_dir) {
        setProcessingDir(data.processing_dir);
        setProcDirInput(data.processing_dir);
      }
      if (data.categories) {
        const prevMap = new Map(categories().map((c) => [c.id, c]));
        setCategories(
          data.categories.map((c) => ({
            ...c,
            exists: c.exists ?? prevMap.get(c.id)?.exists,
          }))
        );
      }

      if (!data.success) {
        setProcessingDirExists(false);
        scanFsm.transitionTo("error", data.error || "Scan failed", [], data.error || "Scan failed");
        toast.error(data.error || "Failed to scan Processing directory");
        return;
      }

      setProcessingDirExists(true);
      const scanned = data.folders || [];
      const fallbackCat = categories()[0]?.id || "fake";
      const nextAssignments: Record<string, FolderAssignment> = {};
      for (const f of scanned) {
        nextAssignments[f.source_folder] = {
          category_id: f.suggested_category || fallbackCat,
          target_folder: f.matched_target_folder || f.source_folder,
          action: "move",
        };
      }
      setAssignments(nextAssignments);
      scanFsm.transitionTo("idle", `Found ${scanned.length} author folders`, scanned);
      toast.success(`Found ${scanned.length} author folders in ${data.processing_dir}`);
    } catch (e: any) {
      scanFsm.transitionTo("error", e.message, undefined, e.message);
      toast.error(e.message || "Scan error");
    }
  }

  async function openLightbox(item: ProcessingFolderItem) {
    setActiveModal("lightbox");
    lightboxFsm.transitionTo("loading", `Loading media for ${item.source_folder}`, {
      folder: item.source_folder,
      activeImageUrl: item.thumbnail_url || "",
      activeIsVideo: !!item.is_video,
      activeStreamUrl: item.stream_url || undefined,
      images: item.thumbnail_url
        ? [
            {
              name: item.thumbnail_name || "preview",
              relative_path: "",
              url: item.thumbnail_url,
              is_video: item.is_video,
              stream_url: item.stream_url,
            },
          ]
        : [],
    });

    try {
      const data = await apiGet<{ images: FolderMediaItem[] }>(
        `/api/artists/folder-images?folder=${encodeURIComponent(item.source_folder)}`
      );
      const images = data.images || [];
      const first = images[0];
      lightboxFsm.transitionTo("idle", "Loaded folder media", {
        folder: item.source_folder,
        activeImageUrl: item.thumbnail_url || first?.url || "",
        activeIsVideo: item.is_video !== undefined ? !!item.is_video : !!first?.is_video,
        activeStreamUrl: item.stream_url || first?.stream_url || undefined,
        images,
      });
    } catch {
      lightboxFsm.transitionTo("idle", "Preview fallback");
    }
  }

  function selectLightboxMedia(img: FolderMediaItem) {
    lightboxFsm.setData((prev) => ({
      ...prev,
      activeImageUrl: img.url,
      activeIsVideo: !!img.is_video,
      activeStreamUrl: img.stream_url || undefined,
    }));
  }

  function handleSetCategory(sourceFolder: string, categoryId: string) {
    const folderItem = scanFsm.data().find((f) => f.source_folder === sourceFolder);
    const matchInCat = folderItem?.all_matches?.find((m) => m.category_id === categoryId);

    setAssignments((prev) => {
      const current = prev[sourceFolder] || {
        category_id: categoryId,
        target_folder: sourceFolder,
        action: "move" as const,
      };
      return {
        ...prev,
        [sourceFolder]: {
          ...current,
          category_id: categoryId,
          target_folder: matchInCat ? matchInCat.target_folder : current.target_folder,
          action: "move",
        },
      };
    });
  }

  function handleSetTargetFolder(sourceFolder: string, targetFolder: string) {
    setAssignments((prev) => {
      const current = prev[sourceFolder] || {
        category_id: categories()[0]?.id || "fake",
        target_folder: sourceFolder,
        action: "move" as const,
      };
      return {
        ...prev,
        [sourceFolder]: { ...current, target_folder: targetFolder },
      };
    });
  }

  function handleToggleSkip(sourceFolder: string) {
    setAssignments((prev) => {
      const current = prev[sourceFolder];
      if (!current) return prev;
      return {
        ...prev,
        [sourceFolder]: {
          ...current,
          action: current.action === "skip" ? "move" : "skip",
        },
      };
    });
  }

  function setAllToCategory(categoryId: string) {
    setAssignments((prev) => {
      const next: Record<string, FolderAssignment> = {};
      for (const [k, v] of Object.entries(prev)) {
        const folderItem = scanFsm.data().find((f) => f.source_folder === k);
        const matchInCat = folderItem?.all_matches?.find((m) => m.category_id === categoryId);
        next[k] = {
          ...v,
          category_id: categoryId,
          target_folder: matchInCat ? matchInCat.target_folder : v.target_folder,
          action: "move",
        };
      }
      return next;
    });
    toast.info(`Set all folders to ${categoryId.toUpperCase()}`);
  }

  function autoSelectAllMatched() {
    setAssignments((prev) => {
      const next = { ...prev };
      for (const f of scanFsm.data()) {
        if (f.is_matched) {
          next[f.source_folder] = {
            category_id: f.suggested_category,
            target_folder: f.matched_target_folder,
            action: "move",
          };
        }
      }
      return next;
    });
    toast.info("Applied auto-matches for all identified artists.");
  }

  function skipAllUnmatched() {
    setAssignments((prev) => {
      const next = { ...prev };
      for (const f of scanFsm.data()) {
        if (!f.is_matched && next[f.source_folder]) {
          next[f.source_folder] = { ...next[f.source_folder], action: "skip" };
        }
      }
      return next;
    });
    toast.info("Skipped all unmatched new artists.");
  }

  async function browseDirectory(initialDir: string, onPicked: (picked: string) => void) {
    try {
      const res = await apiPost<{ success: boolean; path: string }>("/api/artists/browse-folder", {
        initial_dir: initialDir || undefined,
      });
      if (res.success && res.path) {
        onPicked(res.path);
      }
    } catch (e: any) {
      toast.error(e.message || "Failed to open folder picker");
    }
  }

  async function handleSaveProcessingDir() {
    const dir = procDirInput().trim();
    if (!dir) return;
    try {
      await apiPost("/api/artists/config", { processing_dir: dir });
      setProcessingDir(dir);
      setActiveModal("none");
      toast.success("Processing directory updated.");
      await fetchConfig();
      await handleScan();
    } catch (e: any) {
      toast.error(e.message || "Failed to save processing directory");
    }
  }

  async function handleAddCategory() {
    if (!newCatId().trim() || !newCatName().trim() || !newCatPath().trim()) {
      toast.error("Please fill in Category ID, Name, and Path.");
      return;
    }
    try {
      await apiPost("/api/artists/category", {
        id: newCatId().trim().toLowerCase(),
        name: newCatName().trim(),
        path: newCatPath().trim(),
        color: newCatColor(),
      });
      toast.success(`Category '${newCatName().trim()}' saved.`);
      setNewCatId("");
      setNewCatName("");
      setNewCatPath("");
      await fetchConfig();
    } catch (e: any) {
      toast.error(e.message || "Failed to add category");
    }
  }

  async function handleDeleteCategory(id: string) {
    if (categories().length <= 1) {
      toast.error("Cannot delete the only remaining category.");
      return;
    }
    try {
      await apiDelete(`/api/artists/category/${encodeURIComponent(id)}`);
      toast.success("Category removed.");
      await fetchConfig();
    } catch (e: any) {
      toast.error(e.message || "Failed to remove category");
    }
  }

  async function runProcess(dryRun: boolean) {
    const moves = Object.entries(assignments()).map(([source, conf]) => ({
      source_folder: source,
      category_id: conf.category_id,
      target_folder: conf.target_folder,
      action: conf.action,
    }));
    if (!moves.length) {
      toast.info("Scan a processing folder first.");
      return;
    }

    setActiveModal("processLogs");
    processFsm.transitionTo("active", dryRun ? "Running dry run simulation" : "Moving artist folders", {
      dryRun,
      processed: 0,
      skipped: 0,
      logs: [],
    });

    try {
      const res = await apiPost<{
        success: boolean;
        processed_folders: number;
        skipped_folders: number;
        logs: string[];
      }>("/api/artists/process", { moves, dry_run: dryRun });

      processFsm.transitionTo("idle", "Synchronization finished", {
        dryRun,
        processed: res.processed_folders || 0,
        skipped: res.skipped_folders || 0,
        logs: res.logs || [],
      });

      if (!dryRun) {
        toast.success(`Synchronized ${res.processed_folders} author folder(s)!`);
        await handleScan();
      }
    } catch (e: any) {
      processFsm.transitionTo("error", e.message, undefined, e.message);
      toast.error(e.message || "Process failed");
    }
  }

  return {
    processingDir,
    processingDirExists,
    categories,
    assignments,
    searchFilter,
    setSearchFilter,
    viewMode,
    setViewMode,
    activeModal,
    setActiveModal,
    procDirInput,
    setProcDirInput,
    newCatId,
    setNewCatId,
    newCatName,
    setNewCatName,
    newCatPath,
    setNewCatPath,
    newCatColor,
    setNewCatColor,
    configFsm,
    scanFsm,
    processFsm,
    lightboxFsm,
    filteredFolders,
    fetchConfig,
    handleScan,
    openLightbox,
    selectLightboxMedia,
    handleSetCategory,
    handleSetTargetFolder,
    handleToggleSkip,
    setAllToCategory,
    autoSelectAllMatched,
    skipAllUnmatched,
    browseDirectory,
    handleSaveProcessingDir,
    handleAddCategory,
    handleDeleteCategory,
    runProcess,
  };
}

export type ArtistSorterStore = ReturnType<typeof createArtistSorterStore>;
