import { invoke } from "@tauri-apps/api/core";

export interface Settings {
  selectedVersion: string | null;
  playerName: string;
  javaPath: string;
  ramMb: number;
  jvmArgs: string;
  gameDir: string;
  language: string;
  animations: boolean;
  backgroundEffects: boolean;
  onLaunch: "keep" | "minimize" | "close";
  perfProfile: "fps" | "balanced" | "lowmem" | "custom";
  highPriority: boolean;
  msClientId: string;
}
export interface Account { name: string; uuid: string }
export interface DeviceCode { userCode: string; verificationUri: string; deviceCode: string; interval: number; expiresIn: number }
export interface Preview { javaPath: string; javaMajor: number; flags: string[]; blocked: string[] }
export interface Progress { version: string; stage: string; done: number; total: number }
export interface VersionEntry { id: string; type: "release" | "snapshot" | "old_beta" | "old_alpha"; url: string; releaseTime: string }
export interface VersionList { manifest: { latest: { release: string; snapshot: string }; versions: VersionEntry[] }; source: "network" | "cache" | "stale-cache" }
export interface SystemInfo { totalRamMb: number; os: string; cpuThreads: number; javaFound: boolean }

export const inTauri = () => "__TAURI_INTERNALS__" in window;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri()) throw new Error("SPY CLIENT must run inside the desktop app (npm run tauri dev).");
  try { return await invoke<T>(cmd, args); } catch (e) { throw new Error(String(e)); }
}

export const api = {
  getSettings: () => call<Settings>("get_settings"),
  saveSettings: (settings: Settings) => call<Settings>("save_settings", { settings }),
  fetchVersions: (force = false) => call<VersionList>("fetch_versions", { force }),
  installedVersions: () => call<string[]>("installed_versions"),
  systemInfo: () => call<SystemInfo>("system_info"),
  openGameDir: () => call<void>("open_game_dir"),
  countMods: (versionId: string) => call<number>("count_mods", { versionId }),
  installVersion: (versionId: string) => call<void>("install_version", { versionId }),
  deleteVersion: (versionId: string) => call<void>("delete_version", { versionId }),
  previewLaunch: (versionId: string) => call<Preview>("preview_launch", { versionId }),
  recommendedRam: (profile: string) => call<number>("recommended_ram", { profile }),
  applyFpsPreset: (versionId: string, preset: string) => call<string[]>("apply_fps_preset", { versionId, preset }),
  setGpuPreference: (versionId: string, high: boolean) => call<string>("set_gpu_preference", { versionId, high }),
  msLoginStart: () => call<DeviceCode>("ms_login_start"),
  msLoginFinish: (d: DeviceCode) => call<Account>("ms_login_finish", { deviceCode: d.deviceCode, interval: d.interval, expiresIn: d.expiresIn }),
  msLoginCancel: () => call<void>("ms_login_cancel"),
  getAccount: () => call<Account | null>("get_account"),
  msLogout: () => call<void>("ms_logout"),
  openUrl: (url: string) => call<void>("open_url", { url }),
  listLoaderVersions: (kind: string, mc: string) => call<string[]>("list_loader_versions", { kind, mc }),
  installLoader: (kind: string, mc: string, version?: string) => call<string>("install_loader_cmd", { kind, mc, version: version ?? null }),
  launchGame: (versionId: string) => call<void>("launch_game", { versionId }),
};
