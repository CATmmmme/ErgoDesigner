// 조합키로 디자이너 바로 열기(R0758) 설정 화면 계약 시험 — shell/web 을 정적 서버로 띄우고 가짜 __ergo 로 실제 크롬에서 본다(띄우는 방법은 shell_web_check.mjs 와 같다).
// 실행: node test/open_key_check.mjs <chrome> <출력 폴더>
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, mkdirSync, readFileSync, existsSync } from "node:fs";
import { join, resolve, extname } from "node:path";
const [CHROME, OUT] = process.argv.slice(2);
if (!CHROME || !OUT) { console.error("쓰는 법: node test/open_key_check.mjs <chrome> <출력 폴더>"); process.exit(2); }
mkdirSync(OUT + "/home", { recursive: true });
const ROOT = resolve(new URL("..", import.meta.url).pathname);
const { connect, sleep } = await import(ROOT + "/apps/hub/tests/web/cdp.mjs");
const WEB = resolve(ROOT, "shell/web");
const MIME = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8", ".svg": "image/svg+xml" };
const server = createServer((req, res) => { const p = decodeURIComponent(new URL(req.url, "http://x").pathname); const f = resolve(WEB, "." + p); if (!f.startsWith(WEB) || !existsSync(f)) { res.writeHead(404); res.end(); return; } res.writeHead(200, { "content-type": MIME[extname(f)] || "application/octet-stream" }); res.end(readFileSync(f)); });
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}/`;
const profile = mkdtempSync(join(OUT, "prof-"));
const proc = spawn(CHROME, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--no-sandbox", "--disable-gpu", "about:blank"], { env: { ...process.env, HOME: OUT + "/home", XDG_CONFIG_HOME: OUT + "/home/.config", XDG_CACHE_HOME: OUT + "/home/.cache" } });
const port = await new Promise((res) => { let b = ""; proc.stderr.on("data", (d) => { b += d; const m = b.match(/127\.0\.0\.1:(\d+)\//); if (m) res(m[1]); }); });
const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const A = await connect(targets.find((t) => t.type === "page").webSocketDebuggerUrl, OUT);

const CAD0 = { supported: true, unsupported_text: "", installed: { status: "none", version: null, text: "" }, latest: null, action: "none", job: { busy: false, phase: "", version: "", names: [], message: "", tail: [] }, designer: "0.1.5" };
// 가짜 껍데기: prefs 상태를 들고 있고 window.__reject 가 있으면 prefs_set 을 그 까닭으로 거절한다(값은 그대로)
const mock = (prefs) => `window.__calls=[];window.__reject=null;window.__st=${JSON.stringify({ theme: "dark", tray_close: true, tray_icon: true, tab_note: true, tab_pad: true, open_key: "", open_key_error: "", open_key_ok: true, autostart: false, autostart_ok: true, ...prefs })};
window.__ergo={report(){return Promise.resolve()},invoke(c,a){window.__calls.push([c,a]);
 if(c==='prefs_set'){if(window.__reject)return Promise.reject(window.__reject);window.__st={...window.__st,[a.key]:a.value};if(a.key==='open_key')window.__st.open_key_error='';return Promise.resolve({...window.__st})}
 const R={prefs_state:{...window.__st},
 update_state:{app:'ErgoDesigner',version:'0.1.1',folder:{update_dir:'',update_on_start:true},last_text:'',install:{ok:true},pending:null},
 vault_state:{saved:null,active:null,areas:[],failed:[]},
 app_settings_state:{apps:[{id:'note',title:'노트',open:false,state:null},{id:'pad',title:'패드',open:false,state:null},{id:'hub',title:'허브',open:false,state:null}]},
 pad_folder_state:{effective:'/p',saved:null,vault:null,forced:false,exists:true},
 sync_state:{configured:false},cad_plugin_state:${JSON.stringify(CAD0)},cad_plugin_check:${JSON.stringify(CAD0)}};
 return Promise.resolve(c in R?R[c]:null)}};
