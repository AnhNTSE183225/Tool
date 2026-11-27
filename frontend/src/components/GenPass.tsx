import { createSignal, Show } from "solid-js";
import { apiPost } from "../api/client";
import { toast } from "../stores/toast";
import { Check, Copy, KeyRound, RefreshCw } from "lucide-solid";

export function GenPass() {
  const [length, setLength] = createSignal(16);
  const [allowNumbers, setAllowNumbers] = createSignal(true);
  const [allowLower, setAllowLower] = createSignal(true);
  const [allowUpper, setAllowUpper] = createSignal(true);
  const [allowSymbols, setAllowSymbols] = createSignal(true);
  const [symbols, setSymbols] = createSignal("!@#$%^&*");
  const [excludeSimilar, setExcludeSimilar] = createSignal(true);
  const [excludeSequential, setExcludeSequential] = createSignal(true);
  const [excludeRepeated, setExcludeRepeated] = createSignal(true);
  const [startWithLetter, setStartWithLetter] = createSignal(true);
  const [password, setPassword] = createSignal("");
  const [copied, setCopied] = createSignal(false);
  const [loading, setLoading] = createSignal(false);

  const generate = async () => {
    setLoading(true);
    try {
      const res = await apiPost<{ success: boolean; password?: string; error?: string }>(
        "/api/genpass/generate",
        {
          length: length(),
          allow_numbers: allowNumbers(),
          allow_lower: allowLower(),
          allow_upper: allowUpper(),
          allow_symbols: allowSymbols(),
          symbols: symbols(),
          exclude_similar: excludeSimilar(),
          exclude_sequential: excludeSequential(),
          exclude_repeated: excludeRepeated(),
          start_with_letter: startWithLetter(),
        }
      );
      if (res.success && res.password) {
        setPassword(res.password);
        setCopied(false);
      } else {
        toast.error(res.error || "Failed to generate password");
      }
    } catch (e: any) {
      toast.error(e.message);
    } finally {
      setLoading(false);
    }
  };

  const copyPwd = async () => {
    if (!password()) return;
    await navigator.clipboard.writeText(password());
    setCopied(true);
    toast.success("Password copied to clipboard");
    window.setTimeout(() => setCopied(false), 2000);
  };

  return (
    <div class="max-w-2xl mx-auto space-y-5">
      <div class="flex items-center justify-between border-b border-slate-800 pb-3">
        <div>
          <h2 class="text-lg font-bold text-white flex items-center gap-2">
            <KeyRound class="w-5 h-5 text-amber-400" />
            GenPass Generator
          </h2>
          <p class="text-xs text-slate-400">Cryptographically secure password generator</p>
        </div>
      </div>

      <div class="rounded-xl border border-slate-800 bg-slate-900/60 p-4 space-y-4">
        <div class="flex items-center gap-2">
          <input
            type="text"
            readonly
            value={password()}
            placeholder="Click Generate to create a password..."
            class="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-3 py-2.5 text-sm font-mono text-emerald-300 focus:outline-none"
          />
          <button
            onClick={copyPwd}
            disabled={!password()}
            class="px-3 py-2.5 rounded-lg border border-slate-700 bg-slate-800 hover:bg-slate-700 text-xs text-slate-200 flex items-center gap-1.5 cursor-pointer disabled:opacity-40"
          >
            <Show when={copied()} fallback={<Copy class="w-4 h-4" />}>
              <Check class="w-4 h-4 text-emerald-400" />
            </Show>
            <span>{copied() ? "Copied" : "Copy"}</span>
          </button>
          <button
            onClick={generate}
            disabled={loading()}
            class="px-4 py-2.5 rounded-lg bg-amber-600 hover:bg-amber-500 text-xs font-semibold text-white flex items-center gap-1.5 cursor-pointer"
          >
            <RefreshCw class={`w-4 h-4 ${loading() ? "animate-spin" : ""}`} />
            <span>Generate</span>
          </button>
        </div>

        <div class="space-y-2">
          <div class="flex justify-between text-xs text-slate-300">
            <span>Length</span>
            <span class="font-mono font-bold text-amber-400">{length()}</span>
          </div>
          <input
            type="range"
            min="6"
            max="64"
            value={length()}
            onInput={(e) => setLength(Number(e.currentTarget.value))}
            class="w-full accent-amber-500"
          />
        </div>

        <div class="grid grid-cols-2 sm:grid-cols-3 gap-2.5 text-xs text-slate-300">
          <label class="flex items-center gap-2 cursor-pointer">
            <input type="checkbox" checked={allowLower()} onChange={(e) => setAllowLower(e.currentTarget.checked)} />
            Lowercase (a-z)
          </label>
          <label class="flex items-center gap-2 cursor-pointer">
            <input type="checkbox" checked={allowUpper()} onChange={(e) => setAllowUpper(e.currentTarget.checked)} />
            Uppercase (A-Z)
          </label>
          <label class="flex items-center gap-2 cursor-pointer">
            <input type="checkbox" checked={allowNumbers()} onChange={(e) => setAllowNumbers(e.currentTarget.checked)} />
            Numbers (0-9)
          </label>
          <label class="flex items-center gap-2 cursor-pointer">
            <input type="checkbox" checked={allowSymbols()} onChange={(e) => setAllowSymbols(e.currentTarget.checked)} />
            Symbols
          </label>
          <label class="flex items-center gap-2 cursor-pointer">
            <input type="checkbox" checked={excludeSimilar()} onChange={(e) => setExcludeSimilar(e.currentTarget.checked)} />
            No Similar (oO0ilI1)
          </label>
          <label class="flex items-center gap-2 cursor-pointer">
            <input type="checkbox" checked={excludeSequential()} onChange={(e) => setExcludeSequential(e.currentTarget.checked)} />
            No Sequential
          </label>
          <label class="flex items-center gap-2 cursor-pointer">
            <input type="checkbox" checked={excludeRepeated()} onChange={(e) => setExcludeRepeated(e.currentTarget.checked)} />
            No Repeated
          </label>
          <label class="flex items-center gap-2 cursor-pointer">
            <input type="checkbox" checked={startWithLetter()} onChange={(e) => setStartWithLetter(e.currentTarget.checked)} />
            Start w/ Letter
          </label>
        </div>

        <Show when={allowSymbols()}>
          <div class="space-y-1">
            <label class="text-xs text-slate-400">Allowed Symbols</label>
            <input
              type="text"
              value={symbols()}
              onInput={(e) => setSymbols(e.currentTarget.value)}
              class="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs font-mono text-slate-200"
            />
          </div>
        </Show>
      </div>
    </div>
  );
}
