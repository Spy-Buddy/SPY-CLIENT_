import { useEffect, useRef, useState, type CSSProperties } from "react";
import { motion, type Variants } from "framer-motion";
import { api, type SystemInfo } from "../lib/api";
import { useApp } from "../lib/store";
import type { PageId } from "../components/Sidebar";
import logo from "../assets/logo.svg";

/** Counts up once. Skipped entirely when animations are off. */
function useCountUp(target: number, on: boolean) {
  const [v, setV] = useState(on ? 0 : target);
  const raf = useRef(0);
  useEffect(() => {
    if (!on) { setV(target); return; }
    const start = performance.now(), from = 0, dur = 700;
    const tick = (t: number) => {
      const p = Math.min(1, (t - start) / dur);
      setV(Math.round(from + (target - from) * (1 - Math.pow(1 - p, 3))));
      if (p < 1) raf.current = requestAnimationFrame(tick);
    };
    raf.current = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf.current);
  }, [target, on]);
  return v;
}

const container: Variants = { hidden: {}, show: { transition: { staggerChildren: 0.07, delayChildren: 0.05 } } };
const item: Variants = { hidden: { opacity: 0, y: 14 }, show: { opacity: 1, y: 0, transition: { duration: 0.35, ease: "easeOut" } } };

function WebRing({ effects }: { effects: boolean }) {
  // Spokes and rings draw themselves in once (CSS stroke animation); the figure then rotates slowly.
  const spokes = Array.from({ length: 12 }, (_, i) => (i * Math.PI) / 6);
  const style = (len: number, delay: number, dur: number) => ({ "--len": len, "--d": `${delay}s`, "--t": `${dur}s` }) as CSSProperties;
  return (
    <svg viewBox="-100 -100 200 200" className={`absolute -left-16 -top-16 w-[340px] h-[340px] opacity-40 pointer-events-none ${effects ? "spin-slow" : ""}`} fill="none" stroke="#E62429" strokeWidth="0.6">
      {spokes.map((a, i) => (
        <line key={i} className="draw" style={style(96, i * 0.04, 0.9)} x1="0" y1="0" x2={Math.cos(a) * 96} y2={Math.sin(a) * 96} />
      ))}
      {[24, 48, 72, 96].map((r, i) => (
        <circle key={r} className="draw" style={style(2 * Math.PI * r, 0.3 + i * 0.12, 1.1)} r={r} />
      ))}
    </svg>
  );
}

