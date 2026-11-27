import { createSignal, Show } from "solid-js";
import { apiDelete, apiPost } from "../../api/client";
import { createEntityFsm } from "../../stores/fsm";
import { refreshProviders } from "../../stores/providers";
import { toast } from "../../stores/toast";
import { AuthPlatformId } from "../../types/downloader";
import { Key, X } from "lucide-solid";

interface CookieModalProps {
  open: boolean;
  platform: AuthPlatformId;
  onClose: () => void;
}

export function CookieModal(props: CookieModalProps) {
  const [cookieInput, setCookieInput] = createSignal("");
  const saveFsm = createEntityFsm<null>("cookie-modal", null, "idle");

  const hintText = () => {
    switch (props.platform) {
      case "x":
        return "Paste your auth_token or full cookie string from Brave to unlock protected & adult posts.";
      case "pixiv":
        return "Paste your PHPSESSID cookie value from Brave to view R-18 and restricted works.";
      case "furaffinity":
        return "Paste your 'a' and 'b' cookie values (e.g. a=...; b=...) to access sensitive art.";
      case "inkbunny":
        return "Paste your Inkbunny session cookie to view restricted & member submissions.";
    }
  };

  const placeholderText = () => {
    switch (props.platform) {
      case "x":
        return "auth_token=xxxxxx; ct0=yyyyyy...";
      case "pixiv":
        return "PHPSESSID=xxxxxx...";
      case "furaffinity":
        return "a=xxxxxx; b=yyyyyy...";
      case "inkbunny":
        return "PHPSESSID=xxxxxx...";
    }
  };

  const handleSave = async () => {
    const val = cookieInput().trim();
    if (!val) {
      toast.error("Cookie string cannot be empty.");
      return;
    }
    saveFsm.transitionTo("loading", "Saving cookie");
    try {
      const res = await apiPost<{ success: boolean; message?: string }>(
        `/api/auth/cookie/${props.platform}`,
        { cookie: val }
      );
      saveFsm.transitionTo("idle", "Cookie saved");
      toast.success(res.message || `${props.platform.toUpperCase()} cookie saved!`);
      setCookieInput("");
      props.onClose();
      refreshProviders(true);
    } catch (e: any) {
      saveFsm.transitionTo("error", e.message, null, e.message);
      toast.error(e.message || "Failed to save cookie.");
    }
  };

  const handleClear = async () => {
    saveFsm.transitionTo("loading", "Clearing cookie");
    try {
      await apiDelete(`/api/auth/cookie/${props.platform}`);
      saveFsm.transitionTo("idle", "Cookie cleared");
      toast.info(`${props.platform.toUpperCase()} cookie cleared.`);
      setCookieInput("");
      props.onClose();
      refreshProviders(true);
    } catch (e: any) {
      saveFsm.transitionTo("error", e.message, null, e.message);
      toast.error(e.message);
    }
  };

  return (
    <Show when={props.open}>
      <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 backdrop-blur-sm p-4">
        <div class="w-full max-w-md rounded-2xl border border-slate-800 bg-slate-900 p-5 shadow-2xl space-y-4">
          <div class="flex items-center justify-between">
            <h3 class="text-sm font-bold text-white flex items-center gap-2">
              <Key class="w-4 h-4 text-amber-400" />
              Configure {props.platform.toUpperCase()} Session Cookie
            </h3>
            <button onClick={props.onClose} class="text-slate-400 hover:text-white cursor-pointer">
              <X class="w-4 h-4" />
            </button>
          </div>

          <p class="text-xs text-slate-400">{hintText()}</p>

          <textarea
            rows={4}
            value={cookieInput()}
            onInput={(e) => setCookieInput(e.currentTarget.value)}
            placeholder={placeholderText()}
            class="w-full rounded-lg border border-slate-800 bg-slate-950 p-3 font-mono text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
          />

          <p class="text-[11px] text-slate-400">
            Tip: In Brave/Chrome press <kbd class="px-1 py-0.5 rounded bg-slate-800 text-[10px]">F12</kbd> → Application → Cookies → Copy cookie value.
          </p>

          <div class="flex items-center justify-between pt-2">
            <button
              onClick={handleClear}
              disabled={saveFsm.status() === "loading"}
              class="px-3 py-1.5 rounded-lg border border-rose-500/30 text-xs text-rose-400 hover:bg-rose-950/30 cursor-pointer"
            >
              Clear Cookie
            </button>
            <div class="flex gap-2">
              <button
                onClick={props.onClose}
                class="px-3 py-1.5 rounded-lg text-xs text-slate-400 hover:text-white cursor-pointer"
              >
                Cancel
              </button>
              <button
                onClick={handleSave}
                disabled={saveFsm.status() === "loading" || !cookieInput().trim()}
                class="px-4 py-1.5 rounded-lg bg-indigo-600 hover:bg-indigo-500 disabled:opacity-40 text-xs font-medium text-white cursor-pointer"
              >
                {saveFsm.status() === "loading" ? "Saving..." : "Save Cookie"}
              </button>
            </div>
          </div>
        </div>
      </div>
    </Show>
  );
}