addEventListener('keydown',(e)=>{if(!e.repeat)window.__keyev=e},true);
try{localStorage.clear()}catch{}`;

async function open(prefs = {}) {
  await A.size(1000, 800);
  const id = (await A.send("Page.addScriptToEvaluateOnNewDocument", { source: mock(prefs) })).identifier;
  await A.send("Page.navigate", { url: base + "tabs/settings.html" }); await sleep(900);
  await A.send("Page.removeScriptToEvaluateOnNewDocument", { identifier: id });
  await A.ev(`document.querySelector('#set-cats [data-cat=look]').click()`); await sleep(100);
  for (const el of ["open-key-row", "open-key", "open-key-clear", "open-key-note", "autostart-row", "autostart"]) assert.ok(await A.ev(`!!document.getElementById('${el}')`), `요소 없음: #${el}`);
}
const shown = (id) => A.ev(`document.getElementById('${id}').getClientRects().length > 0`);
const value = () => A.ev(`document.getElementById('open-key').value`);
const note = () => A.ev(`(() => { const n = document.getElementById('open-key-note'); return { text: n.textContent.trim(), shown: n.getClientRects().length > 0 }; })()`);
const sets = () => A.ev(`window.__calls.filter((c) => c[0] === 'prefs_set').map((c) => c[1])`);
const reset = () => A.ev(`window.__calls.length = 0`);
const lastToast = () => A.ev(`import('/ui/toast.js').then((m) => m.toastHistory().at(-1)?.text ?? '')`);
const focusKey = () => A.ev(`(() => { const i = document.getElementById('open-key'); i.blur(); i.focus(); })()`);

const ALT = 1, CTRL = 2, META = 4, SHIFT = 8;
const VK = { ControlLeft: 17, AltLeft: 18, ShiftLeft: 16, MetaLeft: 91, Tab: 9, Escape: 27, Backspace: 8, Delete: 46, Space: 32, ArrowUp: 38, ArrowDown: 40, ArrowLeft: 37, ArrowRight: 39, Numpad1: 97, Backquote: 192, F9: 120 };
const vk = (code) => VK[code] ?? (/^(Key|Digit)(.)$/.exec(code)?.[2].charCodeAt(0) || 0);
async function down(code, key, modifiers = 0, extra = {}) { await A.send("Input.dispatchKeyEvent", { type: "rawKeyDown", code, key, modifiers, windowsVirtualKeyCode: vk(code), ...extra }); await sleep(40); }
async function up(code, key, modifiers = 0) { await A.send("Input.dispatchKeyEvent", { type: "keyUp", code, key, modifiers, windowsVirtualKeyCode: vk(code) }); await sleep(40); }
const MODKEYS = [[CTRL, "ControlLeft", "Control"], [ALT, "AltLeft", "Alt"], [SHIFT, "ShiftLeft", "Shift"], [META, "MetaLeft", "Meta"]];
/** 누름쇠를 차례로 누르고 키를 누른 뒤(repeats 만큼 자동 반복) 모두 뗀다 */
async function chord(mods, code, key, { repeats = 0, extra = {} } = {}) {
  let held = 0;
  for (const [bit, c, k] of MODKEYS) if (mods & bit) { held |= bit; await down(c, k, held); }
  await down(code, key, held, extra);
  for (let i = 0; i < repeats; i++) await down(code, key, held, { ...extra, autoRepeat: true });
  await up(code, key, held);
  for (const [bit, c, k] of [...MODKEYS].reverse()) if (mods & bit) { held &= ~bit; await up(c, k, held); }
  await sleep(150);
}

