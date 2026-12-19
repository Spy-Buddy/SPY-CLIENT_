import { useEffect, useState, type ReactNode } from "react";
import { api, type Preview, type Settings, type SystemInfo } from "../lib/api";
import { useApp } from "../lib/store";

const TABS = ["General", "Account", "Minecraft", "Performance"] as const;

export default function SettingsPage() {
  const { settings, update, toast, account, setAccount } = useApp();
  const [profiles, setProfiles] = useState<{id:string;name:string;skin?:string;cape?:string}[]>(() => { try { return JSON.parse(localStorage.getItem("spy-offline-profiles") || "[]"); } catch { return []; } });
  const [newName, setNewName] = useState("");
  const [tab, setTab] = useState<(typeof TABS)[number]>("General");
  const [draft, setDraft] = useState<Settings>(settings!);
  const [sys, setSys] = useState<SystemInfo | null>(null);
  const [prev, setPrev] = useState<Preview | null>(null);
  const [applied, setApplied] = useState<string[]>([]);
  const ver = settings!.selectedVersion;
  useEffect(() => { api.systemInfo().then(setSys).catch(() => {}); }, []);

  const set = (p: Partial<Settings>) => setDraft((d) => ({ ...d, ...p }));
  const dirty = JSON.stringify(draft) !== JSON.stringify(settings);
  const save = async () => { await update(draft); toast("Settings saved."); };
  const maxRam = Math.max(2048, Math.floor(((sys?.totalRamMb ?? 8192) * 0.75) / 512) * 512);

  return (
    <div className="max-w-3xl mx-auto">
      <h1 className="font-display text-4xl tracking-wide mb-5">SETTINGS</h1>
      <div className="flex gap-2 mb-5">{TABS.map((t) => <button key={t} className={`btn ${tab === t ? "btn-solid" : ""}`} onClick={() => setTab(t)}>{t}</button>)}</div>

      <div className="glass p-6 space-y-5">
        {tab === "General" && <>
          <Row label="Fallback player name (used until you select a saved ID)"><input className="field" value={draft.playerName} maxLength={16} onChange={(e) => set({ playerName: e.target.value })} /></Row>
          <Row label="When the game launches">
            <select className="field" value={draft.onLaunch} onChange={(e) => set({ onLaunch: e.target.value as Settings["onLaunch"] })}>
              <option value="keep">Keep launcher open</option><option value="minimize">Minimize launcher</option><option value="close">Close launcher</option>
            </select>
          </Row>
          <Row label="Language"><select className="field" value={draft.language} onChange={(e) => set({ language: e.target.value })}><option value="en">English</option></select></Row>
        </>}

        {tab === "Account" && <div className="space-y-5">
          <div className="flex items-center justify-between gap-4"><div><p className="label">OFFLINE IDENTITY MANAGER</p><h2 className="font-display text-2xl">YOUR PLAYER PROFILES</h2><p className="text-xs text-white/45 mt-1">Profiles are saved on this device. No Microsoft login.</p></div><span className="text-xs text-spider border border-spider/40 px-3 py-1">OFFLINE MODE</span></div>
          <div className="flex gap-2"><input className="field" placeholder="New player name (3–16 characters)" maxLength={16} value={newName} onChange={e=>setNewName(e.target.value.replace(/[^a-zA-Z0-9_]/g,""))}/><button className="btn btn-solid whitespace-nowrap" onClick={()=>{const name=newName.trim();if(name.length<3){toast("Name must be at least 3 characters.");return;}if(profiles.some(p=>p.name.toLowerCase()===name.toLowerCase())){toast("That profile already exists.");return;}const next=[...profiles,{id:crypto.randomUUID(),name}];setProfiles(next);localStorage.setItem("spy-offline-profiles",JSON.stringify(next));setNewName("");toast("Offline profile created.");}}>ADD ID</button></div>
          <div className="space-y-2">{profiles.length===0&&<div className="border border-dashed border-white/15 p-6 text-center text-sm text-white/45">No saved IDs yet. Add your first offline profile above.</div>}{profiles.map(p=><div key={p.id} className={`flex items-center gap-3 p-3 border ${settings!.playerName===p.name?"border-spider/70 bg-spider/10":"border-white/10 bg-black/20"}`}>
            <div className="w-12 h-12 bg-black/50 border border-white/10 grid place-items-center overflow-hidden">{p.skin?<img src={p.skin} className="w-full h-full object-cover"/>:<span className="text-xl">🕷️</span>}</div><div className="flex-1 min-w-0"><p className="font-display text-xl">{p.name}</p><p className="text-[10px] tracking-widest text-white/40">{settings!.playerName===p.name?"CURRENT PLAYER":"OFFLINE PROFILE"}</p></div>
            <button className="btn" onClick={async()=>{await update({playerName:p.name});setAccount({name:p.name,uuid:p.id});toast(`${p.name} selected.`);}}>SELECT</button>
            <button className="btn" onClick={()=>{if(!confirm(`Delete ${p.name}?`))return;const next=profiles.filter(x=>x.id!==p.id);setProfiles(next);localStorage.setItem("spy-offline-profiles",JSON.stringify(next));if(settings!.playerName===p.name){setAccount(null);if(next[0])update({playerName:next[0].name});}toast("Profile deleted.");}}>DELETE</button>
          </div>)}</div>
          <div className="border-t border-white/10 pt-4 space-y-3"><p className="label">COSMETICS · CURRENTLY LOCAL</p><p className="text-xs text-white/50">Choose a profile above to set its skin and cape. Shared cosmetics require the SPY cosmetics server and a compatible in-game mod; online syncing is not active in this build.</p>
            <div className="grid grid-cols-2 gap-3"><label className="btn text-center cursor-pointer">UPLOAD SKIN PNG<input type="file" accept="image/png" className="hidden" onChange={e=>{const input=e.currentTarget;const file=input.files?.[0];if(!file)return;if(file.size>2_000_000){toast("Image must be under 2 MB.");return;}const reader=new FileReader();reader.onload=()=>{const selected=profiles.find(x=>x.name===settings!.playerName);if(!selected){toast("Create and select a profile first.");return;}const next=profiles.map(x=>x.id===selected.id?{...x,skin:String(reader.result)}:x);setProfiles(next);localStorage.setItem("spy-offline-profiles",JSON.stringify(next));toast("Skin saved to this profile.");};reader.readAsDataURL(file);input.value="";}}/></label><label className="btn text-center cursor-pointer">UPLOAD CAPE PNG<input type="file" accept="image/png" className="hidden" onChange={e=>{const input=e.currentTarget;const file=input.files?.[0];if(!file)return;if(file.size>2_000_000){toast("Image must be under 2 MB.");return;}const reader=new FileReader();reader.onload=()=>{const selected=profiles.find(x=>x.name===settings!.playerName);if(!selected){toast("Create and select a profile first.");return;}const next=profiles.map(x=>x.id===selected.id?{...x,cape:String(reader.result)}:x);setProfiles(next);localStorage.setItem("spy-offline-profiles",JSON.stringify(next));toast("Cape saved to this profile.");};reader.readAsDataURL(file);input.value="";}}/></label></div>
          </div>
        </div>}

        {tab === "Minecraft" && <>
          <Row label={`RAM allocation: ${draft.ramMb} MB (max shown is 75% of this PC)`}>
            <input type="range" className="w-full accent-[#E62429]" min={1024} max={maxRam} step={512} value={Math.min(draft.ramMb, maxRam)} onChange={(e) => set({ ramMb: Number(e.target.value) })} />
          </Row>
          <Row label="Java executable (empty = auto-detect)"><input className="field" placeholder="C:\Program Files\Java\jdk-21\bin\javaw.exe" value={draft.javaPath} onChange={(e) => set({ javaPath: e.target.value })} /></Row>
          <Row label="Extra JVM arguments (added after the performance profile; -cp and -javaagent are blocked)"><textarea className="field font-mono h-24" value={draft.jvmArgs} onChange={(e) => set({ jvmArgs: e.target.value })} /></Row>
          <Row label="Game directory (empty = default)">
            <div className="flex gap-2"><input className="field" value={draft.gameDir} onChange={(e) => set({ gameDir: e.target.value })} /><button className="btn" onClick={() => api.openGameDir().catch((e) => toast(e.message))}>Open</button></div>
          </Row>
        </>}

        {tab === "Performance" && <>
          <Row label="JVM performance profile">
            <select className="field" value={draft.perfProfile} onChange={(e) => set({ perfProfile: e.target.value as Settings["perfProfile"] })}>
              <option value="fps">Max FPS (G1, 50 ms pause goal, fixed heap)</option>
              <option value="balanced">Balanced</option>
              <option value="lowmem">Low memory</option>
              <option value="custom">Custom (only RAM + my extra arguments)</option>
            </select>
          </Row>
          <div className="flex items-center gap-3">
            <span className="text-sm text-white/70">RAM: {draft.ramMb} MB</span>
            <button className="btn" onClick={async () => { try { set({ ramMb: await api.recommendedRam(draft.perfProfile) }); } catch (e) { toast((e as Error).message); } }}>Use recommended for this PC</button>
          </div>
          <Toggle label="Run Minecraft at above-normal CPU priority (Windows)" value={draft.highPriority} onChange={(v) => set({ highPriority: v })} />
          <Toggle label="UI animations" value={draft.animations} onChange={(v) => set({ animations: v })} />
          <Toggle label="Animated background effect" value={draft.backgroundEffects} onChange={(v) => set({ backgroundEffects: v })} />

          <div className="border-t border-white/10 pt-4 space-y-3">
            <p className="label">Tools for {ver ?? "the selected version (pick one first)"}</p>
            <div className="flex flex-wrap gap-2">
              <button className="btn" disabled={!ver} onClick={async () => { try { setPrev(await api.previewLaunch(ver!)); } catch (e) { toast((e as Error).message); } }}>Preview exact launch flags</button>
              <button className="btn" disabled={!ver} onClick={async () => { try { setApplied(await api.applyFpsPreset(ver!, "fps")); toast("FPS options written. Your original options.txt was backed up."); } catch (e) { toast((e as Error).message); } }}>Apply FPS options.txt preset</button>
              {sys?.os === "windows" && <>
                <button className="btn" disabled={!ver} onClick={async () => { try { await api.setGpuPreference(ver!, true); toast("Java set to the high-performance GPU."); } catch (e) { toast((e as Error).message); } }}>Prefer high-performance GPU</button>
                <button className="btn" disabled={!ver} onClick={async () => { try { await api.setGpuPreference(ver!, false); toast("GPU preference reset."); } catch (e) { toast((e as Error).message); } }}>Reset GPU preference</button>
              </>}
            </div>
            {prev && <div className="text-xs font-mono bg-black/60 border border-white/10 p-3 break-all">
              <p className="text-white/50 mb-1">Java {prev.javaMajor}: {prev.javaPath}</p>
              <p>{prev.flags.join(" ")}</p>
              {prev.blocked.length > 0 && <p className="text-spider mt-1">Blocked for safety: {prev.blocked.join(" ")}</p>}
            </div>}
            {applied.length > 0 && <p className="text-xs font-mono text-white/60">{applied.join("  ")}</p>}
            <p className="text-xs text-white/40">These settings follow known JVM and Minecraft behaviour but are not benchmarked on your PC yet. Stage 4's in-game FPS readout will let us measure each change.</p>
          </div>
        </>}

        <div className="pt-2 flex gap-3">
          <button className="btn btn-solid" disabled={!dirty} onClick={save}>Save</button>
          <button className="btn" disabled={!dirty} onClick={() => setDraft(settings!)}>Discard</button>
        </div>
      </div>
    </div>
  );
}

const Row = ({ label, children }: { label: string; children: ReactNode }) => <div><span className="label">{label}</span>{children}</div>;
const Toggle = ({ label, value, onChange }: { label: string; value: boolean; onChange: (v: boolean) => void }) => (
  <label className="flex items-center justify-between cursor-pointer"><span className="text-sm">{label}</span>
    <input type="checkbox" className="w-5 h-5 accent-[#E62429]" checked={value} onChange={(e) => onChange(e.target.checked)} /></label>
);
