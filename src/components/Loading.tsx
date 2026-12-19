import logo from "../assets/logo.svg";

export default function Loading() {
  return (
    <div className="h-full grid place-items-center web-bg">
      <div className="flex flex-col items-center gap-4">
        <img src={logo} alt="" className="w-20 h-20" />
        <p className="font-display text-3xl tracking-[0.35em] text-white">SPY<span className="text-spider">CLIENT</span></p>
        <div className="w-48 h-[2px] bg-white/10 overflow-hidden"><div className="h-full w-1/3 bg-spider animate-[sweep_1.2s_ease-in-out_infinite]" style={{ position: "relative" }} /></div>
      </div>
    </div>
  );
}
