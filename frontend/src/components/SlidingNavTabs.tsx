import { createEffect, createSignal, For, JSX, onCleanup, onMount, Show } from "solid-js";

export interface NavTabItem {
  id: string;
  label: string;
  icon: () => JSX.Element;
  badge?: boolean;
}

interface SlidingNavTabsProps {
  items: NavTabItem[];
  currentTab: string;
  onSelectTab: (id: string) => void;
  class?: string;
}

export function SlidingNavTabs(props: SlidingNavTabsProps) {
  let containerRef: HTMLDivElement | undefined;
  const tabRefs: Record<string, HTMLButtonElement | undefined> = {};
  const [pill, setPill] = createSignal({ left: 0, width: 0, opacity: 0 });

  const updatePill = () => {
    const activeBtn = tabRefs[props.currentTab];
    if (activeBtn) {
      setPill({
        left: activeBtn.offsetLeft,
        width: activeBtn.offsetWidth,
        opacity: 1,
      });
      if (containerRef) {
        const btnLeft = activeBtn.offsetLeft;
        const btnRight = btnLeft + activeBtn.offsetWidth;
        if (btnLeft < containerRef.scrollLeft) {
          containerRef.scrollTo({ left: btnLeft - 8, behavior: "smooth" });
        } else if (btnRight > containerRef.scrollLeft + containerRef.clientWidth) {
          containerRef.scrollTo({ left: btnRight - containerRef.clientWidth + 8, behavior: "smooth" });
        }
      }
    }
  };

  createEffect(() => {
    void props.currentTab;
    requestAnimationFrame(updatePill);
  });

  onMount(() => {
    updatePill();
    window.addEventListener("resize", updatePill);
    onCleanup(() => window.removeEventListener("resize", updatePill));
  });

  return (
    <div
      ref={containerRef}
      class={`relative flex items-center gap-1 p-1 rounded-xl bg-slate-900/60 border border-slate-800/60 ${props.class ?? ""}`}
    >
      <div
        class="absolute top-1 bottom-1 rounded-lg bg-slate-800 border border-slate-700/60 shadow-sm pointer-events-none transition-all duration-300"
        style={{
          transform: `translateX(${pill().left}px)`,
          width: `${pill().width}px`,
          opacity: pill().opacity,
          "transition-timing-function": "cubic-bezier(0.16, 1, 0.3, 1)",
        }}
      />

      <For each={props.items}>
        {(item) => {
          const isActive = () => props.currentTab === item.id;
          return (
            <button
              ref={(el) => {
                tabRefs[item.id] = el;
              }}
              onClick={() => props.onSelectTab(item.id)}
              class={`relative z-10 flex items-center gap-1.5 2xl:gap-2 px-2.5 2xl:px-3 py-1.5 rounded-lg text-xs font-medium whitespace-nowrap shrink-0 transition-colors duration-200 cursor-pointer select-none ${
                isActive()
                  ? "text-white font-semibold"
                  : "text-slate-400 hover:text-slate-200 hover:bg-white/[0.04]"
              }`}
            >
              <span>{item.icon()}</span>
              <span>{item.label}</span>
              <Show when={item.badge}>
                <span class="w-2 h-2 rounded-full bg-indigo-400 shadow-[0_0_8px_#818cf8] animate-pulse" />
              </Show>
            </button>
          );
        }}
      </For>
    </div>
  );
}
