import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { defineConfig, devices } from "@playwright/test";

/**
 * End-to-end tests. They start the Rust API in local mode (no sign-in, a stand-in for the
 * model, a throwaway database) and a production build of this app, and drive a real browser.
 * The corpus must have been built once with `lingua build-corpus`.
 */
const API_PORT = 8797;
const WEB_PORT = 3197;
const data = path.join(os.tmpdir(), `lingua-e2e-${process.pid}`);
// The corpus is in the data directory, which kept its earlier name if it existed before the rename.
const corpus =
  process.env.LINGUA_CORPUS ??
  [".local/share/lingua/corpus.db", ".local/share/interpres/corpus.db"].map((p) => path.join(os.homedir(), p)).find((p) => fs.existsSync(p)) ??
  path.join(os.homedir(), ".local/share/lingua/corpus.db");

export default defineConfig({
  testDir: "e2e",
  // One learner and one saved session: the tests take turns.
  workers: 1,
  fullyParallel: false,
  timeout: 45_000,
  expect: { timeout: 8_000 },
  reporter: [["list"]],
  outputDir: "test-results",
  use: { baseURL: `http://127.0.0.1:${WEB_PORT}`, trace: "retain-on-failure", actionTimeout: 10_000 },
  projects: [
    { name: "desktop", use: { ...devices["Desktop Chrome"], viewport: { width: 1440, height: 900 } } },
    { name: "phone", use: { ...devices["Pixel 7"] } },
  ],
  webServer: [
    {
      command: `cargo run --quiet -- serve --dev --port ${API_PORT}`,
      cwd: "..",
      url: `http://127.0.0.1:${API_PORT}/api/health`,
      env: {
        LINGUA_DATA: data,
        LINGUA_CORPUS: corpus,
        LINGUA_NO_AI: "1",
        // Answers are checked by a stand-in: the score is the first number in the answer, or 90.
        LINGUA_GRADE_STUB: "1",
        // The tutor answers with this canned text (streamed), so its whole interface can be tested without a model.
        LINGUA_TUTOR_STUB: "It is a noun and a participle, both in the ablative, standing apart from the main clause [1]. Compare [9].",
      },
      reuseExistingServer: false,
      timeout: 300_000,
    },
    {
      command: `pnpm exec next build && pnpm exec next start --port ${WEB_PORT}`,
      url: `http://127.0.0.1:${WEB_PORT}/login`,
      env: { API_URL: `http://127.0.0.1:${API_PORT}`, NEXT_PUBLIC_SUPABASE_URL: "", NEXT_PUBLIC_SUPABASE_PUBLISHABLE_KEY: "" },
      reuseExistingServer: false,
      timeout: 300_000,
    },
  ],
});