export default function Dashboard({ onNavigate }: { onNavigate: (p: PageId) => void }) {
  const { settings, toast, progress, running, setRunning, install, installedTick, account } = useApp();
  const [installed, setInstalled] = useState<string[]>([]);
  const [mods, setMods] = useState(0);
  const [sys, setSys] = useState<SystemInfo | null>(null);
  const sel = settings!.selectedVersion;
  const anim = settings!.animations;
  const effects = anim && settings!.backgroundEffects;
  const isInstalled = !!sel && installed.includes(sel);
  const pct = progress?.total ? Math.round((progress.done / progress.total) * 100) : 0;

  useEffect(() => { api.installedVersions().then(setInstalled).catch(() => {}); api.systemInfo().then(setSys).catch(() => {}); }, [installedTick]);
  useEffect(() => { if (sel) api.countMods(sel).then(setMods).catch(() => setMods(0)); else setMods(0); }, [sel]);

  const nMods = useCountUp(mods, anim), nInst = useCountUp(installed.length, anim);

  const play = async () => {
    if (!sel) return onNavigate("versions");
    if (!isInstalled) { await install(sel); return; }
    try { await api.launchGame(sel); setRunning(true); } catch (e) { toast((e as Error).message); }
  };

  const label = running ? "RUNNING" : progress ? `${pct}%` : isInstalled ? "PLAY" : sel ? "INSTALL" : "SELECT";
  const hover = anim ? { y: -3 } : undefined;

  return (
    <motion.div className="max-w-5xl mx-auto space-y-6" variants={container} initial={anim ? "hidden" : false} animate="show">
      <motion.section variants={item} className={`glass hud-corner relative overflow-hidden p-8 flex items-center gap-8 ${effects ? "scan" : ""}`}>
        <WebRing effects={effects} />
        <motion.img src={logo} alt="SPY CLIENT" className="w-28 h-28 relative" initial={anim ? { scale: 0.6, rotate: -12, opacity: 0 } : false} animate={{ scale: 1, rotate: 0, opacity: 1 }} transition={{ type: "spring", stiffness: 140, damping: 14, delay: 0.15 }} />
        <div className="flex-1 relative">
          <p className="label">Selected version</p>
          <motion.p key={sel ?? "none"} className="font-display text-5xl tracking-wide" initial={anim ? { opacity: 0, x: -10 } : false} animate={{ opacity: 1, x: 0 }}>{sel ?? "None selected"}</motion.p>
          <p className="text-sm text-white/50 mt-1">{progress ? `Installing: ${progress.stage}…` : sel ? (isInstalled ? "Installed and ready" : "Not installed yet") : "Pick a version in the Versions tab"}</p>
          {progress && <div className="mt-3 h-[3px] w-64 bg-white/10 overflow-hidden"><motion.div className="h-full bg-spider origin-left" animate={{ scaleX: pct / 100 }} transition={{ duration: 0.25 }} style={{ width: "100%" }} /></div>}
        </div>
        <div className="relative">
          {anim && !running && <div className="glow-ring absolute -inset-2 bg-spider/40 blur-xl" />}
          <motion.button onClick={play} disabled={running || !!progress} whileHover={anim ? { scale: 1.04 } : undefined} whileTap={anim ? { scale: 0.96 } : undefined}
            className="play relative bg-spider hover:bg-spider-glow transition-colors font-display text-3xl tracking-[0.3em] px-14 py-4 disabled:opacity-70">{label}</motion.button>
        </div>
      </motion.section>

      <motion.section variants={container} className="grid grid-cols-4 gap-4">
        <motion.div variants={item} whileHover={hover}><Stat label="Player" value={account?.name ?? settings!.playerName} sub={account ? "Offline profile" : "Saved offline player profile"} /></motion.div>
        <motion.div variants={item} whileHover={hover}><Stat label="Installed mods" value={String(nMods)} sub={sel ? `for ${sel}` : "no version selected"} /></motion.div>
        <motion.div variants={item} whileHover={hover}><Stat label="Installed versions" value={String(nInst)} sub="on this PC" /></motion.div>
        <motion.div variants={item} whileHover={hover}><Stat label="FPS" value="—" sub="needs in-game mod" /></motion.div>
      </motion.section>

      <motion.section variants={container} className="grid grid-cols-3 gap-4">
        <motion.div variants={item} className="glass p-5 col-span-2">
          <p className="label">Recently played</p>
          <p className="text-sm text-white/50">Nothing yet.</p>
        </motion.div>
        <motion.div variants={item} className="glass p-5">
          <p className="label">This PC</p>
          {sys ? (
            <ul className="text-sm space-y-1 text-white/80">
              <li>RAM: {(sys.totalRamMb / 1024).toFixed(1)} GB</li>
              <li>CPU threads: {sys.cpuThreads}</li>
              <li>Java: <span className={sys.javaFound ? "text-green-400" : "text-spider"}>{sys.javaFound ? "found" : "not found"}</span></li>
              <li>Allocated to game: {settings!.ramMb} MB</li>
            </ul>
          ) : <p className="text-sm text-white/40">Reading…</p>}
        </motion.div>
      </motion.section>
    </motion.div>
  );
}

function Stat({ label, value, sub }: { label: string; value: string; sub: string }) {
  return (
    <div className="glass p-4 h-full">
      <p className="label">{label}</p>
      <p className="font-display text-3xl truncate">{value}</p>
      <p className="text-[11px] text-white/40 mt-1">{sub}</p>
    </div>
  );
}
