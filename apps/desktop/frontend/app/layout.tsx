import type { Metadata } from "next";
import type { ReactNode } from "react";
import "./globals.css";

export const metadata: Metadata = {
  title: "ByteCraft",
  description: "Local file tools for Windows and Linux",
};

export default function RootLayout({ children }: Readonly<{ children: ReactNode }>) {
  return (
    <html lang="en" suppressHydrationWarning>
      <head><script dangerouslySetInnerHTML={{ __html: `(() => {
        let setting;
        try { setting = localStorage.getItem("bytecraft.appearance.v1"); } catch {}
        const root = document.documentElement;
        root.dataset.appearance = setting === "light" || setting === "dark" ? setting : "system";
        root.dataset.theme = root.dataset.appearance === "system" ? (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light") : setting;
      })();` }} /></head>
      <body>{children}</body>
    </html>
  );
}
