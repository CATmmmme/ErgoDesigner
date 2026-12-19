// 작업대·책 창 캡처의 실제 경로 도우미(R0716 ②-D): 패드 웹(web/ 전체, 실제 app.js)을 http 로 내주고, 화면의 `__TAURI__.core.invoke` 를
// 실제 Rust `pad_app` 다리(examples/wb_bridge.rs, 줄 단위 JSON)로 넘긴다. 숫자·판정은 실제 wasm 팩 + 실제 Rust 명령에서 나온다 — 값을 지어내지 않는다.
// 다리가 못 하는 것 하나: 팩 가져오기의 OS 확인 창. 글은 Rust(`PackImport::Ask`)가 준 것 그대로고, 창 모양만 화면 안 대역 상자로 그린다(데스크톱 앱에서는 OS 창).
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { spawn } from 'node:child_process';
import { join, extname } from 'node:path';
import { createInterface } from 'node:readline';

const MIME = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.woff2': 'font/woff2', '.svg': 'image/svg+xml', '.png': 'image/png', '.wasm': 'application/wasm', '.otf': 'font/otf', '.ttf': 'font/ttf' };

/** 다리 실행 파일을 띄운다. 반환 call(cmd, args) → ok 값(오류는 throw), close() */
export async function startBridge(exe, dataRoot) {
  const p = spawn(exe, ['--data', dataRoot], { stdio: ['pipe', 'pipe', 'inherit'] });
  const waiting = new Map();
  let seq = 0;
  const rl = createInterface({ input: p.stdout });
  let ready;
  const readyP = new Promise((ok) => (ready = ok));
  rl.on('line', (line) => {
    const m = JSON.parse(line);
    if (m.ready) return ready();
    const w = waiting.get(m.id);
    waiting.delete(m.id);
    if (w) 'err' in m ? w.bad(new Error(m.err)) : w.ok(m.ok);
  });
  await readyP;
  return {
    call: (cmd, args = {}) => new Promise((ok, bad) => { const id = ++seq; waiting.set(id, { ok, bad }); p.stdin.write(`${JSON.stringify({ id, cmd, args })}\n`); }),
    close: () => p.kill(),
  };
}

