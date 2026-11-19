import { execSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { defineConfig, devices } from "@playwright/test";

/**
 * Sign-in tests against a local Supabase stack. Start it first, from the repository root:
 *
 *   npx supabase start
 *
 * They run the API in Supabase mode (real token checks, Postgres) and this app with
 * sign-in on, and sign in through the emailed link, read from the local mail catcher.
 */
const API_PORT = 8798;
const WEB_PORT = 3198;

function supabaseEnv(): Record<string, string> {
  const out = execSync("npx --yes supabase@latest status -o env", { cwd: "..", stdio: ["ignore", "pipe", "ignore"] }).toString();
  return Object.fromEntries(
    out
      .split("\n")
      .map((l) => l.match(/^([A-Z_]+)="?(.*?)"?$/))
      .filter((m): m is RegExpMatchArray => m !== null)
      .map((m) => [m[1], m[2]]),
  );
}

const sb = supabaseEnv();
// The corpus is in the data directory, which kept its earlier name if it existed before the rename.
const corpus =
  process.env.LINGUA_CORPUS ??
  [".local/share/lingua/corpus.db", ".local/share/interpres/corpus.db"].map((p) => path.join(os.homedir(), p)).find((p) => fs.existsSync(p)) ??
  path.join(os.homedir(), ".local/share/lingua/corpus.db");
process.env.MAILPIT_URL = sb.MAILPIT_URL ?? "http://127.0.0.1:54324";

export default defineConfig({
  testDir: "e2e-auth",
  workers: 1,
  timeout: 60_000,
  expect: { timeout: 10_000 },
  reporter: [["list"]],
  outputDir: "test-results",
  use: { baseURL: `http://127.0.0.1:${WEB_PORT}`, trace: "retain-on-failure", actionTimeout: 10_000 },
  projects: [{ name: "desktop", use: { ...devices["Desktop Chrome"] } }],
  webServer: [
    {
      command: `cargo run --quiet -- serve --port ${API_PORT}`,
      cwd: "..",
      url: `http://127.0.0.1:${API_PORT}/api/health`,
      env: {
        SUPABASE_URL: sb.API_URL,
        DATABASE_URL: sb.DB_URL,
        ALLOWED_EMAILS: "allowed@lingua.test",
        LINGUA_CORPUS: corpus,
        LINGUA_NO_AI: "1",
      },
      reuseExistingServer: false,
      timeout: 300_000,
    },
    {
      command: `pnpm exec next build && pnpm exec next start --port ${WEB_PORT}`,
      url: `http://127.0.0.1:${WEB_PORT}/login`,
      env: {
        API_URL: `http://127.0.0.1:${API_PORT}`,
        NEXT_PUBLIC_SUPABASE_URL: sb.API_URL,
        NEXT_PUBLIC_SUPABASE_PUBLISHABLE_KEY: sb.PUBLISHABLE_KEY ?? sb.ANON_KEY,
        NEXT_PUBLIC_AUTH_PROVIDERS: "github",
      },
      reuseExistingServer: false,
      timeout: 300_000,
    },
  ],
});
