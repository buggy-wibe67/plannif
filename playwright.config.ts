// Tests automatisés de l'interface (navigateur) contre le serveur de développement
// `edt-devserver`, avec une base SQLite **temporaire et distincte** : les données
// utilisateur (dossier de l'application de bureau, `data/`) ne sont jamais utilisées.
//
//   npm run test:e2e
//
// Navigateur : Chromium de Playwright (`npx playwright install chromium`) ou Google Chrome
// installé avec EDT_E2E_CHANNEL=chrome, ou un Chromium du système avec
// EDT_E2E_EXECUTABLE=/usr/bin/chromium (Debian).
//
// Le serveur est lancé par `cargo run` : il utilise la chaîne Rust du dossier (surcharge
// rustup) ou celle de RUSTUP_TOOLCHAIN, transmise au sous-processus.

import { defineConfig } from "@playwright/test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const port = Number(process.env.EDT_E2E_PORT ?? 1431);
const dataDir = process.env.EDT_E2E_DATA_DIR ?? fs.mkdtempSync(path.join(os.tmpdir(), "edt-e2e-"));

export default defineConfig({
  testDir: "e2e",
  fullyParallel: false,
  workers: 1,
  timeout: 90_000,
  expect: { timeout: 15_000 },
  reporter: [["list"]],
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    channel: process.env.EDT_E2E_CHANNEL || undefined,
    launchOptions: process.env.EDT_E2E_EXECUTABLE ? { executablePath: process.env.EDT_E2E_EXECUTABLE } : undefined,
    locale: "fr-FR",
    viewport: { width: 1440, height: 1000 },
    trace: "retain-on-failure",
  },
  webServer: {
    command: "cargo run -q -p edt-devserver",
    url: `http://127.0.0.1:${port}/`,
    timeout: 600_000,
    reuseExistingServer: false,
    env: { EDT_PORT: String(port), EDT_DATA_DIR: dataDir, EDT_DIST: "dist" },
    stdout: "pipe",
  },
});