/** web/ 를 내주고 POST /invoke {cmd,args} 를 다리로 넘긴다. 반환 {url, log, close} — log 는 화면이 부른 명령 기록 */
export async function startServer(webDir, bridge) {
  const log = [];
  const trace = []; // 명령·인자·응답 머리(실행 로그용)
  const server = createServer(async (req, res) => {
    const u = new URL(req.url, 'http://x');
    if (req.method === 'POST' && u.pathname === '/invoke') {
      let body = '';
      for await (const chunk of req) body += chunk;
      const { cmd, args } = JSON.parse(body);
      log.push(cmd);
      let reply;
      const t0 = Date.now();
      try { reply = { ok: await bridge.call(cmd, args ?? {}) }; } catch (e) { reply = { err: String(e.message ?? e) }; }
      trace.push(`${new Date().toISOString().slice(11, 23)} ${cmd} ${JSON.stringify(args ?? {}).slice(0, 240)} → ${Date.now() - t0} ms ${JSON.stringify(reply).slice(0, 160)}`);
      res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(reply));
      return;
    }
    const rel = decodeURIComponent(u.pathname === '/' ? '/index.html' : u.pathname).slice(1);
    if (rel.includes('..')) return void res.writeHead(404).end();
    let data;
    try { data = await readFile(join(webDir, rel)); } catch { return void res.writeHead(404).end(); }
    res.writeHead(200, { 'content-type': MIME[extname(rel)] ?? 'application/octet-stream' }).end(data);
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  return { url: `http://127.0.0.1:${server.address().port}/`, log, trace, close: () => server.close() };
}

/** 페이지보다 먼저 실리는 `__TAURI__` 대역: 명령은 모두 /invoke 로 간다(접두 `plugin:pad|` 는 뗀다). */
export const SHIM = `(() => {
  const strip = (c) => (typeof c === 'string' && c.startsWith('plugin:pad|') ? c.slice(11) : c);
  const raw = async (cmd, args) => {
    const r = await (await fetch('/invoke', { method: 'POST', body: JSON.stringify({ cmd, args: args ?? {} }) })).json();
    if ('err' in r) throw r.err;
    return r.ok;
  };
  // OS 확인 창의 대역(글은 Rust 가 준 것): 넣기·취소 중 누른 쪽으로 풀린다.
  const nativeAsk = (text) => new Promise((done) => {
    const box = document.createElement('div');
    box.className = 'wb-shot-native';
    box.setAttribute('role', 'alertdialog');
    box.style.cssText = 'position:fixed;left:50%;top:50%;transform:translate(-50%,-50%);width:min(420px,calc(100vw - 32px));box-sizing:border-box;padding:18px;border-radius:12px;background:#2b2f36;color:#eee;border:1px solid #666;box-shadow:0 8px 32px #0008;z-index:99999;font:14px/1.5 system-ui,sans-serif';
    const h = document.createElement('div'); h.textContent = '팩 넣기'; h.style.cssText = 'font-weight:700;margin-bottom:8px';
    const p = document.createElement('div'); p.textContent = text; p.style.cssText = 'white-space:pre-wrap;margin-bottom:14px';
    const row = document.createElement('div'); row.style.cssText = 'display:flex;gap:8px;justify-content:flex-end';
    const mk = (label, yes) => { const b = document.createElement('button'); b.textContent = label; b.dataset.yes = String(yes); b.style.cssText = 'padding:6px 14px;border-radius:6px;border:1px solid #777;background:#3a3f48;color:#eee'; b.onclick = () => { box.remove(); done(yes); }; return b; };
    row.append(mk('취소', false), mk('넣기', true));
    const note = document.createElement('div'); note.textContent = '(OS 확인 창 대역 — 글은 Rust 가 준 것)'; note.style.cssText = 'font-size:11px;opacity:.6;margin-top:8px';
    box.append(h, p, row, note);
    document.body.append(box);
  });
  const invoke = async (cmd, args) => {
    cmd = strip(cmd);
    if (cmd === 'app_colors' || cmd === 'app_color_set' || cmd === 'app_theme_set') return null;
    if (cmd === 'doc_print_ready') return null;
    if (cmd === 'dialog_save_doc' && window.__savePath) return window.__savePath; // 판 시험: 고른 셈 칠 저장 자리(다리 자료 루트 아래)
    if (cmd === 'dialog_open_doc' && window.__openPath) return window.__openPath; // 판 시험: 고른 셈 칠 열 파일
    if (cmd === 'dialog_pick' && window.__pickPath) return window.__pickPath; // 보드 4단계 내보내기 시험: 고른 셈 칠 저장 자리
    if (cmd === 'dialog_save_pdf') window.__pdfAsked = (window.__pdfAsked ?? 0) + 1; // 보드 4단계 시험: PDF 저장 창을 불렀는가
    if (cmd === 'dialog_open_doc' || cmd === 'dialog_save_doc' || cmd === 'dialog_save_pdf' || cmd === 'dialog_pick') return null;
    if (cmd === 'pack_import_many') { // 고른 셈 칠 파일들(__packPaths)이나 폴더(__packFolder). 확인이 필요하면 OS 확인 창 대역으로 한 번 묻는다.
      const body = args?.mode === 'folder' ? { folder: window.__packFolder } : { paths: window.__packPaths };
      if (!body.folder && !(body.paths && body.paths.length)) return null;
      let r = await raw('pack_probe_many', body);
      if (r.ask) { const yes = await nativeAsk(r.ask); r = await raw('pack_decide_many', { yes }); if (r === null) return null; }
      return r;
    }
    return raw(cmd, args);
  };
  const win = { setTitle: async () => {}, destroy: async () => {}, hide: async () => {}, show: async () => {}, onCloseRequested: async () => () => {}, close: async () => {}, minimize: async () => {}, isMaximized: async () => false, toggleMaximize: async () => {}, onResized: async () => () => {} };
  window.__TAURI__ = { core: { invoke }, event: { listen: async () => () => {} }, window: { getCurrentWindow: () => win } };
})();`;
