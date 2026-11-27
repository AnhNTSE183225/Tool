import { For, Show } from "solid-js";
import { apiGet, apiPost } from "../../api/client";
import { createEntityFsm } from "../../stores/fsm";
import { providers, refreshProviders } from "../../stores/providers";
import { toast } from "../../stores/toast";
import { AuthPlatformId } from "../../types/downloader";
import { resolveEntityStatus } from "../../types/fsm";
import { Key, LogIn, RotateCw } from "lucide-solid";
import { PlatformIcon } from "./PlatformLogos";

interface ProviderStatusBarProps {
  onOpenCookieModal: (platform: AuthPlatformId) => void;
}

interface LoginSessionState {
  platform: AuthPlatformId | null;
  message: string;
}

export function ProviderStatusBar(props: ProviderStatusBarProps) {
  const loginFsm = createEntityFsm<LoginSessionState>(
    "auth-browser-login",
    { platform: null, message: "" },
    "idle"
  );

  const launchLogin = async (platform: AuthPlatformId) => {
    loginFsm.transitionTo("active", `Launching ${platform} login`, {
      platform,
      message: `Launching browser for ${platform.toUpperCase()}...`,
    });

    try {
      const res = await apiPost<{ message: string }>(`/api/auth/launch-login/${platform}`);
      loginFsm.setData({ platform, message: res.message });
      toast.info(res.message);

      loginFsm.setIntervalTracked(async () => {
        if (document.hidden) return;
        try {
          const st = await apiGet<{ status: string; message: string; error?: string }>(
            `/api/auth/login-status/${platform}`
          );
          const next = resolveEntityStatus(st);
          loginFsm.setData({ platform, message: st.message || "" });

          if (next === "idle") {
            loginFsm.transitionTo("idle", "Browser login completed", { platform: null, message: "" });
            toast.success(st.message || `${platform.toUpperCase()} session captured!`);
            refreshProviders(true);
          } else if (next === "error") {
            const errMsg = st.error || st.message || "Browser login failed";
            loginFsm.transitionTo("error", errMsg, { platform: null, message: "" }, errMsg);
            toast.error(errMsg);
            refreshProviders(true);
          }
        } catch {}
      }, 1200);
    } catch (e: any) {
      loginFsm.transitionTo("error", e.message, { platform: null, message: "" }, e.message);
      toast.error(e.message);
    }
  };

  const cancelLogin = async () => {
    const plat = loginFsm.data().platform;
    if (plat) {
      await apiPost(`/api/auth/cancel-login/${plat}`).catch(() => {});
    }
    loginFsm.transitionTo("idle", "Login cancelled by user", { platform: null, message: "" });
    toast.info("Cancelled browser login");
  };

  const list = () =>
    ["x", "pixiv", "tiktok", "inkbunny", "furaffinity", "youtube"]
      .map((k) => providers()[k])
      .filter(Boolean);

  return (
    <div class="space-y-3">
      <div class="flex flex-wrap items-stretch gap-2.5">
        <For each={list()}>
          {(p) => {
            const isAuth = () => ["x", "pixiv", "inkbunny", "furaffinity"].includes(p.provider);
            const isLoggedIn = () => p.status === "active";
            const needsWarn = () => isAuth() && !isLoggedIn();

            return (
              <div
                class={`flex-1 min-w-[215px] rounded-xl border p-3 flex items-center justify-between gap-2 transition-all duration-200 hover:border-slate-700 ${
                  needsWarn()
                    ? "bg-amber-950/15 border-amber-500/30"
                    : "bg-slate-900/60 border-slate-800"
                }`}
              >
                <div class="flex items-center gap-2.5 min-w-0">
                  <div class="w-8 h-8 rounded-lg bg-slate-950 border border-slate-800 flex items-center justify-center shrink-0">
                    <PlatformIcon platform={p.provider} class="w-4 h-4" />
                  </div>
                  <div class="min-w-0">
                    <div class="flex items-center gap-1.5">
                      <span class="font-semibold text-xs text-white">{p.name}</span>
                      <span
                        class={`w-2 h-2 rounded-full shrink-0 ${
                          p.status === "active"
                            ? "bg-emerald-400"
                            : p.status === "loading"
                            ? "bg-indigo-400 animate-pulse"
                            : "bg-amber-400 animate-pulse"
                        }`}
                      />
                    </div>
                    <p
                      class={`text-[11px] truncate ${
                        isLoggedIn() ? "text-emerald-400/90" : "text-amber-400/90"
                      }`}
                      title={p.message}
                    >
                      {p.message}
                    </p>
                  </div>
                </div>

                <Show
                  when={isAuth()}
                  fallback={
                    <span class="px-2 py-0.5 rounded-md bg-slate-950 border border-slate-800 text-[10px] text-slate-400 shrink-0">
                      Public
                    </span>
                  }
                >
                  <div class="flex items-center gap-1 shrink-0">
                    <button
                      type="button"
                      onClick={() => props.onOpenCookieModal(p.provider as AuthPlatformId)}
                      class="w-7 h-7 rounded-md flex items-center justify-center text-slate-400 hover:text-amber-400 hover:bg-slate-800 cursor-pointer"
                      title="Manual Cookie / Token"
                    >
                      <Key class="w-3.5 h-3.5" />
                    </button>
                    <button
                      type="button"
                      disabled={loginFsm.status() === "active"}
                      onClick={() => launchLogin(p.provider as AuthPlatformId)}
                      class={`h-7 px-2.5 rounded-md text-[11px] font-medium flex items-center gap-1 cursor-pointer disabled:opacity-40 ${
                        isLoggedIn()
                          ? "text-slate-400 hover:text-white hover:bg-slate-800"
                          : "bg-indigo-600 hover:bg-indigo-500 text-white"
                      }`}
                    >
                      <Show when={!isLoggedIn()} fallback={<span>Reconnect</span>}>
                        <LogIn class="w-3 h-3" />
                        <span>Log In</span>
                      </Show>
                    </button>
                  </div>
                </Show>
              </div>
            );
          }}
        </For>
      </div>

      <Show when={loginFsm.status() === "active" && loginFsm.data().platform}>
        <div class="rounded-xl border border-indigo-500/40 bg-indigo-950/30 p-3.5 flex items-center justify-between gap-4">
          <div class="flex items-center gap-3 min-w-0">
            <RotateCw class="w-4 h-4 animate-spin text-indigo-400 shrink-0" />
            <div class="min-w-0">
              <div class="text-xs font-semibold text-indigo-200">
                Browser Login Active ({loginFsm.data().platform?.toUpperCase()})
              </div>
              <div class="text-[11px] text-indigo-300/80 truncate">{loginFsm.data().message}</div>
            </div>
          </div>
          <button
            type="button"
            onClick={cancelLogin}
            class="px-3 py-1.5 rounded-lg border border-indigo-500/30 text-xs text-rose-300 hover:bg-rose-950/30 cursor-pointer shrink-0"
          >
            Cancel Login
          </button>
        </div>
      </Show>
    </div>
  );
}
