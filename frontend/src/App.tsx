import { createSignal, For, Match, onCleanup, onMount, Show, Switch } from "solid-js";
import { apiGet, apiPost } from "./api/client";
import { toasts } from "./stores/toast";
import { SlidingNavTabs, NavTabItem } from "./components/SlidingNavTabs";
import { Dashboard } from "./components/Dashboard";
import { UnifiedDownloader } from "./components/UnifiedDownloader";
import { ArtistSorter } from "./components/ArtistSorter";
import { MediaExtractor } from "./components/MediaExtractor";
import { VideoOptimizer } from "./components/VideoOptimizer";
import { OverlayRemover } from "./components/OverlayRemover";
import { GenPass } from "./components/GenPass";
import { DownloadLocationDialog } from "./components/DownloadLocationDialog";
import {
  Download,
  Film,
  FolderOpen,
  FolderSync,
  KeyRound,
  Layers,
  Terminal,
  Video,
  Wand2,
} from "lucide-solid";

export function App() {
  const [currentTab, setCurrentTab] = createSignal("dashboard");
  const [backendOnline, setBackendOnline] = createSignal(false);
  const [downloadDir, setDownloadDir] = createSignal("");
  const [locationOpen, setLocationOpen] = createSignal(false);
  const [activeJobs, setActiveJobs] = createSignal(0);

  let statusTimer: number | undefined;
  let progressTimer: number | undefined;

  const checkStatus = async () => {
    try {
      const st = await apiGet<{ status: string; downloads_dir: string }>("/api/status");
      setBackendOnline(st.status === "ok");
      if (st.downloads_dir) setDownloadDir(st.downloads_dir);
    } catch {
      setBackendOnline(false);
    }
  };

  const pollProgress = async () => {
    if (document.hidden) return;
    try {
      const res = await apiGet<{ jobs: Array<{ status: string }> }>("/api/downloader/progress");
      const active = (res.jobs || []).filter((j) => j.status === "active").length;
      setActiveJobs(active);
    } catch {}
  };

  onMount(() => {
    checkStatus();
    statusTimer = window.setInterval(() => {
      if (!document.hidden) checkStatus();
    }, 10000);
    progressTimer = window.setInterval(pollProgress, 2000);
    onCleanup(() => {
      if (statusTimer) window.clearInterval(statusTimer);
      if (progressTimer) window.clearInterval(progressTimer);
    });
  });

  const navItems: NavTabItem[] = [
    { id: "dashboard", label: "Hub", icon: () => <Layers class="w-3.5 h-3.5" /> },
    { id: "downloader", label: "Downloader", icon: () => <Download class="w-3.5 h-3.5" />, badge: activeJobs() > 0 },
    { id: "sorter", label: "Artist Sorter", icon: () => <FolderSync class="w-3.5 h-3.5" /> },
    { id: "media", label: "Media", icon: () => <Film class="w-3.5 h-3.5" /> },
    { id: "video", label: "Video Opt", icon: () => <Video class="w-3.5 h-3.5" /> },
    { id: "overlay", label: "Overlay", icon: () => <Wand2 class="w-3.5 h-3.5" /> },
    { id: "genpass", label: "GenPass", icon: () => <KeyRound class="w-3.5 h-3.5" /> },
  ];

  const openFolder = async () => {
    await apiPost("/api/system/open-folder", { path: downloadDir() });
  };

  return (
    <div class="min-h-screen bg-slate-950 text-slate-100 flex flex-col">
      {/* Top Navbar */}
      <header class="sticky top-0 z-40 border-b border-slate-800/80 bg-slate-950/85 backdrop-blur-md">
        <div class="max-w-7xl mx-auto px-3 sm:px-6 h-14 flex items-center justify-between gap-3">
          <div class="flex items-center gap-2 shrink-0">
            <div class="w-7 h-7 rounded-lg bg-indigo-600 flex items-center justify-center shadow-sm">
              <Terminal class="w-4 h-4 text-white" />
            </div>
            <span class="font-bold text-sm tracking-tight text-white hidden sm:inline">
              Tools Suite
            </span>
            <span
              class={`w-2 h-2 rounded-full ${
                backendOnline() ? "bg-emerald-400" : "bg-rose-500 animate-pulse"
              }`}
              title={backendOnline() ? "Backend Online" : "Backend Offline"}
            />
          </div>

          <div class="overflow-x-auto no-scrollbar max-w-full">
            <SlidingNavTabs
              items={navItems}
              currentTab={currentTab()}
              onSelectTab={setCurrentTab}
            />
          </div>

          <button
            onClick={openFolder}
            class="hidden md:flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg border border-slate-800 bg-slate-900/70 hover:bg-slate-800 text-xs text-slate-300 cursor-pointer shrink-0"
            title="Open Download Folder"
          >
            <FolderOpen class="w-3.5 h-3.5 text-indigo-400" />
            <span>Folder</span>
          </button>
        </div>
      </header>

      {/* Main Content */}
      <main class="flex-1 max-w-7xl w-full mx-auto px-3 sm:px-6 py-5">
        <Switch>
          <Match when={currentTab() === "dashboard"}>
            <Dashboard
              onSelectTab={setCurrentTab}
              backendOnline={backendOnline()}
              downloadDir={downloadDir()}
              onOpenLocationModal={() => setLocationOpen(true)}
            />
          </Match>
          <Match when={currentTab() === "downloader"}>
            <UnifiedDownloader />
          </Match>
          <Match when={currentTab() === "sorter"}>
            <ArtistSorter />
          </Match>
          <Match when={currentTab() === "media"}>
            <MediaExtractor />
          </Match>
          <Match when={currentTab() === "video"}>
            <VideoOptimizer />
          </Match>
          <Match when={currentTab() === "overlay"}>
            <OverlayRemover />
          </Match>
          <Match when={currentTab() === "genpass"}>
            <GenPass />
          </Match>
        </Switch>
      </main>

      <DownloadLocationDialog
        open={locationOpen()}
        onClose={() => setLocationOpen(false)}
        onUpdated={(d) => setDownloadDir(d)}
      />

      {/* Toasts */}
      <div class="fixed bottom-4 right-4 z-50 flex flex-col gap-2 pointer-events-none">
        <For each={toasts()}>
          {(t) => (
            <div
              class={`px-3.5 py-2 rounded-lg border text-xs font-medium shadow-lg backdrop-blur-md ${
                t.kind === "error"
                  ? "bg-rose-950/90 border-rose-700 text-rose-100"
                  : t.kind === "success"
                  ? "bg-emerald-950/90 border-emerald-700 text-emerald-100"
                  : "bg-slate-900/90 border-slate-700 text-slate-100"
              }`}
            >
              {t.message}
            </div>
          )}
        </For>
      </div>
    </div>
  );
}
