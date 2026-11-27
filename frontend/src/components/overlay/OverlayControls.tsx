import { For, Match, Show, Switch } from "solid-js";
import { OverlayRemoverStore } from "../../stores/overlayRemoverStore";
import { OverlayMode } from "../../types/overlayRemover";
import { CustomSwitch } from "../ui/CustomSwitch";
import { Crop, Crosshair, RotateCw, ShieldAlert, Sliders, Wand2 } from "lucide-solid";

export function OverlayControls(props: { store: OverlayRemoverStore }) {
  const w = () => props.store.previewFsm.data()?.width || props.store.videoProbe()?.width || 720;
  const h = () => props.store.previewFsm.data()?.height || props.store.videoProbe()?.height || 1280;

  return (
    <div class="space-y-3">
      {/* ROI Card */}
      <div class="rounded-2xl border border-slate-800 bg-slate-900/60 overflow-hidden shadow-md">
        <div class="p-3 border-b border-slate-800/80 flex items-center justify-between gap-2">
          <div>
            <div class="flex items-center gap-1.5 text-xs font-semibold text-slate-100">
              <Crop class="w-4 h-4 text-cyan-400" />
              <span>Bounding Box ROI</span>
            </div>
            <p class="text-[10px] text-slate-400 mt-0.5">Prevents background blowout outside the overlay zone.</p>
          </div>
          <CustomSwitch
            checked={props.store.useRoi()}
            onChange={(val) => {
              props.store.setUseRoi(val);
              props.store.schedulePreviewRefresh();
            }}
          />
        </div>

        <div class="p-3 space-y-2.5">
          <Show
            when={props.store.useRoi()}
            fallback={
              <div class="text-[11px] text-amber-300 flex items-center gap-1.5 p-2 rounded bg-amber-950/20 border border-amber-500/20">
                <ShieldAlert class="w-3.5 h-3.5 shrink-0 text-amber-400" />
                <span>Full-frame processing active. Enable ROI for portrait overlays.</span>
              </div>
            }
          >
            <div class="grid grid-cols-2 gap-2.5 text-xs">
              <div>
                <span class="text-[10px] text-slate-400 font-mono block">Left (X): {props.store.roiX()}px</span>
                <input
                  type="range"
                  min="0"
                  max={Math.max(10, w() - 50)}
                  step="2"
                  value={props.store.roiX()}
                  onInput={(e) => {
                    props.store.setRoiX(Number(e.currentTarget.value));
                    props.store.schedulePreviewRefresh();
                  }}
                  class="w-full accent-cyan-500"
                />
              </div>
              <div>
                <span class="text-[10px] text-slate-400 font-mono block">Top (Y): {props.store.roiY()}px</span>
                <input
                  type="range"
                  min="0"
                  max={Math.max(10, h() - 50)}
                  step="2"
                  value={props.store.roiY()}
                  onInput={(e) => {
                    props.store.setRoiY(Number(e.currentTarget.value));
                    props.store.schedulePreviewRefresh();
                  }}
                  class="w-full accent-cyan-500"
                />
              </div>
              <div>
                <span class="text-[10px] text-slate-400 font-mono block">Width (W): {props.store.roiW()}px</span>
                <input
                  type="range"
                  min="20"
                  max={Math.max(20, w() - props.store.roiX())}
                  step="2"
                  value={props.store.roiW()}
                  onInput={(e) => {
                    props.store.setRoiW(Number(e.currentTarget.value));
                    props.store.schedulePreviewRefresh();
                  }}
                  class="w-full accent-cyan-500"
                />
              </div>
              <div>
                <span class="text-[10px] text-slate-400 font-mono block">Height (H): {props.store.roiH()}px</span>
                <input
                  type="range"
                  min="20"
                  max={Math.max(20, h() - props.store.roiY())}
                  step="2"
                  value={props.store.roiH()}
                  onInput={(e) => {
                    props.store.setRoiH(Number(e.currentTarget.value));
                    props.store.schedulePreviewRefresh();
                  }}
                  class="w-full accent-cyan-500"
                />
              </div>
            </div>

            <div class="flex items-center justify-between pt-1">
              <span class="text-[10px] text-slate-500 font-mono">
                [{props.store.roiX()}, {props.store.roiY()}, {props.store.roiW()}, {props.store.roiH()}] (
                {((props.store.roiW() / w()) * 100).toFixed(0)}% &times;{" "}
                {((props.store.roiH() / h()) * 100).toFixed(0)}%)
              </span>
              <button
                type="button"
                disabled={props.store.detectFsm.status() === "loading"}
                onClick={() => props.store.handleAutoDetect()}
                class="h-6 px-2 rounded text-[10px] text-cyan-400 hover:bg-cyan-950/30 flex items-center gap-1 cursor-pointer"
              >
                <Crosshair class="w-3 h-3" /> Re-Detect ROI
              </button>
            </div>
          </Show>
        </div>
      </div>

      {/* Restoration Controls Card */}
      <div class="rounded-2xl border border-slate-800 bg-slate-900/60 overflow-hidden shadow-md">
        <div class="p-3 border-b border-slate-800/80 flex flex-wrap items-center justify-between gap-2">
          <span class="flex items-center gap-1.5 text-xs font-semibold text-slate-100">
            <Sliders class="w-4 h-4 text-rose-400" />
            Restoration Controls
          </span>

          <div class="flex items-center gap-1 bg-slate-950 p-0.5 rounded-lg border border-slate-800 text-[10px]">
            <For
              each={[
                { id: "alpha_unmix" as OverlayMode, label: "Alpha Unmix" },
                { id: "demix" as OverlayMode, label: "AC Demix" },
                { id: "inpaint" as OverlayMode, label: "Inpaint" },
              ]}
            >
              {(m) => (
                <button
                  type="button"
                  onClick={() => {
                    props.store.setMode(m.id);
                    props.store.schedulePreviewRefresh();
                  }}
                  class={`px-2 py-0.5 rounded cursor-pointer transition-colors ${
                    props.store.mode() === m.id
                      ? m.id === "alpha_unmix"
                        ? "bg-rose-600 text-white font-medium"
                        : "bg-slate-800 text-white font-medium"
                      : "text-slate-400 hover:text-slate-200"
                  }`}
                >
                  {m.label}
                </button>
              )}
            </For>
          </div>
        </div>

        <div class="p-3 space-y-3 text-xs">
          <Switch>
            <Match when={props.store.mode() === "alpha_unmix"}>
              <div class="space-y-3">
                <div>
                  <div class="flex justify-between">
                    <span class="text-slate-300 font-medium">Overlay Opacity (α)</span>
                    <span class="font-mono text-rose-400 font-bold">{(props.store.alpha() * 100).toFixed(0)}%</span>
                  </div>
                  <input
                    type="range"
                    min="0.05"
                    max="0.95"
                    step="0.01"
                    value={props.store.alpha()}
                    onInput={(e) => {
                      props.store.setAlpha(Number(e.currentTarget.value));
                      props.store.schedulePreviewRefresh();
                    }}
                    class="w-full accent-rose-500"
                  />
                </div>

                <div>
                  <div class="flex justify-between">
                    <span class="text-slate-300 font-medium">Signal Gain Multiplier</span>
                    <span class="font-mono text-slate-200 font-semibold">{props.store.gain().toFixed(2)}x</span>
                  </div>
                  <input
                    type="range"
                    min="0.5"
                    max="2.5"
                    step="0.05"
                    value={props.store.gain()}
                    onInput={(e) => {
                      props.store.setGain(Number(e.currentTarget.value));
                      props.store.schedulePreviewRefresh();
                    }}
                    class="w-full accent-rose-500"
                  />
                </div>

                <div class="grid grid-cols-2 gap-3">
                  <div>
                    <div class="flex justify-between">
                      <span class="text-slate-300">Feathering</span>
                      <span class="font-mono text-slate-200">{props.store.feather()}px</span>
                    </div>
                    <input
                      type="range"
                      min="0"
                      max="32"
                      step="1"
                      value={props.store.feather()}
                      onInput={(e) => {
                        props.store.setFeather(Number(e.currentTarget.value));
                        props.store.schedulePreviewRefresh();
                      }}
                      class="w-full accent-rose-500"
                    />
                  </div>
                  <div>
                    <div class="flex justify-between">
                      <span class="text-slate-300">Edge Suppress</span>
                      <span class="font-mono text-cyan-400">{(props.store.suppressEdges() * 100).toFixed(0)}%</span>
                    </div>
                    <input
                      type="range"
                      min="0"
                      max="1"
                      step="0.05"
                      value={props.store.suppressEdges()}
                      onInput={(e) => {
                        props.store.setSuppressEdges(Number(e.currentTarget.value));
                        props.store.schedulePreviewRefresh();
                      }}
                      class="w-full accent-cyan-500"
                    />
                  </div>
                </div>

                <div class="p-2 rounded-lg bg-slate-950/60 border border-slate-800">
                  <CustomSwitch
                    checked={props.store.kneeLimiting()}
                    onChange={(v) => {
                      props.store.setKneeLimiting(v);
                      props.store.schedulePreviewRefresh();
                    }}
                    label="Highlight Knee Limiter (prevents white blowout)"
                  />
                </div>
              </div>
            </Match>

            <Match when={props.store.mode() === "demix"}>
              <div class="space-y-3">
                <div>
                  <div class="flex justify-between">
                    <span class="text-slate-300 font-medium">Signal Gain</span>
                    <span class="font-mono text-slate-200">{props.store.gain().toFixed(2)}x</span>
                  </div>
                  <input
                    type="range"
                    min="1.0"
                    max="4.0"
                    step="0.05"
                    value={props.store.gain()}
                    onInput={(e) => {
                      props.store.setGain(Number(e.currentTarget.value));
                      props.store.schedulePreviewRefresh();
                    }}
                    class="w-full accent-rose-500"
                  />
                </div>
                <div>
                  <div class="flex justify-between">
                    <span class="text-slate-300 font-medium">Stain Neutralization</span>
                    <span class="font-mono text-slate-200">{(props.store.desaturate() * 100).toFixed(0)}%</span>
                  </div>
                  <input
                    type="range"
                    min="0"
                    max="1"
                    step="0.05"
                    value={props.store.desaturate()}
                    onInput={(e) => {
                      props.store.setDesaturate(Number(e.currentTarget.value));
                      props.store.schedulePreviewRefresh();
                    }}
                    class="w-full accent-rose-500"
                  />
                </div>
              </div>
            </Match>

            <Match when={props.store.mode() === "inpaint"}>
              <div class="space-y-3">
                <div>
                  <div class="flex justify-between">
                    <span class="text-slate-300 font-medium">Inpaint Radius</span>
                    <span class="font-mono text-slate-200">{props.store.inpaintRadius()} px</span>
                  </div>
                  <input
                    type="range"
                    min="1"
                    max="15"
                    step="1"
                    value={props.store.inpaintRadius()}
                    onInput={(e) => {
                      props.store.setInpaintRadius(Number(e.currentTarget.value));
                      props.store.schedulePreviewRefresh();
                    }}
                    class="w-full accent-rose-500"
                  />
                </div>
              </div>
            </Match>
          </Switch>

          <div class="pt-2 border-t border-slate-800/80">
            <button
              type="button"
              onClick={() => props.store.startExport()}
              disabled={props.store.jobFsm.status() === "active" || !props.store.videoPath()}
              class="w-full h-9 rounded-xl bg-rose-600 hover:bg-rose-500 disabled:opacity-40 text-white text-xs font-semibold flex items-center justify-center gap-1.5 shadow-sm cursor-pointer"
            >
              <Show when={props.store.jobFsm.status() === "active"} fallback={<Wand2 class="w-3.5 h-3.5" />}>
                <RotateCw class="w-3.5 h-3.5 animate-spin" />
              </Show>
              <span>Export Restored Video</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
