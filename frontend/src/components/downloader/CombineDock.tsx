import { Show } from "solid-js";
import { PostGroup } from "../../types/downloader";
import { Merge } from "lucide-solid";

interface CombineDockProps {
  markedKeys: Set<string>;
  groups: PostGroup[];
  onClear: () => void;
  onCombine: (keys: string[]) => void;
}

export function CombineDock(props: CombineDockProps) {
  const count = () => props.markedKeys.size;
  const totalItems = () =>
    props.groups
      .filter((g) => props.markedKeys.has(g.groupKey))
      .reduce((acc, g) => acc + g.items.length, 0);

  return (
    <Show when={count() > 0}>
      <div class="fixed bottom-5 left-1/2 -translate-x-1/2 z-50 w-[calc(100%-2rem)] max-w-xl">
        <div class="flex flex-wrap items-center justify-between gap-3 px-4 py-3 rounded-2xl border border-purple-500/50 bg-slate-950/95 backdrop-blur-xl shadow-2xl">
          <div class="flex items-center gap-2.5 min-w-0">
            <div class="w-8 h-8 rounded-xl bg-purple-600/25 border border-purple-400/40 flex items-center justify-center shrink-0">
              <Merge class="w-4 h-4 text-purple-300" />
            </div>
            <div class="min-w-0">
              <div class="text-xs font-semibold text-white">
                {count()} {count() === 1 ? "link" : "links"} marked to combine
              </div>
              <div class="text-[11px] text-slate-400 truncate">
                {count() < 2
                  ? "Click 'Combine' on 1 or more additional links"
                  : `${totalItems()} media items ready to merge into one ordered folder`}
              </div>
            </div>
          </div>

          <div class="flex items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={props.onClear}
              class="px-2.5 py-1.5 rounded-lg text-xs text-slate-400 hover:text-white cursor-pointer"
            >
              Clear
            </button>
            <button
              type="button"
              disabled={count() < 2}
              onClick={() => props.onCombine(Array.from(props.markedKeys))}
              class="px-3.5 py-1.5 rounded-lg bg-purple-600 hover:bg-purple-500 disabled:opacity-40 text-xs font-semibold text-white flex items-center gap-1.5 cursor-pointer"
            >
              <Merge class="w-3.5 h-3.5" />
              Combine Now ({count()})
            </button>
          </div>
        </div>
      </div>
    </Show>
  );
}
