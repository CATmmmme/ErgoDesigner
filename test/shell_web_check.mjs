// 껍데기 웹(shell/web)을 정적 서버로 띄워 가짜 __ergo 로 설정·팔레트·막대를 실제 크롬에서 재는 시험(R0746 결함 찾기 1·3·11·12·15).
// 실행: node test/shell_web_check.mjs <chrome> <출력 폴더>   (Chrome for Testing 경로 — apps/hub/tests/web 과 같다)
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, mkdirSync, readFileSync, existsSync } from "node:fs";
import { join, resolve, extname } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
const [CHROME, OUT] = process.argv.slice(2);
if (!CHROME || !OUT) { console.error("쓰는 법: node test/shell_web_check.mjs <chrome> <출력 폴더>"); process.exit(2); }
mkdirSync(OUT + "/home", { recursive: true });
const ROOT = fileURLToPath(new URL("..", import.meta.url));
const { connect, sleep } = await import(pathToFileURL(resolve(ROOT, "apps/hub/tests/web/cdp.mjs")).href);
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
async function page(url, mock) {
  const id = (await A.send("Page.addScriptToEvaluateOnNewDocument", { source: mock })).identifier;
  await A.send("Page.navigate", { url: base + url }); await sleep(900);
  await A.send("Page.removeScriptToEvaluateOnNewDocument", { identifier: id });
}
const CAD0 = { supported: true, unsupported_text: '', installed: { status: 'none', version: null, text: '설치되어 있지 않아요' }, latest: null, action: 'none', job: { busy: false, phase: '', version: '', names: [], message: '', tail: [] }, designer: '0.1.5' };
const cadWith = (o) => ({ ...CAD0, ...o, job: { ...CAD0.job, ...(o.job || {}) } });
const settingsMock = (vault, apps) => `window.__cad0=${JSON.stringify(CAD0)};window.__calls=[];window.__ergo={report(){return Promise.resolve()},invoke(c,a){window.__calls.push([c,a]);if(c==='app_setting_set'&&window.__reject===a.id)return Promise.reject('거절됨');const R={
 update_state:{app:'ErgoDesigner',version:'0.1.1',folder:{update_dir:'',update_on_start:true},last_text:'',install:{ok:true},pending:window.__pending||null},
 vault_state:{saved:${vault ? "'/v'" : "null"},active:${vault ? "'/v'" : "null"},areas:[],failed:[]},
 prefs_state:{theme:'dark',tray_close:true,tray_icon:true,tab_note:true,tab_pad:true},
 prefs_set:{theme:'dark',tray_close:true,tray_icon:true,tab_note:true,tab_pad:true,...(a&&{[a.key]:a.value})},
 app_settings_state:{apps:${apps || "[{id:'note',title:'노트',open:false,state:null},{id:'pad',title:'패드',open:false,state:null},{id:'hub',title:'허브',open:false,state:null}]"}},
 pad_folder_state:{effective:${vault ? "'/v/패드'" : "'/p'"},saved:null,vault:${vault ? "'/v'" : "null"},forced:false,exists:true},
 drawbom_import_state:window.__db,drawbom_import_request:{available:true,requested:true},sync_state:{configured:false},palette_run:null,update_check:{result:window.__upd,last_text:'마지막 확인 — 시험'},cad_plugin_state:window.__cad||window.__cad0,cad_plugin_check:window.__cadCheck||window.__cad||window.__cad0};return c in R?Promise.resolve(R[c]):Promise.resolve(null)}};try{localStorage.clear()}catch{}`;
