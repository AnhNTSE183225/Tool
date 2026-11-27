import { createEffect, createSignal, Show } from "solid-js";
import { apiGet, apiPost } from "../api/client";
import { createEntityFsm } from "../stores/fsm";
import { toast } from "../stores/toast";
import { FolderOpen, RotateCcw, X } from "lucide-solid";

interface DownloadLocationDialogProps {
  open: boolean;
  onClose: () => void;
  onUpdated: (newDir: string) => void;
}

export function DownloadLocationDialog(props: DownloadLocationDialogProps) {
  const [pathInput, setPathInput] = createSignal("");
  const dirFsm = createEntityFsm<null>("download-location", null, "idle");

  createEffect(() => {
    if (props.open) {
      apiGet<{ current: string }>("/api/system/download-dir")
        .then((d) => setPathInput(d.current))
        .catch(() => {});
    }
  });

  const handleBrowse = async () => {
    dirFsm.transitionTo("loading", "Opening native folder picker");
    try {
      const res = await apiPost<{ success: boolean; current: string }>("/api/system/browse-folder");
      if (res.success) {
        setPathInput(res.current);
        props.onUpdated(res.current);
        toast.success("Download folder updated");
      }
      dirFsm.transitionTo("idle", "Folder picker finished");
    } catch (e: any) {
      dirFsm.transitionTo("error", e.message, null, e.message);
      toast.error(e.message || "Failed to browse folder");
    }
  };

  const handleSave = async () => {
    if (!pathInput().trim()) return;
    dirFsm.transitionTo("loading", "Saving download directory");
    try {
      const res = await apiPost<{ current: string }>("/api/system/download-dir", {
        path: pathInput().trim(),
      });
      props.onUpdated(res.current);
      dirFsm.transitionTo("idle", "Download directory saved");
      toast.success("Download folder saved");
      props.onClose();
    } catch (e: any) {
      dirFsm.transitionTo("error", e.message, null, e.message);
      toast.error(e.message || "Invalid directory");
    }
  };

  const handleReset = async () => {
    dirFsm.transitionTo("loading", "Resetting download directory");
    try {
      const res = await apiPost<{ current: string }>("/api/system/reset-download-dir");
      setPathInput(res.current);
      props.onUpdated(res.current);
      dirFsm.transitionTo("idle", "Reset to default directory");
      toast.info("Reset to default Downloads folder");
    } catch (e: any) {
      dirFsm.transitionTo("error", e.message, null, e.message);
      toast.error(e.message);
    }
  };

  return (
    <Show when={props.open}>
      <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 backdrop-blur-sm p-4">
        <div class="w-full max-w-lg rounded-2xl border border-slate-800 bg-slate-900 p-5 shadow-2xl space-y-4">
          <div class="flex items-center justify-between">
            <h3 class="text-sm font-semibold text-white flex items-center gap-2">
              <FolderOpen class="w-4 h-4 text-indigo-400" />
              Download Location
            </h3>
            <button onClick={props.onClose} class="text-slate-400 hover:text-white cursor-pointer">
              <X class="w-4 h-4" />
            </button>
          </div>

          <div class="space-y-2">
            <label class="text-xs text-slate-400">Target Directory</label>
            <div class="flex gap-2">
              <input
                type="text"
                value={pathInput()}
                onInput={(e) => setPathInput(e.currentTarget.value)}
                class="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-xs font-mono text-slate-100 focus:outline-none focus:border-indigo-500"
              />
              <button
                onClick={handleBrowse}
                disabled={dirFsm.status() === "loading"}
                class="px-3 py-2 rounded-lg border border-slate-700 bg-slate-800 hover:bg-slate-700 text-xs text-slate-200 cursor-pointer shrink-0"
              >
                Browse
              </button>
            </div>
          </div>

          <div class="flex items-center justify-between pt-2">
            <button
              onClick={handleReset}
              disabled={dirFsm.status() === "loading"}
              class="flex items-center gap-1.5 text-xs text-slate-400 hover:text-slate-200 cursor-pointer"
            >
              <RotateCcw class="w-3.5 h-3.5" />
              Reset to Default
            </button>
            <div class="flex gap-2">
              <button
                onClick={props.onClose}
                class="px-3 py-1.5 rounded-lg border border-slate-700 text-xs text-slate-300 hover:bg-slate-800 cursor-pointer"
              >
                Cancel
              </button>
              <button
                onClick={handleSave}
                disabled={dirFsm.status() === "loading"}
                class="px-4 py-1.5 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-xs font-medium text-white cursor-pointer"
              >
                Save Path
              </button>
            </div>
          </div>
        </div>
      </div>
    </Show>
  );
}
