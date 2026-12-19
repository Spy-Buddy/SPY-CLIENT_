import logo from "../assets/logo.svg";

export type PageId = "dashboard" | "versions" | "settings";
const items: { id: PageId; label: string; d: string }[] = [
  { id: "dashboard", label: "Dashboard", d: "M3 12l9-8 9 8M5 10v10h5v-6h4v6h5V10" },
  { id: "versions", label: "Versions", d: "M12 3l9 5-9 5-9-5 9-5zM3 13l9 5 9-5" },
  { id: "settings", label: "Settings", d: "M12 8a4 4 0 100 8 4 4 0 000-8zM4 12h2M18 12h2M12 4v2M12 18v2" },
];

export default function Sidebar({ page, onNavigate }: { page: PageId; onNavigate: (p: PageId) => void }) {
  return (
    <aside className="w-56 shrink-0 glass border-y-0 border-l-0 flex flex-col">
      <div className="flex items-center gap-3 px-5 py-6">
        <img src={logo} alt="" className="w-9 h-9" />
        <span className="font-display text-xl tracking-[0.25em] leading-none">SPY<br /><span className="text-spider">CLIENT</span></span>
      </div>
      <nav className="flex-1 px-3 space-y-1">
        {items.map((it) => (
          <button key={it.id} onClick={() => onNavigate(it.id)}
            className={`w-full flex items-center gap-3 px-3 py-2.5 text-sm tracking-wide border-l-2 transition-colors ${page === it.id ? "border-spider bg-spider/15 text-white" : "border-transparent text-white/60 hover:text-white hover:bg-white/5"}`}>
            <svg viewBox="0 0 24 24" className="w-5 h-5" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d={it.d} /></svg>
            {it.label}
          </button>
        ))}
      </nav>
      <p className="px-5 py-4 text-[10px] tracking-widest text-white/30">v0.1.0 · STAGE 3</p>
    </aside>
  );
}
