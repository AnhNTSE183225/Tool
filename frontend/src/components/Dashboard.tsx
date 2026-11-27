import { For, Show } from "solid-js";
import {
  ArrowRight,
  Download,
  Film,
  FolderOpen,
  FolderSync,
  KeyRound,
  Video,
  Wand2,
} from "lucide-solid";

interface DashboardProps {
  onSelectTab: (tab: string) => void;
  backendOnline: boolean;
  downloadDir: string;
  onOpenLocationModal: () => void;
}

export function Dashboard(props: DashboardProps) {
  const tools = [
    {
      id: "downloader",
      title: "Unified Downloader",
      desc: "Download media from social and art platforms with automated author folder organization, high quality, and audio extraction.",
      icon: () => <Download class="w-5 h-5 text-indigo-400" />,
      badge: "Media Engine",
      tags: ["X", "Pixiv", "TikTok", "Inkbunny", "FurAffinity", "YouTube"],
    },
    {
      id: "sorter",
      title: "Artist Sorter & Matcher",
      desc: "Scan staging directories, match artist names against archives, and perform recursive folder merging.",
      icon: () => <FolderSync class="w-5 h-5 text-purple-400" />,
      badge: "Pipeline",
      tags: ["Source Scan", "Alias Matching", "Archive Merge"],
    },
    {
      id: "media",
      title: "Media Extractor",
      desc: "Extract, preview, and batch download images and videos from web page URLs or pasted HTML.",
      icon: () => <Film class="w-5 h-5 text-emerald-400" />,
      badge: "Extractor",
      tags: ["Deep Regex", "Batch Download", "ZIP Export"],
    },
    {
      id: "video",
      title: "Video Optimizer",
      desc: "Convert high-frame-rate MOV videos to social-media-compliant 1080p MP4 with auto-orientation and tone mapping.",
      icon: () => <Video class="w-5 h-5 text-blue-400" />,
      badge: "Optimizer",
      tags: ["Auto-Orientation", "H.264 FastStart", "Tone Map"],
    },
    {
      id: "overlay",
      title: "Overlay Remover",
      desc: "Live 1-frame preview and removal of burned-in photos, static watermarks, and blended overlays.",
      icon: () => <Wand2 class="w-5 h-5 text-rose-400" />,
      badge: "Restoration",
      tags: ["Demix Engine", "Live Split Preview", "Inpainting"],
    },
    {
      id: "genpass",
      title: "GenPass Generator",
      desc: "Cryptographically secure password generator with customizable character sets and sequential avoidance.",
      icon: () => <KeyRound class="w-5 h-5 text-amber-400" />,
      badge: "Utility",
      tags: ["Crypto Random", "Custom Pools", "Offline"],
    },
  ];

  const dirDisplayName = () =>
    props.downloadDir
      ? props.downloadDir.split(/[\\/]/).filter(Boolean).pop() || props.downloadDir
      : "Downloads";

  return (
    <div class="space-y-4">
      <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-3 pb-3 border-b border-slate-800/80">
        <div>
          <h2 class="text-xl font-bold tracking-tight text-white leading-tight">Hub Overview</h2>
          <p class="text-xs text-slate-400 mt-0.5">
            Quick access to media, sorting, optimization, and security tools
          </p>
        </div>

        <Show when={props.onOpenLocationModal}>
          <button
            onClick={props.onOpenLocationModal}
            class="self-start sm:self-auto flex items-center gap-2 px-3 py-1.5 rounded-lg border border-slate-800 bg-slate-900/60 hover:border-slate-700 hover:bg-slate-800/70 text-xs text-slate-300 transition-colors cursor-pointer group"
          >
            <FolderOpen class="w-3.5 h-3.5 text-indigo-400 group-hover:text-indigo-300 transition-colors" />
            <span class="text-slate-400">Save to:</span>
            <span class="font-mono text-slate-200 font-medium max-w-[160px] truncate">
              {dirDisplayName()}
            </span>
          </button>
        </Show>
      </div>

      {/* Dynamic flex-stretch grid (VIBE_CODING_RULES Rule 3) */}
      <div class="flex flex-wrap items-stretch gap-3.5">
        <For each={tools}>
          {(tool) => (
            <div
              onClick={() => props.onSelectTab(tool.id)}
              class="flex-1 min-w-[260px] sm:min-w-[280px] lg:min-w-[300px] group relative flex flex-col justify-between rounded-xl border border-slate-800/90 bg-slate-900/50 hover:bg-slate-900/80 hover:border-slate-700 transition-all duration-200 cursor-pointer overflow-hidden backdrop-blur-sm shadow-sm hover:shadow-md p-4"
            >
              <div class="space-y-2.5">
                <div class="flex items-center justify-between">
                  <div class="w-9 h-9 rounded-lg bg-slate-950 border border-slate-800 flex items-center justify-center group-hover:scale-105 transition-transform duration-200">
                    {tool.icon()}
                  </div>
                  <span class="text-[10px] font-medium px-2 py-0.5 rounded-full bg-slate-800 text-slate-300 border border-slate-700/60">
                    {tool.badge}
                  </span>
                </div>

                <div>
                  <h3 class="text-sm font-semibold text-white group-hover:text-indigo-400 transition-colors flex items-center justify-between">
                    <span>{tool.title}</span>
                    <ArrowRight class="w-3.5 h-3.5 text-slate-500 group-hover:text-white group-hover:translate-x-0.5 transition-all opacity-0 group-hover:opacity-100" />
                  </h3>
                  <p class="text-[11px] text-slate-400 mt-1 line-clamp-2 leading-relaxed">
                    {tool.desc}
                  </p>
                </div>
              </div>

              <div class="pt-3 flex flex-wrap gap-1">
                <For each={tool.tags}>
                  {(tag) => (
                    <span class="text-[9px] font-mono px-1.5 py-0.5 rounded bg-slate-950/70 border border-slate-800/80 text-slate-400">
                      {tag}
                    </span>
                  )}
                </For>
              </div>
            </div>
          )}
        </For>
      </div>
    </div>
  );
}
