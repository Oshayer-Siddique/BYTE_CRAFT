import { defineConfig, globalIgnores } from "eslint/config";
import coreWebVitals from "eslint-config-next/core-web-vitals";
import typescript from "eslint-config-next/typescript";

export default defineConfig([
  ...coreWebVitals,
  ...typescript,
  { settings: { next: { rootDir: "frontend/" } } },
  globalIgnores(["frontend/.next/**", "frontend/out/**", "frontend/next-env.d.ts", "frontend/public/pdf-preview/**", "frontend/public/document-renderer/**"]),
]);
