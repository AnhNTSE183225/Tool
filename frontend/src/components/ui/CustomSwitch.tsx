interface CustomSwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label?: string;
}

export function CustomSwitch(props: CustomSwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={props.checked}
      onClick={() => props.onChange(!props.checked)}
      class="inline-flex items-center gap-2 cursor-pointer select-none group"
    >
      <span
        class={`relative inline-flex h-4 w-7 shrink-0 items-center rounded-full border transition-colors duration-200 ${
          props.checked
            ? "bg-indigo-600 border-indigo-500"
            : "bg-slate-800 border-slate-700 group-hover:border-slate-600"
        }`}
      >
        <span
          class={`inline-block h-3 w-3 rounded-full bg-white shadow transition-transform duration-200 ${
            props.checked ? "translate-x-3.5" : "translate-x-0.5"
          }`}
          style={{ "transition-timing-function": "cubic-bezier(0.16, 1, 0.3, 1)" }}
        />
      </span>
      {props.label && <span class="text-xs text-slate-300 group-hover:text-white">{props.label}</span>}
    </button>
  );
}
