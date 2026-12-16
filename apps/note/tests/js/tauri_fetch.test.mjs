// 설치형 fetch 감싸기(R0460): Tauri 내부 통로(ipc·asset)는 원래 fetch 로, 그 밖의 주소만 allow_sync_server 뒤 plugin-http 로.
// 내부 통로를 잡으면 invoke→fetch 재귀로 Tauri 가 postMessage(JSON)로 떨어져 50 MB 읽기·쓰기가 3~8 s 걸렸다(bench/README.md 'IPC 바이트').
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

const calls = [];
globalThis.location ??= { href: "http://tauri.localhost/", origin: "http://tauri.localhost" };
globalThis.fetch = async (u) => { calls.push(["own", String(u)]); return "own"; };
globalThis.window = {
  __TAURI__: {
    core: { invoke: async (cmd, a) => { calls.push(["invoke", cmd, a.origin]); } },
    http: { fetch: async (u) => { calls.push(["http", String(u)]); return "http"; } },
  },
};
await import(web("vault-tauri.js"));

const cases = [
  ["http://tauri.localhost/js/app.js", "own", false],
  ["http://ipc.localhost/plugin%3Afs%7Cread_file", "own", false],
  ["ipc://localhost/plugin%3Afs%7Cwrite_file", "own", false],
  ["http://asset.localhost/D%3A%2Fa.png", "own", false],
  ["asset://localhost/D%3A%2Fa.png", "own", false],
  ["http://sync.localhost:8765/api", "http", true], // 넓게(*.localhost) 풀면 검사를 건너뛰던 주소
  ["https://sync.example.com/api", "http", true],
  ["http://127.0.0.1:8765/api", "http", true],
];
for (const [url, via, checks] of cases) {
  test(`fetch 감싸기: ${url} → ${via}${checks ? " (allow_sync_server 먼저)" : ""}`, async () => {
    calls.length = 0;
    assert.equal(await globalThis.fetch(url), via);
    assert.equal(calls.some((c) => c[0] === "invoke"), checks, JSON.stringify(calls));
    if (checks) assert.deepEqual(calls[0], ["invoke", "plugin:note|allow_sync_server", new URL(url).origin]);
  });
}

await run();
