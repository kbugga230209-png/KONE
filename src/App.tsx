import { useState } from "react";
import Gaming from "./pages/Gaming";
import Input from "./pages/Input";
import Lab from "./pages/Lab";
import Network from "./pages/Network";
import Optimizations from "./pages/Optimizations";
import Overview from "./pages/Overview";
import Processes from "./pages/Processes";
import Restore from "./pages/Restore";
import Settings from "./pages/Settings";
import { Actions } from "./ui";

export const PAGES = [
  "Overview",
  "Optimizations",
  "Gaming",
  "Network",
  "Input",
  "Processes",
  "Performance Lab",
  "Restore Center",
  "Settings",
];

export default function App() {
  const [page, setPage] = useState("Overview");
  return (
    <Actions>
      <div className="flex h-screen">
        <nav className="w-52 shrink-0 border-r border-line p-3 flex flex-col gap-1">
          <div className="font-display text-2xl px-3 py-2 mb-3 tracking-[0.2em]">
            K<span className="text-lime">O</span>NE
          </div>
          {PAGES.map((p) => (
            <button
              key={p}
              aria-current={p === page ? "page" : undefined}
              onClick={() => setPage(p)}
              className={`text-left rounded px-3 py-2 border-l-2 transition-colors ${p === page ? "border-lime bg-panel" : "border-transparent text-mute hover:text-text"}`}
            >
              {p}
            </button>
          ))}
        </nav>
        <main className="grow overflow-auto p-6 pb-24">
          <h1 className="text-2xl mb-4">{page}</h1>
          {page === "Overview" && <Overview go={setPage} />}
          {page === "Optimizations" && <Optimizations />}
          {page === "Gaming" && <Gaming />}
          {page === "Network" && <Network />}
          {page === "Input" && <Input />}
          {page === "Processes" && <Processes />}
          {page === "Performance Lab" && <Lab />}
          {page === "Restore Center" && <Restore />}
          {page === "Settings" && <Settings />}
        </main>
      </div>
    </Actions>
  );
}
