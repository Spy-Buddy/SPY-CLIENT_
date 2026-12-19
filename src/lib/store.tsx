import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, inTauri, type Account, type Progress, type Settings } from "./api";

interface Ctx {
  settings: Settings | null;
  error: string | null;
  update: (patch: Partial<Settings>) => Promise<void>;
  toast: (msg: string) => void;
  toastMsg: string | null;
  progress: Progress | null;
  running: boolean;
  setRunning: (r: boolean) => void;
  install: (id: string) => Promise<boolean>;
  installedTick: number;
  account: Account | null;
  setAccount: (a: Account | null) => void;
  bump: () => void;
}
const C = createContext<Ctx>(null!);
export const useApp = () => useContext(C);

export function AppProvider({ children }: { children: ReactNode }) {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [toastMsg, setToast] = useState<string | null>(null);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [running, setRunning] = useState(false);
  const [installedTick, setTick] = useState(0);
  const [account, setAccount] = useState<Account | null>(null);
  const bump = useCallback(() => setTick((t) => t + 1), []);

  useEffect(() => { api.getSettings().then(setSettings).catch((e) => setError(e.message)); api.getAccount().then(setAccount).catch(() => {}); }, []);

  const toast = useCallback((m: string) => { setToast(m); setTimeout(() => setToast(null), 3500); }, []);
  useEffect(() => {
    if (!inTauri()) return;
    const subs = [
      listen<Progress>("install-progress", (e) => setProgress(e.payload.stage === "done" ? null : e.payload)),
      listen<{ code: number | null; logPath: string }>("game-exited", (e) => { setRunning(false); if (e.payload.code) toast(`Minecraft exited with code ${e.payload.code}. Log: ${e.payload.logPath}`); }),
    ];
    return () => { subs.forEach((p) => p.then((f) => f())); };
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const update = useCallback(async (patch: Partial<Settings>) => {
    if (!settings) return;
    try { setSettings(await api.saveSettings({ ...settings, ...patch })); }
    catch (e) { toast((e as Error).message); }
  }, [settings, toast]);

  const install = useCallback(async (id: string) => {
    try { await api.installVersion(id); setTick((t) => t + 1); toast(`${id} installed.`); return true; }
    catch (e) { setProgress(null); toast((e as Error).message); return false; }
  }, [toast]);

  const value = useMemo(() => ({ settings, error, update, toast, toastMsg, progress, running, setRunning, install, installedTick, account, setAccount, bump }), [settings, error, update, toast, toastMsg, progress, running, install, installedTick, account, bump]);
  return <C.Provider value={value}>{children}</C.Provider>;
}
