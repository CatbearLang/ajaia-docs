import { defineConfig } from '@playwright/test';
import path from 'node:path';
import fs from 'node:fs';

const rootDir = path.resolve(__dirname, '..');
const binaryExt = process.platform === 'win32' ? '.exe' : '';
const releaseBin = path.join(rootDir, 'backend', 'target', 'release', `ajaia-docs-server${binaryExt}`);
const debugBin = path.join(rootDir, 'backend', 'target', 'debug', `ajaia-docs-server${binaryExt}`);
const serverBin = fs.existsSync(releaseBin) ? releaseBin : debugBin;
const dataDir = path.join(__dirname, '.e2e-data');
const staticDir = path.join(rootDir, 'frontend', 'dist');

// Start from a clean seeded database on every E2E run
fs.rmSync(dataDir, { recursive: true, force: true });
fs.mkdirSync(dataDir, { recursive: true });

export default defineConfig({
  testDir: './tests',
  timeout: 30_000,
  retries: 0,
  workers: 1,
  reporter: [['list']],
  use: {
    baseURL: 'http://127.0.0.1:3099',
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
    channel: process.env.PW_CHANNEL || 'chrome',
  },
  webServer: {
    command: `"${serverBin}"`,
    url: 'http://127.0.0.1:3099/api/health',
    reuseExistingServer: false,
    timeout: 15_000,
    env: {
      ...process.env,
      PORT: '3099',
      DATA_DIR: dataDir,
      STATIC_DIR: staticDir,
      RUST_LOG: 'ajaia_docs_server=warn',
    },
  },
});
