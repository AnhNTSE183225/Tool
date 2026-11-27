import { For, Show } from "solid-js";
import { ProgressSnapshotDTO } from "../../types/downloader";
import { EntityStatus } from "../../types/fsm";
import { CheckCircle2, RotateCw, Square, X } from "lucide-solid";

interface DownloadJobsPanelProps {
  status: EntityStatus;
  progress: ProgressSnapshotDTO;
  onCancelJob: (jobId: string) => void;
  onClearJobs: (jobId?: string) => void;
}

export function DownloadJobsPanel(props: DownloadJobsPanelProps) {
  const hasJobs = () => props.status === "active" || (props.progress.jobs?.length ?? 0) > 0;
  const hasFinished = () => props.progress.jobs?.some((j) => j.status !== "active") ?? false;

  return (
    <Show when={hasJobs()}>
      <div class="rounded-2xl border border-indigo-500/35 bg-slate-900/80 backdrop-blur-md p-4 space-y-3 shadow-lg">
        <div class="flex items-center justify-between gap-2">
          <div class="flex items-center gap-2 text-xs font-semibold text-white">
            <Show
              when={props.status === "active"}
              fallback={<CheckCircle2 class="w-4 h-4 text-emerald-400" />}
            >
              <RotateCw class="w-4 h-4 animate-spin text-indigo-400" />
            </Show>
            <span>
              {props.status === "active"
                ? `Active Background Downloads (${props.progress.active_count || 1})`
                : "Recent Background Downloads"}
            </span>
          </div>

          <Show when={hasFinished()}>
            <button
              type="button"
              onClick={() => props.onClearJobs()}
              class="text-[11px] text-slate-400 hover:text-white px-2 py-1 rounded hover:bg-slate-800 cursor-pointer"
            >
              Clear Finished
            </button>
          </Show>
        </div>

        <div class="space-y-2">
          <For each={props.progress.jobs}>
            {(job) => {
              const pct = () => (job.total > 0 ? Math.min(100, Math.round((job.current / job.total) * 100)) : 0);
              const isActive = () => job.status === "active";
              return (
                <div
                  class={`rounded-xl border p-3 space-y-2 ${
                    isActive()
                      ? "border-indigo-500/40 bg-indigo-950/25"
                      : job.status === "error"
                      ? "border-rose-500/30 bg-rose-950/20"
                      : "border-emerald-500/25 bg-emerald-950/15"
                  }`}
                >
                  <div class="flex flex-wrap items-center justify-between gap-2 text-xs">
                    <div class="flex items-center gap-2 min-w-0 flex-1">
                      <span class="font-semibold text-slate-100 truncate">{job.label}</span>
                      <span class="text-[11px] text-slate-400 font-mono truncate hidden sm:inline">
                        — {job.message}
                      </span>
                    </div>

                    <div class="flex items-center gap-2 shrink-0">
                      <span class="font-mono text-[11px] text-indigo-300">
                        {job.current} / {job.total} ({pct()}%)
                      </span>
                      <Show
                        when={isActive()}
                        fallback={
                          <button
                            type="button"
                            onClick={() => props.onClearJobs(job.job_id)}
                            class="p-1 rounded hover:bg-slate-800 text-slate-400 hover:text-white cursor-pointer"
                            title="Dismiss"
                          >
                            <X class="w-3.5 h-3.5" />
                          </button>
                        }
                      >
                        <button
                          type="button"
                          onClick={() => props.onCancelJob(job.job_id)}
                          class="px-2 py-0.5 rounded border border-rose-500/40 bg-rose-950/40 hover:bg-rose-900/50 text-[10px] text-rose-300 flex items-center gap-1 cursor-pointer"
                        >
                          <Square class="w-2.5 h-2.5 fill-current" />
                          Stop
                        </button>
                      </Show>
                    </div>
                  </div>

                  <div class="h-1.5 rounded-full bg-slate-800 overflow-hidden">
                    <div
                      class={`h-full transition-all duration-200 ${
                        isActive() ? "bg-indigo-500" : "bg-emerald-500"
                      }`}
                      style={{ width: `${pct()}%` }}
                    />
                  </div>

                  <div class="flex items-center justify-between gap-2 text-[10px] text-slate-400 font-mono">
                    <span class="truncate">{isActive() ? job.current_file || job.message : job.message}</span>
                    <Show when={job.saved_path}>
                      <span class="truncate max-w-[240px] text-slate-500">{job.saved_path}</span>
                    </Show>
                  </div>
                </div>
              );
            }}
          </For>
        </div>
      </div>
    </Show>
  );
}
