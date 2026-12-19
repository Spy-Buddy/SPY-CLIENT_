import { useCallback, useEffect, useMemo, useState } from "react";
import { api, type VersionList } from "../lib/api";
import { useApp } from "../lib/store";

const FILTERS = [["release", "Releases"], ["snapshot", "Snapshots"], ["old_beta", "Beta"], ["old_alpha", "Alpha"]] as const;

export default function Versions() {
  const { settings, update, toast, progress, install, installedTick } = useApp();
  const [data, setData] = useState<VersionList | null>(null);
  const [installed, setInstalled] = useState<string[]>([]);
  const [err, setErr] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [filter, setFilter] = useState<string>("release");
  const [q, setQ] = useState("");
  const [base, setBase] = useState("");
  const [kind, setKind] = useState("fabric");
  const [busy, setBusy] = useState(false);

  const load = useCallback(async (force = false) => {
    setLoading(true); setErr(null);
    try { setData(await api.fetchVersions(force)); setInstalled(await api.installedVersions()); }
    catch (e) { setErr((e as Error).message); }
    setLoading(false);
  }, []);
  useEffect(() => { load(); }, [load, installedTick]);

  const list = useMemo(() => (data?.manifest.versions ?? []).filter((v) => v.type === filter && v.id.toLowerCase().includes(q.toLowerCase())).slice(0, 200), [data, filter, q]);

  const releases = useMemo(() => (data?.manifest.versions ?? []).filter((v) => v.type === "release").slice(0, 40), [data]);
  const known = useMemo(() => new Set((data?.manifest.versions ?? []).map((v) => v.id)), [data]);
  const profiles = installed.filter((id) => !known.has(id));
  const baseId = base || settings!.selectedVersion?.match(/^1\.\d+(\.\d+)?$/)?.[0] || releases[0]?.id || "";

  const installLoader = async () => {
    setBusy(true);
    try { const id = await api.installLoader(kind, baseId); await update({ selectedVersion: id }); toast(`${id} installed and selected.`); await load(); }
    catch (e) { toast((e as Error).message); }
    setBusy(false);
  };

  return (
    <div className="max-w-5xl mx-auto">
      <div className="flex items-end justify-between mb-5">
        <div>
          <h1 className="font-display text-4xl tracking-wide">VERSIONS</h1>
          <p className="text-xs text-white/40">
            {data ? `Official Mojang manifest · loaded from ${data.source.replace("-", " ")} · latest release ${data.manifest.latest.release}` : "Fetching official manifest…"}
          </p>
        </div>
        <button className="btn" onClick={() => load(true)} disabled={loading}>{loading ? "Refreshing…" : "Refresh"}</button>
      </div>

      {err && <div className="glass p-4 mb-4 text-sm"><span className="text-spider font-semibold">Could not load versions.</span> {err}</div>}
      {data?.source === "stale-cache" && <div className="glass p-3 mb-4 text-xs text-white/70">You appear to be offline. Showing the last cached manifest.</div>}

      <div className="glass p-4 mb-5">
        <p className="label">Mod loader</p>
        <div className="flex gap-2 items-center flex-wrap">
          <select className="field !w-40" value={baseId} onChange={(e) => setBase(e.target.value)}>{releases.map((v) => <option key={v.id} value={v.id}>{v.id}</option>)}</select>
          <select className="field !w-36" value={kind} onChange={(e) => setKind(e.target.value)}>
            <option value="fabric">Fabric</option><option value="quilt">Quilt</option><option value="forge">Forge</option><option value="neoforge">NeoForge</option>
          </select>
          <button className="btn btn-solid" disabled={busy || !!progress || !baseId} onClick={installLoader}>{busy ? (progress ? `${progress.stage} ${progress.total ? Math.round((progress.done / progress.total) * 100) : 0}%` : "Working…") : "Install loader"}</button>
          <span className="text-[11px] text-white/40">Installs Minecraft first if needed. Forge/NeoForge run their official installer and can take a few minutes.</span>
        </div>
        {profiles.length > 0 && <div className="mt-3 flex flex-wrap gap-2">
          {profiles.map((id) => (
            <span key={id} className={`glass px-3 py-1 text-xs flex items-center gap-2 ${settings!.selectedVersion === id ? "!border-spider" : ""}`}>
              {id}
              <button className="text-spider" onClick={() => update({ selectedVersion: id })}>{settings!.selectedVersion === id ? "default" : "use"}</button>
              <button className="text-white/40 hover:text-white" onClick={async () => { try { await api.deleteVersion(id); await load(); } catch (e) { toast((e as Error).message); } }}>delete</button>
            </span>
          ))}
        </div>}
      </div>

      <div className="flex gap-2 mb-4">
        {FILTERS.map(([id, label]) => (
          <button key={id} onClick={() => setFilter(id)} className={`btn ${filter === id ? "btn-solid" : ""}`}>{label}</button>
        ))}
        <input className="field ml-auto max-w-[220px]" placeholder="Search e.g. 1.21" value={q} onChange={(e) => setQ(e.target.value)} />
      </div>

      <div className="grid grid-cols-2 gap-3">
        {list.map((v) => {
          const isDefault = settings!.selectedVersion === v.id;
          const isInst = installed.includes(v.id);
          return (
            <div key={v.id} className={`glass p-4 flex items-center gap-3 ${isDefault ? "!border-spider" : ""}`}>
              <div className="flex-1">
                <p className="font-display text-2xl leading-none">{v.id}</p>
                <p className="text-[11px] text-white/40 mt-1">{new Date(v.releaseTime).toLocaleDateString()} · {isInst ? "installed" : "not installed"}</p>
              </div>
              {isInst
                ? <button className="btn" onClick={async () => { try { await api.deleteVersion(v.id); toast(`${v.id} removed. Worlds and mods were kept.`); await load(); } catch (e) { toast((e as Error).message); } }}>Delete</button>
                : <button className="btn" disabled={!!progress} onClick={() => install(v.id)}>{progress?.version === v.id ? `${progress.stage} ${progress.total ? Math.round((progress.done / progress.total) * 100) : 0}%` : "Install"}</button>}
              <button className={`btn ${isDefault ? "btn-solid" : ""}`} onClick={() => update({ selectedVersion: v.id })}>{isDefault ? "Default" : "Set default"}</button>
            </div>
          );
        })}
      </div>
      {!loading && !err && list.length === 0 && <p className="text-white/40 text-sm mt-6">No versions match.</p>}
    </div>
  );
}
