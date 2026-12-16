// 정적 서버 + 헤드리스 브라우저 한 번 + 페이지가 POST /result 로 돌려준 JSON 받기. plot*_smoke.mjs·selector3d_smoke.mjs 가 쓴다.
// 사용: const body = await runStaticSmoke({ route, flags, prefix }) — 브라우저 경로는 BROWSER 환경변수(없으면 종료코드 2).
import { createServer } from "node:http";
import { readFile, mkdtemp, rm } from "node:fs/promises";
import { spawn, execFileSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

export const here = dirname(fileURLToPath(import.meta.url));
/** tests/ 폴더와 그 옆 web/ 폴더 */
export const testsDir = join(here, "..");
export const webDir = join(here, "..", "..", "web");

const MIME = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8", ".json": "application/json; charset=utf-8" };

/**
 * @param {{route: (name: string) => (string|null), flags?: string[], prefix: string, timeoutMs?: number}} o
 *   route: 요청 경로(쿼리 뺀, 디코딩한 것) → 내줄 파일 경로(없으면 null → 404). flags: 브라우저에 더 줄 인자. prefix: 임시 프로필 폴더 이름머리.
 * @returns {Promise<any>} 페이지가 보낸 JSON(시간 초과면 {error})
 */
export async function runStaticSmoke({ route, flags = [], prefix, timeoutMs = 120_000 }) {
  const browser = process.env.BROWSER;
  if (!browser) { console.error("BROWSER 환경변수 필요"); process.exit(2); }
  let done;
  const finished = new Promise((r) => (done = r));
  const server = createServer(async (req, res) => {
    if (req.method === "POST" && req.url === "/result") { let b = ""; for await (const c of req) b += c; res.end("ok"); return done(b); }
    const file = route(decodeURIComponent(req.url.split("?")[0]));
    if (!file) return res.writeHead(404).end();
    try {
      res.writeHead(200, { "content-type": MIME[file.slice(file.lastIndexOf("."))] || "application/octet-stream" }).end(await readFile(file));
    } catch { res.writeHead(404).end(); }
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const profile = await mkdtemp(join(tmpdir(), `${prefix}-`));
  const args = ["--headless=new", "--no-first-run", ...(process.env.SMOKE_NO_SANDBOX === "1" ? ["--no-sandbox"] : []), ...flags, `--user-data-dir=${profile}`, `http://127.0.0.1:${server.address().port}/`];
  const proc = spawn(browser, args, { stdio: "ignore" });
  const timer = setTimeout(() => done(JSON.stringify({ error: `timeout ${timeoutMs / 1000} s` })), timeoutMs);
  const body = JSON.parse(await finished);
  clearTimeout(timer);
  if (process.platform === "win32") { try { execFileSync("taskkill", ["/T", "/F", "/PID", String(proc.pid)], { stdio: "ignore" }); } catch {} } else proc.kill();
  server.close();
  await new Promise((r) => setTimeout(r, 1000));
  await rm(profile, { recursive: true, force: true }).catch((e) => console.warn(`임시 폴더 못 지움: ${profile} ${e.message}`));
  return body;
}
