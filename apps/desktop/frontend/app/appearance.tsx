"use client";

import { useEffect, useState } from "react";

type Appearance = "system" | "light" | "dark";
const storageKey = "bytecraft.appearance.v1";

export default function AppearanceControl() {
  const [preference, setPreference] = useState<Appearance>("system");
  useEffect(() => {
    const stored = document.documentElement.dataset.appearance;
    void Promise.resolve().then(() => setPreference(stored === "dark" || stored === "light" ? stored : "system"));
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    function sync() {
      const root = document.documentElement;
      if (root.dataset.appearance === "system" || !root.dataset.appearance) root.dataset.theme = media.matches ? "dark" : "light";
    }
    media.addEventListener("change", sync);
    sync();
    return () => media.removeEventListener("change", sync);
  }, []);

  function change(next: Appearance) {
    setPreference(next);
    const root = document.documentElement;
    root.dataset.appearance = next;
    root.dataset.theme = next === "system" ? (window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light") : next;
    try { localStorage.setItem(storageKey, next); } catch { /* The selection still applies to this window. */ }
  }

  return <label className="rail-foot appearance-control">Appearance<select value={preference} onChange={(event) => change(event.target.value as Appearance)}>
    <option value="system">System</option><option value="light">Light</option><option value="dark">Dark</option>
  </select></label>;
}
