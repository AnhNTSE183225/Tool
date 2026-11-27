import { createEffect, createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { Portal } from "solid-js/web";
import { Check, ChevronDown } from "lucide-solid";

export interface SelectOption {
  value: string;
  label: string;
}

interface CustomSelectProps {
  value: string;
  options: SelectOption[];
  onChange: (value: string) => void;
  placeholder?: string;
  class?: string;
}

interface DropdownCoords {
  top?: number;
  bottom?: number;
  left: number;
  minWidth: number;
  maxHeight: number;
  placement: "bottom" | "top";
}

export function CustomSelect(props: CustomSelectProps) {
  const [open, setOpen] = createSignal(false);
  const [coords, setCoords] = createSignal<DropdownCoords>({
    top: 0,
    left: 0,
    minWidth: 120,
    maxHeight: 240,
    placement: "bottom",
  });
  let rootRef: HTMLDivElement | undefined;
  let triggerRef: HTMLButtonElement | undefined;
  let menuRef: HTMLDivElement | undefined;

  const currentLabel = () =>
    props.options.find((o) => o.value === props.value)?.label ||
    props.placeholder ||
    "Select...";

  const updatePosition = () => {
    if (!triggerRef) return;
    const rect = triggerRef.getBoundingClientRect();
    const spaceBelow = window.innerHeight - rect.bottom - 12;
    const spaceAbove = rect.top - 12;
    const flipUp = spaceBelow < 180 && spaceAbove > spaceBelow;
    const clampedLeft = Math.min(Math.max(8, rect.left), Math.max(8, window.innerWidth - Math.max(rect.width, 160) - 8));

    if (flipUp) {
      setCoords({
        bottom: window.innerHeight - rect.top + 6,
        left: clampedLeft,
        minWidth: rect.width,
        maxHeight: Math.min(260, Math.max(120, spaceAbove)),
        placement: "top",
      });
    } else {
      setCoords({
        top: rect.bottom + 6,
        left: clampedLeft,
        minWidth: rect.width,
        maxHeight: Math.min(260, Math.max(120, spaceBelow)),
        placement: "bottom",
      });
    }
  };

  createEffect(() => {
    if (open()) {
      updatePosition();
    }
  });

  const handleDocClick = (e: MouseEvent) => {
    const target = e.target as Node;
    if (rootRef?.contains(target) || menuRef?.contains(target)) {
      return;
    }
    setOpen(false);
  };

  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") setOpen(false);
  };

  const handleViewportChange = () => {
    if (open()) updatePosition();
  };

  onMount(() => {
    document.addEventListener("mousedown", handleDocClick);
    document.addEventListener("keydown", handleKeyDown);
    window.addEventListener("scroll", handleViewportChange, true);
    window.addEventListener("resize", handleViewportChange);
    onCleanup(() => {
      document.removeEventListener("mousedown", handleDocClick);
      document.removeEventListener("keydown", handleKeyDown);
      window.removeEventListener("scroll", handleViewportChange, true);
      window.removeEventListener("resize", handleViewportChange);
    });
  });

  return (
    <div ref={rootRef} class={`relative inline-block ${props.class ?? ""}`}>
      <button
        ref={triggerRef}
        type="button"
        onClick={() => {
          const next = !open();
          if (next) updatePosition();
          setOpen(next);
        }}
        class="w-full flex items-center justify-between gap-2 rounded-lg border border-slate-700/80 bg-slate-950 hover:border-slate-600 px-2.5 py-1.5 text-xs text-slate-200 transition-colors cursor-pointer select-none"
      >
        <span class="truncate">{currentLabel()}</span>
        <ChevronDown
          class={`w-3.5 h-3.5 text-slate-400 shrink-0 transition-transform duration-200 ${
            open() ? "rotate-180" : ""
          }`}
        />
      </button>

      <Show when={open()}>
        <Portal>
          <div
            ref={menuRef}
            onClick={(e) => e.stopPropagation()}
            onMouseDown={(e) => e.stopPropagation()}
            class="fixed z-[9999] max-w-[280px] overflow-y-auto rounded-xl border border-slate-700/90 bg-slate-900/95 backdrop-blur-md p-1 shadow-2xl"
            style={{
              left: `${coords().left}px`,
              ...(coords().placement === "top"
                ? { bottom: `${coords().bottom}px`, "transform-origin": "bottom left" }
                : { top: `${coords().top}px`, "transform-origin": "top left" }),
              "min-width": `${coords().minWidth}px`,
              "max-height": `${coords().maxHeight}px`,
            }}
          >
            <For each={props.options}>
              {(opt) => {
                const active = () => opt.value === props.value;
                return (
                  <button
                    type="button"
                    onClick={() => {
                      props.onChange(opt.value);
                      setOpen(false);
                    }}
                    class={`w-full flex items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-xs text-left transition-colors cursor-pointer ${
                      active()
                        ? "bg-indigo-600/25 text-indigo-200 font-medium"
                        : "text-slate-300 hover:bg-slate-800/80 hover:text-white"
                    }`}
                  >
                    <span class="truncate">{opt.label}</span>
                    <Show when={active()}>
                      <Check class="w-3.5 h-3.5 text-indigo-400 shrink-0" />
                    </Show>
                  </button>
                );
              }}
            </For>
          </div>
        </Portal>
      </Show>
    </div>
  );
}
