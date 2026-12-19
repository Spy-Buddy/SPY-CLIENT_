import { lazy, Suspense, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { useApp } from "./lib/store";
import Sidebar, { type PageId } from "./components/Sidebar";
import Loading from "./components/Loading";

// Lazy-loaded so startup only pays for the page you open.
const Dashboard = lazy(() => import("./dashboard/Dashboard"));
const Versions = lazy(() => import("./pages/Versions"));
const SettingsPage = lazy(() => import("./settings/SettingsPage"));

export default function App() {
  const { settings, error, toastMsg } = useApp();
  const [page, setPage] = useState<PageId>("dashboard");

  if (error) return <div className="h-full grid place-items-center web-bg"><div className="glass p-8 max-w-md text-center"><p className="font-display text-2xl text-spider mb-2">STARTUP ERROR</p><p className="text-sm text-white/70">{error}</p></div></div>;
  if (!settings) return <Loading />;

  const anim = settings.animations;
  return (
    <div className={`h-full flex web-bg relative ${settings.backgroundEffects && anim ? "web-pulse" : ""} ${anim ? "" : "no-anim"}`}>
      <Sidebar page={page} onNavigate={setPage} />
      <main className="flex-1 relative overflow-y-auto p-8">
        <Suspense fallback={<div className="text-white/40 text-sm">Loading…</div>}>
          <AnimatePresence mode="wait">
            <motion.div key={page} initial={anim ? { opacity: 0, y: 8 } : false} animate={{ opacity: 1, y: 0 }} exit={anim ? { opacity: 0 } : undefined} transition={{ duration: 0.15 }}>
              {page === "dashboard" && <Dashboard onNavigate={setPage} />}
              {page === "versions" && <Versions />}
              {page === "settings" && <SettingsPage />}
            </motion.div>
          </AnimatePresence>
        </Suspense>
      </main>
      {toastMsg && <div className="fixed bottom-6 right-6 glass px-4 py-3 text-sm max-w-sm z-50">{toastMsg}</div>}
    </div>
  );
}