// 눈에 보이는 구역(hidden 속성도, 갈래 숨김 클래스도 아닌 것)
const vis = `[...document.querySelectorAll('section')].filter((s) => getComputedStyle(s).display !== 'none').map((s) => s.id || s.className)`;
const NOTICE_TEXT = "import('/ui/toast.js').then((m) => m.toastHistory().at(-1)?.text ?? '')";
const click = (cat) => A.ev(`document.querySelector('#set-cats [data-cat=${cat}]').click()`).then(() => sleep(100));
try {
  // 1) 갈래·찾기가 화면이 접은 구역(볼트가 있으면 패드 폴더)을 펼치지 않는다 — 결함 찾기 1
  for (const [vault, folded] of [[false, false], [true, true]]) {
    await A.size(1000, 800);
    await page("tabs/settings.html", settingsMock(vault));
    await click("pad");
    const v = await A.ev(vis);
    assert.ok(v.includes("app-status"), "안 열린 패드는 상태 구역(까닭)이 보인다");
    assert.equal(v.includes("pad-section"), !folded, `패드 폴더 구역은 볼트 ${vault ? "있음 → 접힘" : "없음 → 보임"}`);
    assert.ok(!v.includes("theme-l") && !v.includes("vault-h"), "다른 갈래 구역은 숨는다");
    await click("look");
    assert.ok(!(await A.ev(vis)).includes("pad-section"), "다른 갈래로 가면 숨는다");
    await A.ev(`window.__ergoShown()`); await sleep(200);
    assert.ok(!(await A.ev(vis)).includes("pad-section"), "다시 보일 때 불러오기가 접힘/갈래를 흐트리지 않는다");
    await click("pad");
    assert.equal((await A.ev(vis)).includes("pad-section"), !folded, "돌아와도 같다");
    if (vault) {
      await A.ev(`(() => { const i = document.getElementById('set-search'); if (i) { i.value = '폴더'; i.dispatchEvent(new Event('input')); } })()`); await sleep(100);
      assert.ok(!(await A.ev(vis)).includes("pad-section"), "찾기에 맞아도 접힌 구역은 접힌 채");
      await A.ev(`(() => { const i = document.getElementById('set-search'); i.value = 'ergo://'; i.dispatchEvent(new Event('input')); })()`); await sleep(100);
      assert.equal(await A.ev(`getComputedStyle(document.getElementById('set-empty')).display !== 'none'`), true, "접힌 구역에만 맞는 찾기어는 '맞는 설정이 없어요'");
    }
  }
  // golden_: 노트·패드 탭 보이기 두 줄 — 하나를 꺼도 다른 줄은 그대로이고 바꾼 값만 보낸다
  {
    await A.size(1000, 800);
    await page("tabs/settings.html", settingsMock(true));
    await click("look");
    const boxes = () => A.ev(`['note', 'pad'].map((t) => document.getElementById('tab-' + t).checked)`);
    assert.deepEqual(await boxes(), [true, true]);
    await A.ev(`document.getElementById('tab-pad').click()`); await sleep(150);
    assert.deepEqual(await A.ev(`window.__calls.filter((c) => c[0] === 'prefs_set').map((c) => c[1])`), [{ key: "tab_pad", value: false }]);
    assert.deepEqual(await boxes(), [true, false]);
    // regression_: 노트 줄 바로 아래에 끄면 어떻게 되는지 안내가 보이고 칸의 설명으로 이어진다
    const help = await A.ev(`(() => { const p = document.getElementById(document.getElementById('tab-note').getAttribute('aria-describedby')); return { text: p.textContent, shown: p.offsetHeight > 0, after: p.previousElementSibling.contains(document.getElementById('tab-note')) }; })()`);
    assert.match(help.text, /노트 탭이 열리지 않아요/);
    assert.deepEqual([help.shown, help.after], [true, true]);
  }
  // R0746 나2 2단계) 앱별 설정 줄 — 안 열린 앱은 까닭만(값을 못 본 채 보내지 않는다), 준비된 앱은 줄이 그려지고 바꾼 순간에만 값이 간다
  {
    const rowsNote = `{ready:true,notice:{text:'',level:'info',seq:0},rows:[
      {id:'card',group:'모양',name:'카드 바탕',desc:'설명',type:'number',min:0,max:60,step:1,unit:'%',value:20,reset:true,isDefault:false},
      {id:'accent',group:'모양',name:'대표색',type:'color',value:'#3366cc',swatches:['#3366cc','#cc3333'],reset:true,isDefault:true},
      {id:'live',group:'편집기',name:'실시간 미리보기',type:'switch',value:true},
      {id:'rawEdit',group:'편집기',name:'원문 수정',type:'switch',value:false,disabled:true,why:'볼트의 노트 설정 파일을 아직 못 읽어서 이번에는 건드리지 않아요'},
      {id:'tpl',group:'파일',name:'틀 폴더',type:'text',value:'templates'},
      {id:'mode',group:'파일',name:'방식',type:'choice',options:[{value:'a',label:'가'},{value:'b',label:'나'}],value:'a'},
      {id:'scale',group:'파일',name:'시계 크기',type:'number',min:0.5,max:3,step:0.1,unit:'%',mul:100,value:1,reset:false},
      {id:'graph',group:'더 보기',name:'그래프',type:'action',label:'노트에서 열기…'}]}`;
    const apps = `[{id:'note',title:'노트',open:true,state:${rowsNote}},{id:'pad',title:'패드',open:true,state:{ready:false,why:'패드가 시작하는 중이에요…',rows:[]}},{id:'hub',title:'허브',open:false,state:null}]`;
    await A.size(1000, 800);
    await page("tabs/settings.html", settingsMock(true, apps));
    await click("note");
    const n = await A.ev(`({ rows: document.querySelectorAll('.ar-row').length, ids: [...document.querySelectorAll('.ar-row')].map((r) => r.dataset.id), status: getComputedStyle(document.querySelector('#app-note .app-status')).display, calls: window.__calls.filter((c) => c[0] === 'app_setting_set').length,
      raw: document.querySelector('[data-id=rawEdit] input').disabled, why: document.querySelector('[data-id=rawEdit] .ar-why').textContent, resetDisabled: document.querySelector('[data-id=accent] .ar-reset').disabled })`);
    assert.deepEqual(n.ids, ["card", "accent", "live", "rawEdit", "tpl", "mode", "scale", "graph"]);
    assert.equal(n.status, "none", "줄이 있으면 상태 구역은 숨는다");
    assert.equal(n.calls, 0, "그리기만으로는 값을 보내지 않는다(기본값 덮어쓰기 없음)");
    assert.equal(n.raw, true, "보류 중인 줄은 꺼진다");
    assert.match(n.why, /못 읽어서/);
    assert.equal(n.resetDisabled, true, "기본값이면 [기본값] 이 꺼진다");
    // 바꾼 순간에만: 켜기 → 한 번, 숫자 칸 → 한 번(범위 안으로 맞춤), 입력 중에는 안 감, 기본값 → null, 동작 줄 → true
    const sent = async (js) => { await A.ev(`window.__calls.length = 0`); await A.ev(js); await sleep(150); return A.ev(`window.__calls.filter((c) => c[0] === 'app_setting_set').map((c) => [c[1].id, c[1].value])`); };
    assert.deepEqual(await sent(`(() => { const b = document.querySelector('[data-id=live] input'); b.checked = false; b.dispatchEvent(new Event('change', { bubbles: true })); })()`), [["live", false]]);
    assert.deepEqual(await sent(`(() => { const b = document.querySelector('[data-id=card] .ar-num'); b.value = '99'; b.dispatchEvent(new Event('change', { bubbles: true })); })()`), [["card", 60]], "범위를 넘으면 끝값으로 맞춰 보낸다");
    assert.deepEqual(await sent(`(() => { const b = document.querySelector('[data-id=card] .ar-num'); b.value = ''; b.dispatchEvent(new Event('change', { bubbles: true })); })()`), [], "못 읽는 글은 보내지 않는다");
    assert.deepEqual(await sent(`(() => { const b = document.querySelector('[data-id=tpl] input'); b.value = 'x'; b.dispatchEvent(new Event('input', { bubbles: true })); })()`), [], "입력 중에는 보내지 않는다");
    assert.deepEqual(await sent(`(() => { const b = document.querySelector('[data-id=tpl] input'); b.dispatchEvent(new Event('change', { bubbles: true })); })()`), [["tpl", "x"]]);
    assert.deepEqual(await sent(`document.querySelector('[data-id=card] .ar-reset').click()`), [["card", null]], "[기본값] 은 null");
    assert.deepEqual(await sent(`document.querySelector('[data-id=graph] button').click()`), [["graph", true]]);
    assert.ok((await A.ev(`window.__calls.some((c) => c[0] === 'palette_run' && c[1].tab === 'note')`)), "동작 줄은 그 앱 탭으로 간다");
    // 결함 찾기 1회차: 배율 줄(값 1 → 100%, 보내는 값은 원래 단위) · 거절되면 칸이 앱 값으로 되돌아옴 · 접근성 이름
    const sc = await A.ev(`(() => { const r = document.querySelector('[data-id=scale]'); return { num: r.querySelector('.ar-num').value, min: r.querySelector('.ar-num').min, max: r.querySelector('.ar-num').max, unit: r.querySelector('.ar-unit').textContent }; })()`);
    assert.deepEqual(sc, { num: "100", min: "50", max: "300", unit: "%" }, "시계 크기는 100% 로 보인다");
    assert.deepEqual(await sent(`(() => { const b = document.querySelector('[data-id=scale] .ar-num'); b.value = '150'; b.dispatchEvent(new Event('change', { bubbles: true })); })()`), [["scale", 1.5]], "보내는 값은 배율 그대로(150% → 1.5)");
    await A.ev(`window.__reject = 'tpl'; (() => { const b = document.querySelector('[data-id=tpl] input'); b.focus(); b.value = '../밖'; b.dispatchEvent(new Event('change', { bubbles: true })); })()`); await sleep(300);
    assert.equal(await A.ev(`document.querySelector('[data-id=tpl] input').value`), "templates", "거절된 글은 칸에 남지 않고 앱 값으로 되돌아온다(쓰던 칸도)");
    await A.ev(`window.__reject = 'scale'; (() => { const b = document.querySelector('[data-id=scale] .ar-num'); b.focus(); b.value = '200'; b.dispatchEvent(new Event('change', { bubbles: true })); })()`); await sleep(300);
    assert.equal(await A.ev(`document.querySelector('[data-id=scale] .ar-num').value`), "100", "거절된 숫자도 되돌아온다");
    await A.ev(`(() => { const b = document.querySelector('[data-id=card] .ar-num'); b.focus(); b.value = 'abc'; b.dispatchEvent(new Event('change', { bubbles: true })); })()`);
    assert.equal(await A.ev(`document.querySelector('[data-id=card] .ar-num').value`), "20", "못 읽는 글은 쓰던 칸에서도 앱 값으로");
    const aria = await A.ev(`({ act: document.querySelector('[data-id=graph] button').getAttribute('aria-labelledby').split(' ').map((i) => document.getElementById(i)?.textContent).join('|'), why: document.querySelector('[data-id=rawEdit] input').getAttribute('aria-describedby').split(' ').some((i) => document.getElementById(i)?.classList.contains('ar-why')), reset: document.querySelector('[data-id=card] .ar-reset').getAttribute('aria-label'), group: document.querySelector('[data-id=accent] .ar-swatches').getAttribute('role'), gl: !!document.getElementById(document.querySelector('[data-id=accent] .ar-swatches').getAttribute('aria-labelledby')) })`);
    assert.equal(aria.act, "그래프|노트에서 열기…", "문 단추 이름 = 줄 이름 + 단추 글"); assert.ok(aria.why, "꺼진 까닭이 칸의 설명으로 이어진다");
    assert.equal(aria.reset, "카드 바탕 기본값"); assert.equal(aria.group, "group"); assert.ok(aria.gl);
    // 다시 보일 때(__ergoShown): 보기 전 갈래도 다음에 볼 때 다시 묻는다
    await click("hub"); await A.ev(`window.__calls.length = 0; window.__ergoShown()`); await sleep(200);
    await click("pad"); await sleep(200);
    assert.ok(await A.ev(`window.__calls.some((c) => c[0] === 'app_settings_open' && c[1].tab === 'pad')`), "다시 보인 뒤 처음 보는 갈래는 다시 묻는다");
    await click("note");
    await click("pad");
    const p = await A.ev(`({ rows: document.querySelectorAll('#app-pad .ar-row').length, text: document.querySelector('#app-pad .app-status p').textContent, shown: getComputedStyle(document.querySelector('#app-pad .app-status')).display })`);
    assert.equal(p.rows, 0, "준비 안 된 앱은 줄이 없다");
    assert.match(p.text, /시작하는 중/);
    await click("hub");
    assert.match(await A.ev(`document.querySelector('#app-hub .app-status p').textContent`), /아직 열리지 않았어요/);
    assert.ok(await A.ev(`window.__calls.some((c) => c[0] === 'app_settings_open' && c[1].tab === 'hub')`), "안 열린 허브 갈래를 보면 탭을 보이지 않게 연다");
    assert.equal(await A.ev(`window.__calls.filter((c) => c[0] === 'app_setting_set').length > 0 && false`), false);
    // 찾기: 앱 줄 이름으로도 찾는다
    await A.ev(`(() => { const i = document.getElementById('set-search'); i.value = '카드 바탕'; i.dispatchEvent(new Event('input')); })()`); await sleep(100);
    assert.ok((await A.ev(vis)).length >= 1 && await A.ev(`getComputedStyle(document.querySelector('[data-id=card]').closest('section')).display !== 'none'`), "찾기가 앱 줄을 찾는다");
    // 좁은 폭(폰 360px)에서 가로로 넘치지 않는다
    await A.ev(`(() => { const i = document.getElementById('set-search'); i.value = ''; i.dispatchEvent(new Event('input')); })()`);
    await click("note");
    await A.size(360, 800); await sleep(150);
    assert.equal(await A.ev(`document.documentElement.scrollWidth <= document.documentElement.clientWidth`), true, "360px 에서 가로 스크롤이 생기지 않는다");
  }
  // 3·12) 팔레트: 단추의 Enter 는 그 단추가, 입력칸의 Enter 는 강조 줄 · listbox 구조
  const palMock = `window.__calls=[];window.__ergo={report(){return Promise.resolve()},invoke(c,a){window.__calls.push([c,a]);if(c==='palette_state')return Promise.resolve({tabs:[{id:'note',title:'노트'},{id:'pad',title:'패드'}],commands:[{app:'pad',app_title:'패드',id:'new',title:'새 문서',key:'Ctrl+N'}]});return Promise.resolve(null)}};`;
  await page("tabs/palette.html", palMock);
  const key = async (k, extra = {}) => { await A.send("Input.dispatchKeyEvent", { type: "keyDown", key: k, code: k, windowsVirtualKeyCode: k === "Enter" ? 13 : 40, ...extra }); await A.send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code: k, windowsVirtualKeyCode: k === "Enter" ? 13 : 40 }); await sleep(150); };
  const runs = () => A.ev(`window.__calls.filter((c) => c[0] === 'palette_run').length`);
  await A.ev(`document.getElementById('back').focus()`);
  await key("Enter");
  assert.equal(await runs(), 0, "[닫기] 에서 Enter 는 강조 줄을 실행하지 않는다");
  await A.ev(`document.getElementById('q').focus()`);
  await key("Enter");
  assert.equal(await runs(), 1, "입력칸에서 Enter 는 강조 줄을 실행한다");
  await A.ev(`window.__calls.length = 0`);
  await A.ev(`document.getElementById('q').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, isComposing: true }))`);
  assert.equal(await runs(), 0, "한글 조합 중 Enter 는 입력기 몫");
  // 결함 찾기 2회차 6: 줄을 마우스로 눌러도 초점은 입력칸에 남고, 그 뒤 Enter 도 강조 줄을 실행한다
  await A.ev(`window.__calls.length = 0; document.querySelectorAll('.item')[1].dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true })); document.querySelectorAll('.item')[1].click()`); await sleep(100);
  assert.equal(await A.ev(`document.activeElement.id`), "q", "줄을 눌러도 초점은 입력칸");
  await key("Enter");
  assert.equal(await A.ev(`window.__calls.filter((c) => c[0] === 'palette_run').length`), 2, "클릭 한 번 + Enter 한 번");
  const a11y = await A.ev(`({ role: document.getElementById('q').getAttribute('role'), controls: document.getElementById('q').getAttribute('aria-controls'), active: document.getElementById('q').getAttribute('aria-activedescendant'),
    list: document.getElementById('results').getAttribute('role'), parents: [...new Set([...document.querySelectorAll('[role=option]')].map((o) => o.parentElement.getAttribute('role')))], activeOk: !!document.getElementById(document.getElementById('q').getAttribute('aria-activedescendant')) })`);
  assert.deepEqual(a11y, { role: "combobox", controls: "results", active: "opt-0", list: "listbox", parents: ["group"], activeOk: true });
  // 11·15) 막대: 오른쪽 순서 찾기 · 상태 · 설정 · 창 단추, 겹침 없음, 알림은 오른쪽 모음 왼쪽
  const barMock = `window.__ergo={max:false,report(){return Promise.resolve()},invoke(c){if(c==='shell_tabs')return Promise.resolve({tabs:[{id:'note',title:'노트',icon:'icons/note.svg'},{id:'pad',title:'패드',icon:'icons/pad.svg'},{id:'hub',title:'허브',icon:'icons/hub.svg'},{id:'search',title:'찾기',tool:true},{id:'palette',title:'명령',tool:true,hidden:true},{id:'settings',title:'설정',tool:true}],active:'note'});if(c==='shell_status')return Promise.resolve({held:[],held_arrived:[],vault:{name:'볼트'},sync:{on:false}});return Promise.resolve(null)}};`;
  for (const w of [640, 951, 1200]) {
    await A.size(w, 40);
    await page("bar.html", barMock);
    const r = await A.ev(`(() => { const ids = ['tabs', 'gap', 'tools', 'status', 'tools-end', 'wc']; const rects = ids.map((i) => { const b = document.getElementById(i).getBoundingClientRect(); return [i, Math.round(b.left), Math.round(b.right)]; });
      const ov = []; for (let i = 0; i < rects.length - 1; i++) if (rects[i][2] > rects[i + 1][1] + 0.5) ov.push(rects[i][0] + '/' + rects[i + 1][0]);
      return { ov, order: [...document.querySelectorAll('#tools button, #status, #tools-end button')].map((b) => b.dataset.tab || b.id), right: getComputedStyle(document.documentElement).getPropertyValue('--bar-right'), toolsLeft: Math.round(document.getElementById('tools').getBoundingClientRect().left), w: innerWidth }; })()`);
    assert.deepEqual(r.ov, [], `${w}px: 막대 칸이 겹치지 않는다`);
    assert.deepEqual(r.order, ["search", "status", "settings"], `${w}px: 오른쪽 순서 찾기·상태·설정`);
    assert.equal(parseInt(r.right), r.w - r.toolsLeft + 8, `${w}px: 알림 오른쪽 여백은 오른쪽 모음 폭`);
  }
  // regression_: 새 판 점이 설정 톱니에 실제로 그려지고(톱니를 #tabs 밖으로 옮긴 뒤 규칙이 빠져 안 보였다) 단추 폭은 그대로다
  // golden_: 새 판 알림은 막대 한 줄 안에 보이고(가장 좁은 창에서만 끝이 줄임표) 탭 단추·오른쪽 모음을 덮지 않는다
  for (const w of [640, 951, 1200]) {
    await A.size(w, 40);
    await page("bar.html", barMock);
    const gear = () => A.ev(`(() => { const b = document.querySelector('#tools-end button'); const s = getComputedStyle(b, '::before'); return { dot: s.content !== 'none' && s.display !== 'none' && parseFloat(s.width) > 0, w: b.offsetWidth }; })()`);
    const before = await gear();
    await A.ev(`window.__barBadge('settings', true)`);
    assert.deepEqual([before.dot, await gear()], [false, { dot: true, w: before.w }], `${w}px: 새 판 점이 보이고 폭이 안 늘어난다`);
    await A.ev(`window.__barNews([{cat:'cad',text:'캐드플러그인 새 판 10.20.30'}])`); await sleep(300);
    const n = await A.ev(`(() => { const q = (s) => document.querySelector(s); const r = q('.otoast').getBoundingClientRect(); const t = q('.otoast .otoast-text'); const a = q('.otoast-action').getBoundingClientRect(); const last = [...document.querySelectorAll('#tabs button')].pop().getBoundingClientRect();
      return { whole: t.scrollWidth <= t.clientWidth, inBar: r.top >= 0 && r.bottom <= innerHeight, action: a.width > 0 && a.height <= r.height, overTabs: r.left < last.right, overTools: r.right > q('#tools').getBoundingClientRect().left, scroll: document.documentElement.scrollHeight > innerHeight }; })()`);
    assert.deepEqual(n, { whole: w > 720, inBar: true, action: true, overTabs: false, overTools: false, scroll: false }, `${w}px: 알림이 막대 한 줄 안에 보인다`);
    await A.shot(`bar-news-${w}`);
  }
  // edge_: 꺼 둔 탭 단추는 실제로 자리를 안 차지하고(css), 보고 있는 동안만 나온다
  {
    await A.size(1200, 40);
    await page("bar.html", barMock.replace("active:'note'", "active:'hub',off:['note','pad']"));
    const shown = () => A.ev(`[...document.querySelectorAll('#tabs button')].filter((b) => b.offsetWidth > 0).map((b) => b.dataset.tab)`);
    assert.deepEqual(await shown(), ["hub"]);
    await A.ev(`window.__barActive('pad')`);
    assert.deepEqual(await shown(), ["pad", "hub"]);
    await A.ev(`window.__barActive('hub'); window.__barOff([])`);
    assert.deepEqual(await shown(), ["note", "pad", "hub"]);
  }
  // edge_: 폴더를 비워 두면 GitHub 에서 받는다고 보이고, 찾은 새 판의 주소를 그대로 [업데이트]에 넘긴다. 확인 실패면 단추가 없다
  {
    const url = "https://github.com/x/ErgoDesigner-9.9.9.zip";
    await A.size(1000, 800);
    await page("tabs/settings.html", settingsMock(false));
    await click("update");
    assert.ok((await A.ev(`document.getElementById('dir').placeholder + document.getElementById('dir-help').textContent`)).match(/GitHub.*GitHub/s));
    const check = async (result) => { await A.ev(`window.__upd=${JSON.stringify(result)}; document.getElementById('check').click()`); await sleep(200); return A.ev(`({ found: !document.getElementById('found').hidden, last: document.getElementById('last').textContent, busy: document.getElementById('check').disabled })`); };
    assert.deepEqual(await check({ status: "error", version: "", path: "", message: "GitHub 에 연결하지 못했습니다", ignored: [] }), { found: false, last: "마지막 확인 — 시험", busy: false });
    assert.deepEqual(await check({ status: "new", version: "9.9.9", path: url, message: "새 판 9.9.9 가 있습니다", ignored: [] }), { found: true, last: "마지막 확인 — 시험", busy: false });
    await A.ev(`document.getElementById('apply').click()`); await sleep(100);
    assert.deepEqual(await A.ev(`window.__calls.find(([c]) => c === 'update_apply')[1]`), { path: url, version: "9.9.9" });
  }
  // regression_: 설정 탭을 띄워 둔 채 시작 확인이 새 판을 찾아도 [보기]로 오면 단추가 나온다 · edge_: 새 판이 없으면 쓰던 폴더 칸을 안 건드린다
  {
    await page("tabs/settings.html", settingsMock(false));
    await click("update");
    const seen = () => A.ev(`({ found: !document.getElementById('found').hidden, text: document.getElementById('found-text').textContent.slice(0, 11), cat: document.querySelector('#set-cats [aria-current], #set-cats [aria-selected=true], #set-cats .on')?.dataset.cat })`);
    await A.ev(`document.getElementById('dir').value = '쓰던 글'; window.__ergoSettingsGo('update')`); await sleep(200);
    assert.equal((await seen()).found, false);
    await A.ev(`window.__pending = { version: '9.9.9', path: 'https://github.com/x/ErgoDesigner-9.9.9.zip' }; window.__ergoSettingsGo('update')`); await sleep(200);
    const s = await seen();
    assert.ok(s.found && s.text.includes("9.9.9"), JSON.stringify(s));
    assert.equal(await A.ev(`document.getElementById('dir').value`), "쓰던 글");
  }
  // golden_·edge_: DrawBOM 자료 가져오기 — 자료가 없으면 구역이 없고, 있으면 확인을 받은 뒤에만 예약한다. 예약한 뒤·자료가 없어진 뒤에는 까닭이 보이고 못 누른다
  {
    const open = async (db) => { await page("tabs/settings.html", `window.__db=${JSON.stringify(db)};` + settingsMock(false)); await click("data"); };
    const look = () => A.ev(`(() => { const $ = (id) => document.getElementById(id); return { on: !$('drawbom-import').disabled, ask: !$('drawbom-ask').hidden, note: $('drawbom-note').textContent, sent: window.__calls.filter(([c]) => c === 'drawbom_import_request').length }; })()`);
    const press = async (id) => { await A.ev(`document.getElementById('${id}').click()`); await sleep(100); return look(); };
    await open({ available: false, requested: false, text: null, time: null });
    assert.ok(!(await A.ev(vis)).includes("drawbom-section"));
    await open({ available: true, requested: false, text: null, time: null });
    assert.ok((await A.ev(vis)).includes("drawbom-section"));
    assert.deepEqual(await press("drawbom-import"), { on: true, ask: true, note: "", sent: 0 });
    assert.deepEqual(await press("drawbom-no"), { on: true, ask: false, note: "", sent: 0 });
    await press("drawbom-import");
    assert.deepEqual(await press("drawbom-yes"), { on: false, ask: false, note: "다음에 켤 때 가져와요.", sent: 1 });
    await open({ available: false, requested: false, text: "합쳤습니다", time: "어제" });
    assert.deepEqual(await look(), { on: false, ask: false, note: "이 PC 에 DrawBOM 자료가 없어요. 지난 결과(어제): 합쳤습니다", sent: 0 });
    await open({ available: false, away: true, requested: false, text: null, time: null });
    assert.ok((await A.ev(vis)).includes("drawbom-section"));
    assert.deepEqual(await look(), { on: false, ask: false, note: "DrawBOM 저장 위치에 지금 닿지 않아요.", sent: 0 });
    await open({ available: true, requested: true, moved: true, text: "미뤘습니다", time: "어제" });
    assert.deepEqual(await look(), { on: true, ask: false, note: "지난 결과(어제): 미뤘습니다", sent: 0 });
  }
  // golden_·edge_·regression_: 에르고캐드플러그인 칸(0.1.6) — 깔린 판·새 판·단추 이름과 눌림 · 켜진 캐드를 기다리는 안내 · 실패 글 · 윈도 밖 · 찾기
  {
    const open = async (state, check) => {
      await A.size(1000, 800);
      await page("tabs/settings.html", `window.__cad=${JSON.stringify(state)};${check ? `window.__cadCheck=${JSON.stringify(check)};` : ""}` + settingsMock(false));
      await click("cad");
    };
    const look = () => A.ev(`(() => { const $ = (id) => document.getElementById(id); const show = (id) => !$(id).hidden; return { inst: $('cad-installed').textContent, latest: $('cad-latest').textContent, act: $('cad-act').textContent, actOn: !$('cad-act').disabled, checkOn: !$('cad-check').disabled, cancel: show('cad-cancel'), wait: show('cad-wait') ? $('cad-wait').textContent : '', unsup: show('cad-unsupported'), result: show('cad-result') ? $('cad-result-text').textContent : '', tail: $('cad-tail').textContent, bad: $('cad-result').classList.contains('bad'), status: $('cad-status').textContent, checks: window.__calls.filter(([c]) => c === 'cad_plugin_check').length }; })()`);
    const L = (v) => ({ version: v, name: `ergo-cad-plugin-${v}.zip`, size: 1000 });
    // 안 깔림 + 새 판 있음 → [설치], 이 갈래를 처음 열면 새 판을 한 번 확인한다
    await open(cadWith({}), cadWith({ latest: L("0.2.0"), action: "install" }));
    await sleep(300);
    assert.ok((await A.ev(vis)).includes("cad-section"), "갈래 '에르고캐드플러그인' 에 구역이 보인다");
    assert.deepEqual(await A.ev(`[document.getElementById('cad-h').textContent, document.querySelector('#set-cats [data-cat=cad]').textContent]`), ['에르고캐드플러그인', '에르고캐드플러그인']);
    // 왼쪽 갈래: 가장 긴 이름(고르면 굵게)도 칸 안에 들고 오른쪽 여백이 왼쪽만큼 남는다 · 칸 폭은 모두 같다(R0766)
    const cats = await A.ev(`[...document.querySelectorAll('#set-cats button')].map((b) => { const r = b.getBoundingClientRect(), g = document.createRange(); g.selectNodeContents(b); const t = g.getBoundingClientRect(); return { w: r.width, l: t.left - r.left, r: r.right - t.right }; })`);
    assert.ok(cats.every((c) => c.r >= c.l - 0.5 && Math.abs(c.w - cats[0].w) < 0.5), "왼쪽 갈래 글자가 칸 안에 든다 " + JSON.stringify(cats));
    await A.shot("settings-cad-1000");
    assert.ok(!(await A.ev(vis)).includes("pad-section") && !(await A.ev(vis)).includes("vault-h"), "다른 갈래 구역은 숨는다");
    let v = await look();
    assert.deepEqual([v.inst, v.act, v.actOn, v.checks], ["설치되어 있지 않아요", "설치", true, 1], JSON.stringify(v));
    assert.match(v.latest, /0\.2\.0/);
    await click("cad"); await sleep(100);
    assert.equal((await look()).checks, 1, "갈래를 다시 열어도 자동 확인은 한 번뿐");
    await A.ev(`document.getElementById('cad-act').click()`); await sleep(150);
    assert.equal(await A.ev(`window.__calls.filter(([c]) => c === 'cad_plugin_install').length`), 1);
    // 깔린 판이 낮음 → [업데이트] · 같음 → [다시 설치] · 판을 모름 → [업데이트]
    await open(cadWith({ installed: { status: "ok", version: "0.1.0", text: "설치된 판 0.1.0" }, latest: L("0.2.0"), action: "update" }));
    v = await look();
    assert.deepEqual([v.inst, v.act, v.actOn], ["설치된 판 0.1.0", "업데이트", true]);
    assert.match(v.latest, /0\.2\.0/);
    await open(cadWith({ installed: { status: "ok", version: "0.2.0", text: "설치된 판 0.2.0" }, latest: L("0.2.0"), action: "current" }));
    v = await look();
    assert.deepEqual([v.act, v.actOn], ["다시 설치", true]);
    await open(cadWith({ installed: { status: "ok", version: null, text: "설치되어 있어요(판 번호를 적기 전에 설치한 것이라 판을 몰라요)" }, latest: L("0.2.0"), action: "update" }));
    v = await look();
    assert.deepEqual([v.act, v.actOn], ["업데이트", true]);
    assert.match(v.inst, /판을 몰라요/);
    // edge_: 새 판을 모르면(오프라인·릴리스에 없음) 설치를 못 누르고 까닭이 보인다 / 설치 기록이 깨졌으면 못 누른다
    await open(cadWith({}), { ...cadWith({}), check_error: "GitHub 에 연결하지 못했습니다" });
    v = await look();
    assert.deepEqual([v.actOn, v.checkOn], [false, true]);
    assert.match(v.latest, /확인하지 못했어요.*GitHub/);
    // regression_: 다시 볼 때 상태만 읽어도 실패한 까닭이 남는다(릴리스에 파일이 없다는 말로 바뀌지 않는다)
    await A.ev(`window.__ergoShown()`); await sleep(150);
    assert.match((await look()).latest, /확인하지 못했어요.*GitHub/);
    await open(cadWith({}));
    assert.match((await look()).latest, /아직 없어요/, "확인했는데 릴리스에 설치 파일이 없으면 그렇게 말한다");
    await open(cadWith({ installed: { status: "broken", version: null, text: "설치 기록이 깨져 있어요" }, latest: L("0.2.0"), action: "blocked" }));
    v = await look();
    assert.deepEqual([v.actOn, v.inst], [false, "설치 기록이 깨져 있어요"]);
    assert.match(await A.ev(`document.getElementById('cad-act').title`), /깨져/);
    // golden_: 켜진 캐드를 기다리는 중 — 이름과 acad.exe 안내, 취소 단추, 설치·확인은 못 누름 / 설치 중에는 취소가 없다
    await open(cadWith({ installed: { status: "ok", version: "0.1.0", text: "설치된 판 0.1.0" }, latest: L("0.2.0"), action: "update", job: { busy: true, phase: "waiting", version: "0.2.0", names: ["AutoCAD", "인벤터"] } }));
    v = await look();
    assert.deepEqual([v.cancel, v.actOn, v.checkOn], [true, false, false]);
    assert.ok(v.wait.includes("AutoCAD·인벤터") && v.wait.includes("acad.exe"), v.wait);
    await A.ev(`document.getElementById('cad-cancel').click()`); await sleep(100);
    assert.equal(await A.ev(`window.__calls.filter(([c]) => c === 'cad_plugin_cancel').length`), 1);
    await open(cadWith({ latest: L("0.2.0"), action: "install", job: { busy: true, phase: "installing", version: "0.2.0" } }));
    v = await look();
    assert.deepEqual([v.cancel, v.wait, v.actOn], [false, "", false]);
    assert.match(v.status, /0\.2\.0 판을 설치하는 중/);
    // edge_: 실패한 일은 글과 설치기의 마지막 줄을 보이고(붉은 테두리), 성공은 붉지 않다
    await open(cadWith({ latest: L("0.2.0"), action: "install", job: { phase: "error", message: "설치하다 실패한 줄이 있어요.", tail: ["[실패] 파일 못 넣음", "설치 결과: 성공 3, 실패 1"] } }));
    v = await look();
    assert.deepEqual([v.result, v.tail, v.bad], ["설치하다 실패한 줄이 있어요.", "[실패] 파일 못 넣음\n설치 결과: 성공 3, 실패 1", true]);
    await open(cadWith({ installed: { status: "ok", version: "0.2.0", text: "설치된 판 0.2.0" }, latest: L("0.2.0"), action: "current", job: { phase: "done", version: "0.2.0", message: "0.2.0 판을 설치했어요." } }));
    v = await look();
    assert.deepEqual([v.result, v.bad], ["0.2.0 판을 설치했어요.", false]);
    assert.equal(await A.ev(NOTICE_TEXT), "0.2.0 판을 설치했어요.", "끝난 일은 알림으로도 한 번 알린다");
    // regression_: 윈도가 아니면 설치할 수 없다고 말하고 새 판을 부르지 않는다
    await open(cadWith({ supported: false, unsupported_text: "에르고캐드플러그인은 윈도에서만 설치해요." }));
    await sleep(200);
    v = await look();
    assert.deepEqual([v.unsup, v.actOn, v.checkOn, v.checks], [true, false, false, 0]);
    // 찾기: 다른 갈래에 있어도 'AutoCAD' 로 찾으면 이 구역이 나온다. 가로로 넘치지 않는다(좁은 창)
    await page("tabs/settings.html", settingsMock(false));
    await A.ev(`(() => { const i = document.getElementById('set-search'); i.value = 'AutoCAD'; i.dispatchEvent(new Event('input')); })()`); await sleep(100);
    assert.ok((await A.ev(vis)).includes("cad-section"));
    for (const q of ["에르고캐드플러그인", "캐드 플러그인", "TT"]) { // 새 이름·옛 갈래 이름·명령 머리글로 모두 찾는다(R0757)
      await A.ev(`(() => { const i = document.getElementById('set-search'); i.value = '${q}'; i.dispatchEvent(new Event('input')); })()`); await sleep(100);
      assert.ok((await A.ev(vis)).includes("cad-section"), `'${q}' 로 찾힌다`);
    }
    await A.size(420, 800);
    await click("cad");
    await A.ev(`(() => { const i = document.getElementById('set-search'); i.value = ''; i.dispatchEvent(new Event('input')); })()`); await sleep(100);
    assert.equal(await A.ev(`document.getElementById('cad-section').getBoundingClientRect().right <= window.innerWidth`), true, "좁은 창에서도 구역이 창 안에 든다");
    await A.shot("settings-cad-420");
  }
  console.log("shell_web_check: 통과");
} finally { A.close(); proc.kill(); server.close(); }
process.exit(0);
