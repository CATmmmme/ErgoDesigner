// 할 일 화면 시험(todo·mobile·theme)이 같이 쓰는 규칙 서버 띄우기 — drawbom-core 예제 todo_serve 를 자식 프로세스로 띄워(한 줄 JSON 주고받기)
// 임시 자료 폴더에서 돌리고, 화면의 가짜 `todo_call`(mock_todo.js)이 부르는 `/__rpc` 를 그 서버로 잇는 `route` 를 만든다. 임시 폴더·자식은 시험이 끝나면 지운다(R0650).
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

/** → { rpc(name, args) → 결과(오류면 던짐), rpcRaw(name, args) → {ok}|{err}, route(req, res) → launch 의 route 옵션, stop() } */
export function startTodoServe(serveBin, dataPrefix = "drawbom-todo-data-") {
  const dataDir = mkdtempSync(join(tmpdir(), dataPrefix));
  const userDir = mkdtempSync(join(tmpdir(), "drawbom-todo-user-"));   // 탭 안 시계(R0707)가 규칙 서버에서 설정 `clock.style` 을 읽고 쓴다 — 이 PC 의 진짜 설정을 건드리지 않게 비운 폴더
  const serve = spawn(serveBin, [], { env: { ...process.env, ERGOHUB_TODO_DIR: dataDir, ERGOHUB_USER_DIR: userDir, TODO_NOW: "2026-11-18T09:30:00" }, stdio: ["pipe", "pipe", "inherit"] });
  process.on("exit", () => { try { serve.kill("SIGKILL"); } catch { /* 이미 끝남 */ } for (const d of [dataDir, userDir]) { try { rmSync(d, { recursive: true, force: true, maxRetries: 3 }); } catch { /* 못 지워도 시험 결과와 무관 */ } } });
  const waiting = new Map(); let rid = 0, outBuf = "";
  serve.stdout.on("data", (b) => {
    outBuf += b;
    for (let i; (i = outBuf.indexOf("\n")) >= 0;) { const line = outBuf.slice(0, i); outBuf = outBuf.slice(i + 1); if (!line.trim()) continue; const j = JSON.parse(line); waiting.get(j.id)?.(j); waiting.delete(j.id); }
  });
  const rpcRaw = (name, args = {}) => new Promise((res) => { const id = ++rid; waiting.set(id, res); serve.stdin.write(JSON.stringify({ id, name, args }) + "\n"); });
  const rpc = async (name, args = {}) => { const j = await rpcRaw(name, args); if ("err" in j) throw new Error(`${name}: ${j.err}`); return j.ok; };
  /** 정적 파일 앞에 끼우는 처리기 — `/__rpc` 만 가로챈다 */
  const route = async (req, res) => {
    if (new URL(req.url, "http://x").pathname !== "/__rpc") return false;
    let body = ""; for await (const c of req) body += c;
    const { name, args } = JSON.parse(body);
    const j = await rpcRaw(name, args ?? {});
    res.writeHead(200, { "content-type": "application/json" }); res.end(JSON.stringify(j));
    return true;
  };
  return { rpc, rpcRaw, route, stop: () => { try { serve.kill(); } catch { /* 이미 닫힘 */ } } };
}
