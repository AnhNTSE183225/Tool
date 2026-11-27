import { apiGet } from "../api/client";
import { ProviderStatusDTO } from "../types/downloader";
import { resolveEntityStatus } from "../types/fsm";
import { createEntityFsm } from "./fsm";

const DEFAULT_PROVIDERS: Record<string, ProviderStatusDTO> = {
  x: {
    provider: "x",
    name: "X / Twitter",
    status: "loading",
    message: "Checking session...",
  },
  pixiv: {
    provider: "pixiv",
    name: "Pixiv",
    status: "loading",
    message: "Checking session...",
  },
  tiktok: {
    provider: "tiktok",
    name: "TikTok",
    status: "active",
    message: "Engine Ready (HD Clean Stream)",
  },
  inkbunny: {
    provider: "inkbunny",
    name: "Inkbunny",
    status: "loading",
    message: "Checking session...",
  },
  furaffinity: {
    provider: "furaffinity",
    name: "FurAffinity",
    status: "loading",
    message: "Checking session...",
  },
  youtube: {
    provider: "youtube",
    name: "YouTube",
    status: "active",
    message: "Ready (Video & MP3)",
  },
};

export const providersFsm = createEntityFsm<Record<string, ProviderStatusDTO>>(
  "providers",
  DEFAULT_PROVIDERS,
  "idle"
);

export async function refreshProviders(forceCheck = false) {
  providersFsm.transitionTo("loading", forceCheck ? "Force refreshing sessions" : "Fetching provider status");
  try {
    const url = forceCheck
      ? "/api/auth/providers-status?force_check=true"
      : "/api/auth/providers-status";
    const raw = await apiGet<Record<string, any>>(url);
    const normalized: Record<string, ProviderStatusDTO> = {};
    for (const key of ["x", "pixiv", "tiktok", "inkbunny", "furaffinity", "youtube"]) {
      const entry = raw[key];
      if (entry) {
        normalized[key] = {
          provider: entry.provider || key,
          name: entry.name || key,
          status: resolveEntityStatus(entry),
          username: entry.username,
          r18_viewable: entry.r18_viewable,
          message: entry.message || "",
        };
      }
    }
    providersFsm.transitionTo("idle", "Provider statuses loaded", normalized);
  } catch (e: any) {
    providersFsm.transitionTo("error", e.message || "Failed to fetch provider status", undefined, e.message);
  }
}

export const providers = providersFsm.data;