try {
  // 처음 모습: 자리·이름표·빈 값
  await open();
  assert.equal(await A.ev(`document.getElementById('tray-note').nextElementSibling?.id`), "open-key-row", "tray-note 바로 뒤에 open-key-row");
  assert.equal(await A.ev(`(() => { const a = document.getElementById('open-key-row'), b = document.getElementById('autostart-row'); return a.closest('section') === b.closest('section') && a.closest('section').dataset.cat === 'look' && !!(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING); })()`), true, "[화면·창] 구역에 조합키 다음 autostart");
  const name = (id) => A.ev(`(() => { const e = document.getElementById('${id}'); return [e.getAttribute('aria-label') || '', ...[...(e.labels || [])].map((l) => l.textContent), ...(e.getAttribute('aria-labelledby') || '').split(' ').map((i) => document.getElementById(i)?.textContent || '')].join(' '); })()`);
  assert.match(await name("open-key"), /디자이너 바로 열기 조합키/);
  assert.match(await name("autostart"), /윈도를 켤 때 트레이에 함께 켜 두기/);
  assert.deepEqual([await shown("open-key-row"), await shown("autostart-row")], [true, true]);
  assert.deepEqual(await A.ev(`(() => { const i = document.getElementById('open-key'); return [i.readOnly, i.value, i.placeholder, document.getElementById('open-key-clear').disabled, document.getElementById('open-key-clear').textContent.trim(), document.getElementById('autostart').checked]; })()`), [true, "", "눌러서 정하기", true, "지우기", false]);
  { const n = await note(); assert.equal(n.shown, n.text !== "", "open-key-note 는 비면 hidden"); }

  // 지원하지 않는 OS
  await open({ open_key_ok: false, autostart_ok: false });
  assert.deepEqual([await shown("open-key-row"), await shown("autostart-row")], [false, false], "*_ok 거짓이면 숨김");

  // 처음 값·보이는 글
  for (const [v, text] of [["Ctrl+Alt+KeyQ", "Ctrl + Alt + Q"], ["Ctrl+Digit1", "Ctrl + 1"], ["Ctrl+Alt+ArrowUp", "Ctrl + Alt + ↑"], ["Alt+Space", "Alt + Space"], ["Ctrl+Numpad1", "Ctrl + 숫자판 1"], ["Ctrl+Alt+Backquote", "Ctrl + Alt + `"], ["Ctrl+Shift+F9", "Ctrl + Shift + F9"]]) {
    await open({ open_key: v, autostart: true });
    assert.equal(await value(), text, v);
    assert.equal(await A.ev(`document.getElementById('open-key-clear').disabled`), false);
    assert.equal(await A.ev(`document.getElementById('autostart').checked`), true);
  }

  // 누름쇠만: 저장 안 함, '…', 떼면 원래 값
  await open({ open_key: "Ctrl+Shift+F9" });
  await focusKey(); await reset();
  await down("ControlLeft", "Control", CTRL); await down("AltLeft", "Alt", CTRL | ALT);
  assert.equal(await value(), "Ctrl + Alt + …");
  await down("AltLeft", "Alt", CTRL | ALT, { autoRepeat: true });
  await up("AltLeft", "Alt", CTRL); await up("ControlLeft", "Control", 0); await sleep(100);
  assert.equal(await value(), "Ctrl + Shift + F9", "떼면 원래 값");
  assert.deepEqual(await sets(), [], "누름쇠만으로는 저장하지 않는다");

  // 조합: preventDefault + 한 번만 저장(repeat 무시)
  await A.ev(`window.__keyev = null`);
  await chord(CTRL | ALT, "KeyQ", "q", { repeats: 4 });
  assert.deepEqual(await sets(), [{ key: "open_key", value: "Ctrl+Alt+KeyQ" }]);
  assert.equal(await A.ev(`window.__keyev?.defaultPrevented`), true, "preventDefault");
  assert.equal(await value(), "Ctrl + Alt + Q");
  assert.equal(await A.ev(`document.getElementById('open-key-clear').disabled`), false);

  // 값의 꼴: 누름쇠 순서 Ctrl·Alt·Shift, code 그대로
  for (const [mods, code, key, v] of [[CTRL | ALT | SHIFT, "Digit1", "!", "Ctrl+Alt+Shift+Digit1"], [CTRL | ALT, "ArrowUp", "ArrowUp", "Ctrl+Alt+ArrowUp"], [CTRL | ALT, "Space", " ", "Ctrl+Alt+Space"], [CTRL | SHIFT, "F9", "F9", "Ctrl+Shift+F9"], [CTRL | ALT, "Numpad1", "1", "Ctrl+Alt+Numpad1"], [CTRL | ALT, "Backquote", "`", "Ctrl+Alt+Backquote"]]) {
    await focusKey(); await reset(); await chord(mods, code, key);
    assert.deepEqual(await sets(), [{ key: "open_key", value: v }], v);
  }

  // 한글 입력 상태: key 가 'Process'·'ㅂ' 이어도 code 로 읽는다
  for (const [key, extra] of [["Process", { windowsVirtualKeyCode: 229 }], ["ㅂ", {}]]) {
    await open(); await focusKey(); await reset();
    await chord(CTRL | ALT, "KeyQ", key, { extra });
    assert.deepEqual(await sets(), [{ key: "open_key", value: "Ctrl+Alt+KeyQ" }], `key=${key}`);
    assert.equal(await value(), "Ctrl + Alt + Q");
  }

  // Esc: 그만두고 원래 값 · Tab: 초점 이동
  await open({ open_key: "Ctrl+Alt+KeyQ" });
  await focusKey(); await reset();
  await chord(0, "Escape", "Escape");
  assert.equal(await value(), "Ctrl + Alt + Q");
  await focusKey();
  await chord(0, "Tab", "Tab");
  assert.notEqual(await A.ev(`document.activeElement?.id`), "open-key", "Tab 은 초점 이동");
  assert.equal(await value(), "Ctrl + Alt + Q");
  assert.deepEqual(await sets(), [], "Esc·Tab 은 저장하지 않는다");

  // Backspace·Delete·[지우기]
  for (const how of ["Backspace", "Delete", "button"]) {
    await open({ open_key: "Ctrl+Alt+KeyQ" }); await reset();
    if (how === "button") { await A.ev(`document.getElementById('open-key-clear').click()`); await sleep(150); }
    else { await focusKey(); await chord(0, how, how); }
    assert.deepEqual(await sets(), [{ key: "open_key", value: "" }], how);
    assert.deepEqual([await value(), await A.ev(`document.getElementById('open-key-clear').disabled`)], ["", true], how);
  }

  // 거절: 까닭을 note 와 알림에, 칸은 원래 값
  await open({ open_key: "Ctrl+Alt+KeyQ" });
  const why = "다른 프로그램이 이미 쓰는 조합키예요";
  await A.ev(`window.__reject = '${why}'`);
  await focusKey(); await reset();
  await chord(CTRL | SHIFT, "F9", "F9");
  assert.equal((await sets()).length, 1);
  assert.equal(await value(), "Ctrl + Alt + Q", "거절되면 원래 값");
  { const n = await note(); assert.ok(n.shown && n.text.includes(why), `note: ${JSON.stringify(n)}`); }
  assert.ok((await lastToast()).includes(why), "알림에도 까닭");
  await A.ev(`window.__reject = null`); await focusKey(); await chord(CTRL | SHIFT, "F9", "F9");
  assert.equal(await value(), "Ctrl + Shift + F9");
  assert.ok(!(await note()).text.includes(why), "성공하면 지난 까닭은 사라진다");

  // open_key_error: 값은 두고 까닭을 보인다
  const err = "켤 때 등록하지 못했어요: 다른 프로그램이 먼저 잡았어요";
  await open({ open_key: "Ctrl+Alt+KeyQ", open_key_error: err });
  assert.equal(await value(), "Ctrl + Alt + Q");
  { const n = await note(); assert.ok(n.shown && n.text.includes(err), `note: ${JSON.stringify(n)}`); }

  // autostart: 켜기·끄기·실패 되돌리기
  await open(); await reset();
  const box = () => A.ev(`document.getElementById('autostart').checked`);
  const toggle = async () => { await A.ev(`document.getElementById('autostart').click()`); await sleep(150); };
  await toggle(); assert.equal(await box(), true);
  await toggle(); assert.equal(await box(), false);
  assert.deepEqual(await sets(), [{ key: "autostart", value: true }, { key: "autostart", value: false }]);
  await A.ev(`window.__reject = '시작 항목을 쓰지 못했어요'`);
  await toggle();
  assert.equal(await box(), false, "실패하면 체크를 되돌린다");
  assert.ok((await lastToast()).includes("시작 항목을 쓰지 못했어요"));

  // 설정 찾기: 다른 갈래에 있다가 찾아도 두 줄이 보인다
  await open();
  await A.ev(`document.querySelector('#set-cats [data-cat=data]').click()`); await sleep(100);
  for (const q of ["단축키", "조합키", "자동 실행", "시작"]) {
    await A.ev(`(() => { const i = document.getElementById('set-search'); i.value = '${q}'; i.dispatchEvent(new Event('input')); })()`); await sleep(100);
    assert.deepEqual([await shown("open-key-row"), await shown("autostart-row")], [true, true], `'${q}' 로 찾힌다`);
  }
  console.log("open_key_check: 통과");
} finally { A.close(); proc.kill(); server.close(); }
process.exit(0);
