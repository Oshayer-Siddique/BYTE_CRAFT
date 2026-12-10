"use client";

import { invoke, isTauri } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

export default function Home() {
  const [status, setStatus] = useState("Connecting to ByteCraft…");

  useEffect(() => {
    let active = true;
    const connection = isTauri()
      ? invoke<string>("app_version").then(
          (version) => `Desktop version ${version}`,
          () => "Could not connect to the desktop engine.",
        )
      : Promise.resolve("Browser preview. Open the desktop app to connect to the engine.");

    void connection.then((message) => {
      if (active) setStatus(message);
    });

    return () => {
      active = false;
    };
  }, []);

  return (
    <main className="mx-auto flex min-h-screen max-w-4xl flex-col justify-center px-6 py-16">
      <div className="w-full border-t border-emerald-300/40 pt-10">
        <h1 className="text-6xl font-semibold tracking-tight sm:text-8xl">ByteCraft</h1>
        <p className="mt-5 text-xl text-slate-300">Local file tools for Windows and Linux.</p>
        <p role="status" className="mt-10 text-sm text-emerald-200">{status}</p>
      </div>
    </main>
  );
}
