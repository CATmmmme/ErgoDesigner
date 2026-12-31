// 패드 앱 화면 연기 시험: web/ 을 로컬 http 로 내고(응답 머리에 tauri.conf.json 의 CSP 그대로) 설치된 Edge 를 창 없이(--headless=new) 띄워
// 모듈 로딩·MathLive·ProseMirror·한글 조합 입력이 실제 CSP 아래에서 도는지 본다. 의존성 없음(Node 내장 http·fetch·WebSocket + Edge 의 CDP).
// 실행: node crates/pad-app/tests/browser_smoke.mjs   (Edge 가 없으면 '건너뜀'으로 0 종료, 실패가 있으면 1)
// 본보기: spikes/mathlive/run.mjs. Tauri(IPC)는 Page.addScriptToEvaluateOnNewDocument 로 먼저 넣는 __TAURI__ 흉내가 대신한다.
import { createServer } from 'node:http';
import { readFile, writeFile, mkdir, mkdtemp, rm } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { spawn } from 'node:child_process';
import { join, extname, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCdp, sleep } from './common/cdp.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const WEB = process.env.SMOKE_WEB ?? join(HERE, '..', 'web'); // SMOKE_WEB: 다른 트리의 web/ 으로 같은 시험을 돌려 어둡게 캡처를 맞대 볼 때
// 폴더를 받지 않으면(SMOKE_SCRATCH 없음) 실행마다 새 임시 폴더를 쓰고 끝에 통째로 지운다 — 예전에는 고정 경로 pad-smoke 에 캡처·흔적이 쌓였다(40개·11 MB). 캡처를 남기려면 SMOKE_CAPS(또는 SMOKE_SCRATCH)를 준다.
const OWN_SCRATCH = !process.env.SMOKE_SCRATCH;
const SCRATCH = process.env.SMOKE_SCRATCH ?? join(tmpdir(), `pad-smoke-${process.pid}-${Date.now().toString(36)}`);
const EDGE = process.env.EDGE_PATH ?? join(process.env['ProgramFiles(x86)'] ?? 'C:/Program Files (x86)', 'Microsoft/Edge/Application/msedge.exe');
if (!existsSync(EDGE)) {
  console.log(`건너뜀: Edge 를 찾지 못함 (${EDGE})`);
  process.exit(0);
}
const CSP = JSON.parse(await readFile(join(HERE, '..', '..', 'pad-desktop', 'tauri.conf.json'), 'utf8')).app.security.csp;

const MIME = { '.html': 'text/html', '.mjs': 'text/javascript', '.js': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.json': 'application/json', '.webp': 'image/webp' };
const server = createServer(async (req, res) => {
  const p = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  if (p.includes('..')) return void res.writeHead(400).end();
  if (p === '/favicon.ico') return void res.writeHead(204).end(); // 브라우저만 묻는 아이콘(Tauri 창에는 없는 일)
  try {
    const body = await readFile(join(WEB, p === '/' ? 'index.html' : p));
    res.writeHead(200, { 'content-type': MIME[extname(p)] ?? 'application/octet-stream', 'content-security-policy': CSP }).end(body);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const httpPort = server.address().port;

// ---- 문서 흉내(tests/web_app.test.js 의 summary·region·update 와 같은 모양) ----
const para = (...texts) => ({ type: 'paragraph', content: texts.map((text) => ({ type: 'text', text })) });
const hello = { type: 'doc', content: [para('안녕')] };
const mview = (id, source, latex) => ({ section: 's', id, kind: 'math', source, latex });
const tview = (id, body) => ({ section: 's', id, kind: 'text', source: '', body });
const summary = { id: 'd1', path: null, title: '', regions: [mview('m1', 'a', 'a'), tview('t1', hello)], results: {}, warnings: [] };

// 셀렉터 영역 한 사례(P1 G3): 도구 명세·결과의 모양은 실제 엔진 응답을 따른다(수치는 화면 표시만 가리는 시험값 — 계산 결과가 아니다).
const TOOL = { id: 'ballscrew', title: '볼나사', maker: 'NSK', status: '검증 완료', inputs: [{ key: 'load', kind: 'number', label: '축방향 하중', unit: 'N', value: 1000 }] };
const selResult = (label) => ({ text: label, selector: { validity: 'complete', verdict: 'pass', complete: true, verdict_label: label, verdict_color: 'ok',
  report: { items: [{ key: 'life', name: '수명', status: 'pass', status_label: '통과', unit: 'h', value_state: 'finite', value_text: '12000', comparison: 'ge', allowed_text: '10000',
    source_refs: [{ formula_id: 'A15-43-(35)', page_pdf: 61, page_printed: '57' }] }], cautions: ['주의 한 줄'] } } });
const sview = (id, inputs, toolId = 'ballscrew') => ({ section: 's', id, kind: 'selector', selector: { tool_id: toolId, inputs, options: {}, selection: null, pins: {} } });
// 3D 도식 사례(W4-10 통합 3단계): 장면이 있는 도구(목록의 scene·scene_inputs 는 bound.rs listing 의 모양)와 L2 가 둔 견본 장면. 결과의 selector.inputs 는 Rust 가 엔진에 보낸 도구 단위 입력.
const SCENE_TOOL = { id: 'demo_slide', title: '시험 미끄럼대', maker: '시험', status: '검증 완료', inputs: [{ key: 'W', kind: 'number', label: '하중', unit: 'kgf', value: 0.5 }],
  scene: { path: 'scene/demo_slide.json' }, scene_inputs: [{ key: 'W', kind: 'number', bind: 'scene', options: [], min: null, max: null, preserve_scene_limits: null }] };
const selResultIn = (label, inputs) => { const r = selResult(label); return { ...r, selector: { ...r.selector, inputs } }; };
const sceneText = await readFile(new URL('./fixtures/scene/demo_slide.json', import.meta.url), 'utf8');
const sceneSummary = { id: 'd1', path: null, title: '', regions: [sview('s1', [{ pin: 'W', text: '1 kgf' }], 'demo_slide'), mview('m1', 'a', 'a')], results: { s1: selResultIn('적합', { W: 1 }) }, warnings: [],
  sceneTool: SCENE_TOOL, scenes: { 'scene/demo_slide.json': sceneText } };
// 메커니즘북(mechbook) 도구: 장면 경로가 scene/tools/mechbook/<기구>.json 이면 장면 파일 대신 기구 영역의 등각 입체 도식 카드가 붙는다.
const MECH_TOOL = { id: 'mechbook', title: '메커니즘북', maker: '교재', status: '검증 완료', inputs: [{ key: 'mech', kind: 'chips', label: '기구', value: 'ball_screw' }],
  scene: { path: 'scene/tools/mechbook/ball_screw.json', path_by: { mech: { ball_screw: 'scene/tools/mechbook/ball_screw.json', geneva: 'scene/tools/mechbook/geneva.json' } } },
  scene_inputs: [{ key: 'mech', kind: 'chips', bind: null, options: [], min: null, max: null, preserve_scene_limits: null }] };
const mechSummary = { id: 'd1', path: null, title: '', regions: [sview('s1', [], 'mechbook'), mview('m1', 'a', 'a')], results: { s1: selResultIn('적합', { mech: 'ball_screw' }) }, warnings: [], sceneTool: MECH_TOOL, scenes: {} };
// 편람 카드 사례(재료북·가공북·구매품북): 표본은 fixtures/handbook_card.json(선정기에서 뽑은 한 카드). 그림에 나쁜 요소·속성을 일부러 섞어 화면이 걸러 내는지 본다.
const HB = JSON.parse(await readFile(new URL('./fixtures/handbook_card.json', import.meta.url), 'utf8'));
const EVIL_FIG = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 60" onload="window.__evil=1"><script>window.__evil=2</script><style>*{fill:red}</style>'
  + '<foreignObject width="10" height="10"><div xmlns="http://www.w3.org/1999/xhtml">x</div></foreignObject><image href="http://example.invalid/a.png" width="5" height="5"/><use href="#g1"/>'
  + '<g id="g1" class="mf-solid evil" onclick="window.__evil=3" style="fill:red"><path class="mf-fill hb-dim" d="M10 10 L60 10 L60 40 Z" fill="url(http://example.invalid/x)"/><rect x="5" y="5" width="20" height="10" stroke="javascript:alert(1)"/></g>'
  + '<text class="hb-label" x="10" y="55">단면 5 mm</text></svg>';
const HB_TOOL = { id: 'matbook', title: '재료북', maker: '교재', status: '검증 완료', inputs: [
  { key: 'card', kind: 'chips', label: '카드', unit: '', value: 'ss400', options: HB.report.items.filter((i) => i.key.startsWith('match_')).map((i) => ({ value: i.key.slice(6), label: i.name })) }] };
const hbCard = { ...HB.report.card, figure_svg: EVIL_FIG, tables: [{ ...HB.report.card.tables[0], columns: Array.from({ length: 14 }, (_, i) => `열${i + 1} 긴 머리글`), rows: [Array.from({ length: 14 }, (_, i) => `값${i + 1}-가나다라마바사`)] }] };
const hbResult = { text: HB.report.headline, selector: { validity: 'complete', verdict: 'info', verdict_label: '참고', verdict_color: 'info', complete: true, report: { ...HB.report, card: hbCard } } };
const hbSummary = { id: 'd1', path: null, title: '', regions: [sview('s1', [{ pin: 'card', text: '"scm415"' }], 'matbook'), mview('m1', 'a', 'a')], results: { s1: hbResult }, warnings: [], cardTool: HB_TOOL };
const pageOf = (orientation) => ({ size: 'A4', orientation, width_mm: orientation === 'landscape' ? 297 : 210, height_mm: orientation === 'landscape' ? 210 : 297 });
const landscape = { ...summary, page: pageOf('landscape') };
const portrait = { ...summary, page: pageOf('portrait') };
const selSummary ={ id: 'd1', path: null, title: '', regions: [sview('s1', [{ pin: 'load', text: '2000 N' }])], results: { s1: selResult('적합') }, warnings: [] };

// 해석 영역(옛 문서 호환, 2026-11-25 해석 기능을 걷음): 저장돼 있던 결과를 읽기 전용으로만 보인다.
const aview = { section: 's', id: 'a1', kind: 'analysis',
  spec: { kind: 'beam', engine: 'orca-solver', model: { support: 'cantilever', length_mm: 200 }, result: { data: { summary: { max_displacement_mm: 1.5212, max_von_mises_MPa: 120.4 } } } } };
const analysisSummary = { id: 'd1', path: null, title: '', regions: [aview], results: {}, warnings: [] };

// 앱 대표색 흉내 값(Rust brand.rs 가 돌려주는 꼴, 값은 ErgoLauncher docs/앱-색.md 시험 벡터). theme·ink·swatches 는 약속 v2(R0662) — 견본 목록은 Rust SWATCHES 를 흉내 낸 시험 자료일 뿐 화면에는 목록이 없다.
const APP_SWATCHES = [['파랑', '#2f86ff'], ['주황', '#ff8f2e'], ['청록', '#1fbfa6'], ['보라', '#9b5cff'], ['은회색', '#a7b0bd'], ['분홍', '#ff5c8a'], ['노랑', '#f2c230'], ['초록', '#5ad15a']].map(([name, hex]) => ({ name, hex }));
// ink 는 Rust ink_on_light(mid) 가 낸 값을 시험 자료로 박은 것이다(식은 JS 에 없다): 주황 #804817·분홍 #802e45 = app_colors.rs 시험 `ink_on_light_is_the_plain_half_mix_for_the_swatches` 의 값 표.
const APP_COLOR_DEFAULT = { a: '#ffd166', b: '#ff8f2e', c: '#e7462c', hi: '#ffe19c', dk: '#9c2a12', acc_hi: '#ffba52', acc_lo: '#ef602d', default: true, svg: '<svg/>', theme: 'dark', ink: '#804817', swatches: APP_SWATCHES };
// 가짜 svg 가 아니라 실제 icons/ghost.svg(R0660 W6) — 기본 세 색(acc_hi·b·acc_lo)을 분홍 세 색으로 바꿔 Rust ghost_svg 가 돌려주는 꼴을 흉내
const GHOST_REAL = await readFile(join(HERE, '..', '..', 'pad-plugin', 'icons', 'ghost.svg'), 'utf8');
const APP_COLOR_PINK = { a: '#ffaec5', b: '#ff5c8a', c: '#b84263', hi: '#ffd1de', dk: '#73293e', acc_hi: '#ff91b0', acc_lo: '#d14b71', default: false, svg: GHOST_REAL.replaceAll('#ffba52', '#ff91b0').replaceAll('#ff8f2e', '#ff5c8a').replaceAll('#ef602d', '#d14b71'), theme: 'dark', ink: '#802e45', swatches: APP_SWATCHES };
// 페이지 안에 먼저 넣는 __TAURI__ 흉내. invoke 는 window.__calls 에 기록하고 web_app.test.js 와 같은 모양으로 답한다.
const mock = (doc) => `(() => {
  const calls = (window.__calls = []);
  window.__csp = [];
  document.addEventListener('securitypolicyviolation', (e) => window.__csp.push(e.violatedDirective + ' ' + e.blockedURI));
  window.__failLatex = false;
  // 시작 때 app_colors 답이 늦게 오는 흉내(doc.holdAppColors): window.__openAppColors() 를 부르면 그때 답이 간다
  window.__appColorsGate = ${doc.holdAppColors ? 'new Promise((r) => { window.__openAppColors = r; })' : 'null'};
  window.__n = 1;
  window.__includeReply = ${JSON.stringify(doc.includeReply ?? null)};
  window.__dirty = true; // false 면 확정 응답이 '저장된 상태'를 돌려준다(떠나기에 저장 질문이 안 뜨는 길)
  const queue = [{ opened: ${JSON.stringify(doc)}, ...(${JSON.stringify(doc.openRegion ?? null)} ? { region: ${JSON.stringify(doc.openRegion ?? null)} } : {}), ...(${JSON.stringify(doc.openFind ?? null)} ? { find: ${JSON.stringify(doc.openFind ?? null)} } : {}) }]; // openRegion: 앱 사이 링크로 열린 흉내(R0726 P2)
  const sel = ${JSON.stringify({ tools: [TOOL], again: selResult('반영됨'), added: sview('s2', []) })};
  const sceneTool = ${JSON.stringify(doc.sceneTool ?? null)};
  const cardTool = ${JSON.stringify(doc.cardTool ?? null)};
  const cardReplies = ${JSON.stringify(doc.cardReplies ?? null)}; // 카드 고르기 시험: 고른 카드 id → 그 카드의 결과(없으면 아래 일반 응답)
  // 쓴 줄·선정 이유(R0685 3차): 영역 뷰의 used·reason 을 Rust 대신 쥔다. 카드(card 핀)가 바뀌면 used 를 비우고 reason 은 남는다.
  const s1sel = (${JSON.stringify(doc.regions ?? [])}.find((r) => r.id === 's1') ?? {}).selector ?? {};
  window.__ev = { used: s1sel.used ?? [], reason: s1sel.reason ?? '' };
  window.__curInputs = s1sel.inputs ?? [];
  window.__evCard = (s1sel.inputs ?? []).find((i) => i.pin === 'card')?.text ?? null;
  const scenes = ${JSON.stringify(doc.scenes ?? {})};
  const figures = ${JSON.stringify(doc.figures ?? {})};
  window.__sceneCalls = [];
  const latexOf = {};
  const update = (order, changed, results = {}) => ({ id: 'd1', order, changed, results, can_undo: true, can_redo: false, dirty: window.__dirty !== false, focus: null });
  window.__TAURI__ = {
    core: {
      invoke: async (rawCmd, args) => {
        const cmd = rawCmd.startsWith('plugin:pad|') ? rawCmd.slice(11) : rawCmd; // host.js(R0714)가 패드 명령에 plugin:pad| 접두를 붙여 부른다 — 시험 대역은 예전 이름으로 본다
        calls.push({ cmd, args: args === undefined ? args : JSON.parse(JSON.stringify(args)) });
        if (cmd === 'doc_take_pending') return queue.splice(0);
        // 앱 대표색(R0660)·테마(R0662): doc.appColors 가 있으면 Rust 가 돌려줄 값 흉내(없으면 명령이 없는 것과 같다 — null). 고르면 받은 hex 를 b 로 한 값을 돌려준다.
        // 테마는 색 파일의 테마 줄처럼 window.__appTheme 한 곳에 있고, 세 명령의 답이 모두 그 값을 싣는다(바깥에서 바뀐 흉내는 이 값을 바꾸고 app-colors-changed 를 보낸다).
        const appView = (v) => v && { ...v, theme: (window.__appTheme ??= ${JSON.stringify(doc.appTheme ?? 'dark')}) };
        if (cmd === 'app_colors') { if (window.__appColorsGate) await window.__appColorsGate; return appView(window.__appColors ?? ${JSON.stringify(doc.appColors ?? null)}); }
        if (cmd === 'app_color_set') { if (window.__appColorFail) throw window.__appColorFail; window.__appColors = args.hex === null ? ${JSON.stringify(APP_COLOR_DEFAULT)} : { ...${JSON.stringify(APP_COLOR_PINK)}, b: args.hex }; return appView(window.__appColors); }
        if (cmd === 'app_theme_set') { if (window.__appThemeFail) throw window.__appThemeFail; if (args.theme !== 'dark' && args.theme !== 'light') throw '테마는 어둡게·밝게 중에서 골라 주세요'; window.__appTheme = args.theme; return appView(window.__appColors ?? ${JSON.stringify(doc.appColors ?? null)}); }
        if (cmd === 'doc_kind_bin') return new Uint8Array(${JSON.stringify(doc.plotFrame ?? [])}); // 그래프 영역 프레임(시험이 doc.plotFrame 바이트로 준다)
        if (cmd === 'dialog_open_doc') return window.__openTo ?? null;
        if (cmd === 'dialog_save_pdf') return window.__pdfTo ?? null;
        if (cmd === 'dialog_save_doc') return window.__saveTo ?? null;
        // 배포용 저장(W6 통합 2단계): 시험이 __protectFail 을 정하면 Rust 거절 글이 그대로 온다.
        if (cmd === 'doc_save_protected') { if (window.__protectFail) throw window.__protectFail; return { path: args.path, missing: [] }; }
        // include 읽기(W6 통합 2단계): 문서 흉내의 includeReply 를 돌려준다(없으면 읽은 적 없음). 실제 Rust 처럼 update 는 처음 한 번만 싣는다
        // (같은 내용을 다시 읽으면 update 가 없다 — 화면이 update 마다 load 를 다시 부르므로 매번 싣으면 끝없이 돈다).
        if (cmd === 'doc_kind' && args.kind === 'include') {
          const r = window.__includeReply;
          if (!r) return { status: 'no_cache', mode: 'defs' };
          if (window.__includeSent) { const { update, ...same } = r; return same; }
          window.__includeSent = true;
          return r;
        }
        if (cmd === 'doc_open') return window.__openResult ?? null;
        if (cmd === 'project_calc') return JSON.stringify(window.__calcReply ?? { ok: true, nodes: {}, unsupported: [], warnings: [] });
        if (cmd === 'doc_trust') return {};
        if (cmd === 'doc_save' && window.__saveGuard) { // 바깥 변경 시늉: force 없이는 거절한다
          if (!args.force) throw 'changed_on_disk: C:/a.odpad — 다른 프로그램이 이 파일을 바꿨습니다';
          return { id: 'd1', path: 'C:/a.odpad', title: 'a', dirty: false, can_undo: true, can_redo: false, seq: 99, warnings: [] };
        }
        if (cmd === 'selector_tools') return cardTool ? [cardTool] : sceneTool ? [sceneTool] : sel.tools;
        if (cmd === 'selector_scene') { window.__sceneCalls.push(args); if (window.__sceneFail) throw window.__sceneFail; return scenes[args.path] ?? null; }
        if (cmd === 'selector_figure') return figures[args.tool] ?? null; // 계산 도구 구조 그림(R-toolfigs): 도구 → figure.json 글
        if (cmd === 'pack_list') return window.__packs ?? [];
        // 내 선정기(W7-12 L5b): 시험이 __mysel* 로 정한 응답을 돌려준다. mysel_open·run 은 뒤쪽처럼 엔진 응답 글이다.
        if (cmd === 'mysel_list') return window.__myselList ?? { items: [], errors: [] };
        if (cmd === 'mysel_open') return JSON.stringify(window.__myselOpen);
        if (cmd === 'mysel_run') return JSON.stringify(window.__myselRun);
        if (cmd === 'mysel_import') return args.replace ? window.__myselDone : window.__myselImport;
        if (cmd === 'mysel_save') return typeof window.__myselSave === 'function' ? window.__myselSave(args) : window.__myselSave;
        // 서식·예제에서 새 문서(W8-9 X11): 복사해 연 문서는 실제 Rust 처럼 열기 대기열로 온다(경로 없음·수정 안 됨, 서식은 제목이 있다).
        if (cmd === 'template_list') return window.__templateList ?? { templates: [], examples: [] };
        if (cmd === 'template_open') { const id = 'd' + (++window.__n); queue.push({ opened: { id, path: null, title: args.kind === 'template' ? '서식 제목' : '', regions: [], results: {}, warnings: [], dirty: false } }); return { id }; }
        // 라이브러리 폴더 열기(W7-9 LB4): 실제 Rust 는 폴더를 만들고 탐색기로 열고 경로를 돌려준다 — 시험은 정해 둔 경로(__libraryDir)나 오류(__libraryFail)를 준다.
        if (cmd === 'library_dir_open') { if (window.__libraryFail) throw window.__libraryFail; return window.__libraryDir ?? 'C:/데이터/library'; }
        if (cmd === 'dialog_pick') return window.__pickTo ?? null;
        // 그림 영역(imgver): 고른 파일은 자산 id 하나가 되고, 읽기는 PNG 바이트를 준다. 시험이 __imageId·__png 를 정한다.
        if (cmd === 'image_import') return { asset_id: window.__imageId };
        if (cmd === 'image_load') return new Uint8Array(window.__png);
        if (cmd === 'doc_new') return { id: 'd' + (++window.__n), path: null, title: '', regions: [], results: {}, warnings: [] };
        if (cmd === 'ui_state_load') return window.__uiState ?? null;
        if (cmd === 'doc_summary') return window.__summaryReply ?? null;
        if (cmd === 'ui_state_save') { window.__uiSaved = args.text; return null; }
        if (cmd === 'doc_undo' && window.__undoView) return window.__undoView;
        if (cmd === 'calc_now') return update(['m1', 't1'], []); // 계산 제어(P6): 바뀐 것 없는 응답
        // 값 고정(W4-8): Rust 는 그 영역의 식을 숫자 리터럴로 바꾼 편집 응답을 준다. 문서 내보내기(W7-8)·csv 가져오기(W7-6)는 고른 경로만 되돌려 준다.
        if (cmd === 'calc_capture') return update(['m1', 't1'], [{ section: 's', id: args.region, kind: 'math', source: 'x := 2', latex: 'x := 2' }]);
        if (cmd === 'doc_export') return { path: args.path, format: args.format, bytes: 12, skipped: [] };
        if (cmd === 'csv_to_table') return update(['m1', 't1'], []);
        if (cmd === 'table_to_csv') return { path: 'out.csv', rows: 1, columns: 1, replaced: false };
        if (cmd === 'doc_latex_to_text') {
          if (window.__failLatex) throw '수식을 패드 글로 바꾸지 못했습니다: 목록 밖';
          const source = 'T(' + args.latex + ')';
          latexOf[source] = args.latex;
          return source;
        }
        // 시트 편집(W9-1 SH3): Rust sheet::transform 대역 — 시험이 __sheetReply 로 정한 새 spec 을 그대로 돌려준다(참조 조정은 Rust 시험이 본다).
        if (cmd === 'doc_kind' && args.kind === 'sheet') return { spec: window.__sheetReply };
        if (cmd === 'doc_apply') {
          const op = args.op;
          if (op.op === 'set_source') return update(window.__orderReply ?? ['m1', 't1'], [{ section: 's', id: op.region, kind: 'math', source: op.source, latex: latexOf[op.source], ...window.__sourceViews?.[op.region] }], window.__resultsReply);
          // 키워드 숨김(P6): Rust 는 켜면 접은 식(latex_shown)을 싣고 끄면 싣지 않는다. hide_keywords 는 단추 상태.
          if (op.op === 'set_hide_keywords') return update(['m1', 't1'], [{ section: 's', id: op.region, kind: 'math', source: 'abc', latex: 'abc', hide_keywords: op.on, ...(op.on ? { latex_shown: 'xyz' } : {}) }]);
          if (op.op === 'kind' && op.kind === 'image') return update(['m1', 'i1'], [{ section: 's', id: op.region, kind: 'image', spec: op.spec }]);
          if (op.op === 'kind' && op.kind === 'verify') return update(['m1', 'v1'], [{ section: 's', id: op.region, kind: 'verify', spec: op.spec }], { v1: window.__verifyReply }); // 판정은 Rust 몫 — 시험이 정한 응답을 돌려준다
          if (op.op === 'kind' && op.kind === 'plot') return update(window.__orderReply ?? ['p1', 'd1'], [{ section: 's', id: op.region, kind: 'plot', spec: op.spec }]);
          if (op.op === 'kind' && op.kind === 'sheet') return update(['sh1'], [{ section: 's', id: op.region, kind: 'sheet', spec: op.spec }]);
          if (op.op === 'delete_region') return update(['m1'], []);
          if (op.op === 'set_selector_evidence') {
            if ('used' in op) { if (op.used.length > 1000) throw '쓴 줄이 1000줄을 넘습니다'; window.__ev.used = op.used; }
            if ('reason' in op) window.__ev.reason = op.reason;
            return update(['s1'], [{ section: 's', id: op.region, kind: 'selector', selector: { tool_id: cardTool ? cardTool.id : 'ballscrew', inputs: window.__curInputs, options: {}, selection: null, pins: {}, used: window.__ev.used, reason: window.__ev.reason } }], {});
          }
          if (op.op === 'set_selector' && sceneTool) { // 핀 글(숫자 + 단위)의 숫자가 도구 단위 입력이 된다고 흉내
            const W = parseFloat(op.inputs[0].text);
            const r = ${JSON.stringify(selResultIn('반영됨', {}))};
            return update(['s1', 'm1'], [{ section: 's', id: op.region, kind: 'selector', selector: { tool_id: sceneTool.id, inputs: op.inputs, options: {}, selection: null, pins: {} } }], { [op.region]: { ...r, selector: { ...r.selector, inputs: { W } } } });
          }
          if (op.op === 'set_selector' && cardReplies) {
            const id = JSON.parse(op.inputs.find((i) => i.pin === 'card').text);
            const cardText = op.inputs.find((i) => i.pin === 'card').text;
            if (window.__evCard !== cardText) window.__ev.used = []; // 카드가 바뀌면 Rust 가 쓴 줄을 비운다(선정 이유는 남음)
            window.__evCard = cardText;
            window.__curInputs = op.inputs;
            return update(['s1'], [{ section: 's', id: op.region, kind: 'selector', selector: { tool_id: cardTool.id, inputs: op.inputs, options: {}, selection: null, pins: {}, used: window.__ev.used, reason: window.__ev.reason } }], { [op.region]: cardReplies[id] });
          }
          if (op.op === 'set_selector') return update(['s1'], [{ section: 's', id: op.region, kind: 'selector', selector: { tool_id: 'ballscrew', inputs: op.inputs, options: {}, selection: null, pins: {} } }], { [op.region]: sel.again });
          if (op.op === 'insert_region' && op.kind === 'selector') return update(['s1', 's2'], [{ ...sel.added, selector: { ...sel.added.selector, tool_id: op.tool_id } }], { s2: sel.again });
          if (op.op === 'set_page') return { ...update(['m1', 't1'], []), page: { size: 'A4', orientation: op.orientation, width_mm: op.orientation === 'landscape' ? 297 : 210, height_mm: op.orientation === 'landscape' ? 210 : 297 } };
          // 문서 설정(단위계·계산 옵션·결과 서식·머리글/바닥글): Rust 는 바뀐 설정 전체(settings)를 응답에 싣는다.
          // 대화상자는 저장을 batch 하나로 보낸다. 시험이 __settingsHold 를 정하면 응답을 그때까지 붙잡는다(저장 응답 전에 다시 열기).
          const SETTING_OPS = ['set_units_system', 'set_calc_options', 'set_result_format', 'set_header_footer', 'set_currency', 'set_custom_units'];
          if (SETTING_OPS.includes(op.op) || (op.op === 'batch' && op.ops.every((o) => SETTING_OPS.includes(o.op)))) {
            const st = (window.__settings ||= ${JSON.stringify(doc.settings ?? null)});
            for (const o of op.op === 'batch' ? op.ops : [op]) {
              if (o.op === 'set_units_system') st.units_system = o.system;
              if (o.op === 'set_currency') st.currency = o.currency;
              if (o.op === 'set_custom_units') st.custom_units = o.custom_units;
              if (o.op === 'set_calc_options') for (const k of ['tol', 'ctol']) if (k in o) st[k] = o[k];
              if (o.op === 'set_result_format' && o.region) { st.region_formats ||= {}; if (o.format) st.region_formats[o.region] = o.format; else delete st.region_formats[o.region]; }
              else if (o.op === 'set_result_format') st.result_format = o.format;
              if (o.op === 'set_header_footer') st.header_footer = o.header_footer ? JSON.stringify(o.header_footer) : '';
            }
            const reply = { ...update(['m1', 't1'], []), settings: JSON.parse(JSON.stringify(st)) };
            if (window.__settingsHold) await window.__settingsHold;
            return reply;
          }
          if (op.op === 'set_body') return update(['m1', 't1'], [{ section: 's', id: op.region, kind: 'text', source: '', body: JSON.parse(op.body) }]);
          // 영역 메모·태그: Rust 는 그 영역 View 의 tags·memo 만 바꿔 돌려준다(빈 값이면 키가 없다). 시험이 __metaFail 을 정하면 보호 구역처럼 거절한다.
          if (op.op === 'set_metadata') {
            if (window.__metaFail) throw window.__metaFail;
            const { tags, memo, ...rest } = ${JSON.stringify(doc.regions || [])}.find((r) => r.id === op.region);
            return update(['m1', 't1'], [{ ...rest, ...(op.tags.length ? { tags: op.tags } : {}), ...(op.memo ? { memo: op.memo } : {}) }]);
          }
        }
        return null;
      },
    },
    event: { listen: async (name, fn) => { (window.__listeners ||= {})[name] = fn; return () => {}; } },
    window: { getCurrentWindow: () => ({
      setTitle: async () => {}, destroy: async () => { window.__destroyed = (window.__destroyed || 0) + 1; },
      hide: async () => { window.__hidden = (window.__hidden || 0) + 1; }, show: async () => { window.__shown = (window.__shown || 0) + 1; },
      onCloseRequested: async (cb) => { window.__closeCb = cb; return () => {}; },
      close: async () => { window.__closeRequested = true; await window.__closeCb({ preventDefault() { window.__closePrevented = true; } }); },
      minimize: async () => { window.__minimized = true; },
      isMaximized: async () => !!window.__maximized,
      toggleMaximize: async () => { window.__maximized = !window.__maximized; await window.__resized?.(); },
      onResized: async (cb) => { window.__resized = cb; return () => {}; },
    }) },
  };
})();`;

// ---- CDP ---- (연결·evaluate·until 은 common/cdp.mjs)
const conn = createCdp({ timeoutMs: 10000, untilMs: 10000 });
const { cdp, evaluate, until } = conn;
const calls = () => evaluate('window.__calls');
// 시작할 때 앱이 스스로 부르는 명령(시험이 보는 IPC 가 아니다).
const START_CMDS = new Set(['doc_take_pending', 'perf_enabled', 'selector_tools', 'selector_mech_info', 'selector_figure', 'ui_state_load', 'ui_state_save', 'doc_summary', 'app_colors']);
const cmds = async () => (await calls()).map((c) => c.cmd).filter((c) => !START_CMDS.has(c));

// ---- 입력(spikes/mathlive/run.mjs 와 같은 방식, 신뢰 이벤트) ----
const KEYS = { s: ['KeyS', 83, 0], x: ['KeyX', 88, 0], y: ['KeyY', 89, 0], a: ['KeyA', 65, 0], b: ['KeyB', 66, 0], c: ['KeyC', 67, 0], z: ['KeyZ', 90, 0], m: ['KeyM', 77, 0], '0': ['Digit0', 48, 0], '1': ['Digit1', 49, 0], '2': ['Digit2', 50, 0], '8': ['Digit8', 56, 0], '+': ['Equal', 187, 1] };
async function press({ key, code, vk, mods = 0, text }) {
  await cdp('Input.dispatchKeyEvent', { type: text ? 'keyDown' : 'rawKeyDown', key, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers: mods, text, unmodifiedText: text });
  await cdp('Input.dispatchKeyEvent', { type: 'keyUp', key, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers: mods });
}
const typeChars = async (s) => {
  for (const ch of s) {
    const [code, vk, shift] = KEYS[ch];
    await press({ key: ch, code, vk, mods: shift ? 8 : 0, text: ch });
    await sleep(25);
  }
};
const ctrl = (ch) => press({ key: ch, code: KEYS[ch][0], vk: KEYS[ch][1], mods: 2 });
const enter = () => press({ key: 'Enter', code: 'Enter', vk: 13, text: '\r' });
const esc = () => press({ key: 'Escape', code: 'Escape', vk: 27 });
const quit = () => evaluate('void window.__listeners["tray-quit"]({payload:null}); 0'); // Rust 트레이 "끝내기" 이벤트 흉내(닫기 단추는 숨기기만 한다)
// 2벌식 조합 흉내(ime.mjs 와 같은 방식): 조합 단계는 imeSetComposition, 확정은 insertText.
const compose = (text) => cdp('Input.imeSetComposition', { text, selectionStart: text.length, selectionEnd: text.length });
const commitText = (text) => cdp('Input.insertText', { text });
async function hangul(steps) {
  for (const [kind, t] of steps) {
    await (kind === 'c' ? compose(t) : commitText(t));
    await sleep(25);
  }
}
async function clickOn(selector, offset = null) {
  const original = selector;
  // 가상화·ResizeObserver가 headless에서 늦게 돌 수 있다. 같은 좌표에 대상이 실제로 잡힌 뒤 신뢰 포인터를 보낸다.
  let r = null, previous = null;
  const samples = [];
  const end = Date.now() + 10000;
  while (Date.now() < end) {
    // 크기 변경 직후에는 숨김 계산이 늦게 올 수 있다. 매 probe 에서 실제 보이는 경로를 고른다.
    const command = await evaluate(`(() => { const e = document.querySelector(${JSON.stringify(original)}); return e?.hidden && e.matches('.ribbon-scroll > .ribbon-btn:not(#ribbon-more)') ? e.id : null; })()`);
    if (command) {
      if (await evaluate('document.getElementById("ribbon-more-pop").hidden')) await clickOn('#ribbon-more');
      selector = `#ribbon-more-pop [data-command="${command}"]`;
    } else selector = original;
    // 메뉴 자체가 스크롤될 때도 가려진 항목을 먼저 꺼낸다. hit-test 와 연속 두 번 좌표 일치는 그대로다.
    const probe = `(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return {}; const scroll = e.closest('.ribbon, .menu, #ask .box'); if (scroll && scroll.scrollHeight > scroll.clientHeight) e.scrollIntoView({ block: 'nearest' }); const b = e.getBoundingClientRect(), offset = ${JSON.stringify(offset)}; const x=b.x+(offset?.x ?? b.width/2), y=b.y+(offset?.y ?? Math.min(b.height/2,12)); const hit=document.elementFromPoint(x,y); return { point: x>=b.left && x<b.right && y>=b.top && y<b.bottom && (e===hit || e.contains(hit)) ? {x,y} : null, rect: b.toJSON(), hit: hit?.outerHTML.slice(0,200), scroll: scroll && {id:scroll.id, top:scroll.scrollTop, height:scroll.clientHeight, total:scroll.scrollHeight}, menus: [...document.querySelectorAll('.menu')].map(m=>({id:m.id,hidden:m.hidden,rect:m.getBoundingClientRect().toJSON()})) }; })()`;
    const sample = await evaluate(probe);
    const detail = JSON.stringify(sample);
    if (samples.at(-1) !== detail) { samples.push(detail); if (samples.length > 5) samples.shift(); }
    r = sample.point;
    if (r && previous && r.x === previous.x && r.y === previous.y) break;
    previous = r; r = null; await sleep(100);
  }
  if (!r) throw new Error(`클릭 가능한 위치가 안정되지 않음: ${selector}\n      probe: ${samples.join('\n      probe: ')}`);
  for (const type of ['mousePressed', 'mouseReleased']) await cdp('Input.dispatchMouseEvent', { type, x: r.x, y: r.y, button: 'left', clickCount: 1 });
  await sleep(100);
}

// 배경 설정(카드 바탕 한 줄, R0645)은 설정 상자를 열어 저장만 눌러 본다.
async function saveBackground() {
  await clickOn('#background-settings');
  await until('배경 설정 열림', '!document.getElementById("ask").hidden && !!document.querySelector(".set-bg-card")');
  await clickOn('#ask-buttons button:first-child');
  await until('배경 설정 저장·적용', `document.getElementById('ask').hidden`);
  ok(await evaluate(`(() => {
    const b = document.getElementById('background-settings');
    return b.getAttribute('aria-expanded') === 'false' && !b.hasAttribute('aria-pressed') && b.dataset.active !== 'true' && getComputedStyle(b, '::before').content === 'none';
  })()`), '저장 뒤 배경 설정 단추는 펼침·눌림 강조 없음');
}

// 사례마다 Edge 를 새로 띄운다(창 없는 모드 rAF 지연, spikes/mathlive/run.mjs 104줄). 끝나면 자기가 띄운 PID 만 끈다.
async function withBrowser(fn, { doc = summary, count = 2, nativeFrame = true, webgl = false, early = '' } = {}) {
  await mkdir(SCRATCH, { recursive: true });
  const profileDir = await mkdtemp(join(SCRATCH, 'smoke-'));
  const edge = spawn(EDGE, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profileDir}`, '--no-first-run', '--password-store=basic', '--window-size=1200,800',
    ...(process.env.SMOKE_NO_SANDBOX === '1' ? ['--no-sandbox'] : []),
    ...(webgl ? ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] : []), // 3D 도식: GPU 없는 헤드리스 PC 에서도 소프트웨어 WebGL 로
    '--disable-renderer-backgrounding', '--disable-background-timer-throttling', '--disable-backgrounding-occluded-windows', 'about:blank'], { stdio: 'ignore' });
  let gone = null;
  edge.once('exit', (code, signal) => { gone = code ?? signal ?? '종료'; });
  conn.events.length = 0;
  try {
    // Edge 가 포트를 늦게 열거나 page 대상이 늦게 생기면 부하 때 비어 있다 — 상한 안에서 다시 묻는다.
    const lookup = async (what, ms, probe) => {
      const end = Date.now() + ms;
      let last = '응답 없음';
      while (Date.now() < end) {
        if (gone !== null) throw new Error(`Edge 가 ${what} 전에 종료(코드 ${gone})`);
        try { const v = await probe(); if (v) return v; last = '조건 미충족'; } catch (e) { last = e.message; }
        await sleep(100);
      }
      throw new Error(`Edge ${what} 를 ${ms} ms 안에 못 얻음(마지막: ${last})`);
    };
    // 포트는 Edge 가 고르고(0) 프로필 폴더 DevToolsActivePort 첫 줄에 적는다 — 미리 정한 포트가 남의 것과 겹칠 일이 없다.
    const port = await lookup('디버그 포트', 20000, async () => (await readFile(join(profileDir, 'DevToolsActivePort'), 'utf8')).split('\n')[0].trim());
    const tgt = await lookup('page 대상', 20000, async () => (await (await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(3000) })).json())
      .find((t) => t.type === 'page' && t.webSocketDebuggerUrl));
    await conn.connect(tgt.webSocketDebuggerUrl);
    await cdp('Runtime.enable');
    await cdp('Log.enable');
    await cdp('Page.enable');
    await cdp('Page.bringToFront');
    await cdp('Emulation.setFocusEmulationEnabled', { enabled: true });
    // OS 환경과 무관하게 재현한다. 앱은 어두운 판 하나라 OS 가 밝아도 같은 화면이다(R0620).
    await cdp('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-color-scheme', value: 'dark' }],
    });
    // 팩 목록은 R0716 ②-C 뒤 표 판(padWbLists.openPacks)이고 질문 창(#ask) 길은 그 모듈이 없을 때만 남는다. 이 파일의 팩 질문 사례(21·23·31·36·15·T1)는 질문 창의 배치·초점을 보는 것이라 모듈이 없는 것처럼 둔다.
    await cdp('Page.addScriptToEvaluateOnNewDocument', { source: "Object.defineProperty(window, 'padWbLists', { configurable: true, get: () => undefined, set() {} });" });
    if (early) await cdp('Page.addScriptToEvaluateOnNewDocument', { source: early }); // 앱 초기화 스크립트(pad-plugin 이 싣는 시작 테마 글)는 대역보다 먼저, 문서가 그려지기 전에 돈다
    // 4000영역 같은 큰 문서가 든 글을 한글·영문이 섞인 채 보내면 리눅스 헤드리스 크롬 157 의 이 CDP 처리가 글자 수에 비해 크게 느려져(300k 글자 약 6 s, 1.6 MB 는 10 s 넘게 응답 없음)
    // 시간 초과가 난다. ASCII 만 있는 글은 3 MB 도 50 ms 라서 ASCII 외 글자를 \uXXXX 로 바꿔 보낸다(문자열·정규식·주석 안에서 뜻이 같다).
    await cdp('Page.addScriptToEvaluateOnNewDocument', { source: mock(doc).replace(/[^\x00-\x7f]/g, (c) => '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0')) });
    if (!nativeFrame) {
      // 웹판 틀 시험: 일반 script(titlebar.js)에는 창 API가 없다. 파싱 뒤 app.js(모듈)에만 IPC 대역을 돌려준다.
      await cdp('Page.addScriptToEvaluateOnNewDocument', { source: `(() => {
        const api = window.__TAURI__.window;
        delete window.__TAURI__.window;
        document.addEventListener('readystatechange', () => {
          if (document.readyState === 'interactive') window.__TAURI__.window = api;
        });
      })()` });
    }
    await cdp('Page.navigate', { url: `http://127.0.0.1:${httpPort}/index.html` });
    await until('문서 그리기', `document.querySelectorAll("#regions .region").length === ${count}`);
    return await fn();
  } finally {
    if (conn.isOpen) await cdp('Browser.close').catch(() => {});
    conn.close();
    // 자식(렌더러 등)까지 이 PID 트리만 끈다. 먼저 끝났어도 자식이 남을 수 있어 윈도에서는 taskkill 을 늘 돌린다(그 밖의 OS 는 아래 edge.kill).
    const killed = process.platform === 'win32' ? new Promise((r) => spawn('taskkill', ['/T', '/F', '/PID', String(edge.pid)], { stdio: 'ignore' }).once('exit', r)) : Promise.resolve();
    await Promise.race([killed, sleep(5000)]);
    if (gone === null) edge.kill();
    for (let i = 0; i < 50 && gone === null; i++) await sleep(100);
    await sleep(300);
    await rm(profileDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }).catch((e) => console.warn('임시 폴더 못 지움', profileDir, e.message));
  }
}

const problems = () => {
  const out = [];
  for (const m of conn.events) {
    if (m.method === 'Runtime.exceptionThrown') out.push(`예외: ${m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text}`);
    if (m.method === 'Log.entryAdded' && ['error', 'warning'].includes(m.params.entry.level) && !m.params.entry.text.includes('willReadFrequently')) out.push(`로그: ${m.params.entry.text} ${m.params.entry.url ?? ''}`);
    if (m.method === 'Runtime.consoleAPICalled' && m.params.type === 'error') out.push(`console.error: ${m.params.args.map((a) => a.value ?? a.description).join(' ')}`);
  }
  return out;
};
const ok = (cond, msg) => { if (!cond) throw new Error(msg); };
const sel = { stat: '#regions .mathview', field: 'math-field', text: '.ProseMirror' };
const openField = async () => {
  await clickOn(sel.stat);
  await until('수식칸', '!!document.querySelector("math-field")');
  await until('수식칸 포커스', 'document.activeElement?.tagName === "MATH-FIELD"');
};
const selectAll = async () => { await press({ key: 'a', code: 'KeyA', vk: 65, mods: 2 }); await sleep(50); };

async function badField() {
  await evaluate('window.__failLatex = true');
  await openField();
  await selectAll();
  await typeChars('x');
  await enter();
  await until('빨간 밑줄', 'document.querySelector("math-field")?.className === "bad"');
  ok((await evaluate('document.querySelector("#regions .note")?.textContent')).includes('바꾸지 못했습니다'), '오류 글 없음');
  ok((await cmds()).join() === 'doc_latex_to_text', 'Enter 한 번이 변환 한 번이 아님');
}

const CASES = [
  // P2-X5 한 줄 시나리오: 메모·태그 표시/읽기 전용 → 키보드·맥락 메뉴 → 글 링크 넣기·지우기·제목 따라가기.
  ['45 X5 메모·태그·문서 안 링크: 키보드·맥락 메뉴·제목 초점·CSP·테마', () => withBrowser(async () => {
    // 실제 앱 연결(app.js 의 memoUI)만 쓴다: 띠는 nameRows 가 그리고, 저장은 기존 편집 대기열의 set_metadata op 다.
    ok(await evaluate(`document.querySelector('.memo-band').textContent.includes('<검토 메모>') && document.querySelector('.memo-band').textContent.includes('승인 전')`), '메모·태그 원문 표시');
    await evaluate(`document.querySelector('.ProseMirror').focus()`);
    await press({key:'m',code:'KeyM',vk:77,mods:3}); // Ctrl+Alt+M
    await until('메모·태그 대화상자', '!!document.querySelector("dialog[open] textarea")');
    ok(await evaluate(`!document.querySelector('dialog textarea').readOnly && [...document.querySelectorAll('dialog button')].filter(b => b.textContent.includes('적용') || b.textContent.includes('지우기')).every(b => !b.disabled)`), '저장 길이 있어 쓸 수 있음');
    // 거절(보호 구역 같은 Rust 오류): 대화상자가 열린 채 이유를 보이고 영역 띠는 그대로다.
    await evaluate(`window.__metaFail = '보호된 구역(s)은 고칠 수 없습니다'; document.querySelector('dialog textarea').value = '거절될 메모'`);
    await press({key:'Enter',code:'Enter',vk:13,mods:2}); // Ctrl+Enter
    await until('거절 안내', `document.querySelector('dialog[open] [role=status]').textContent.includes('적용하지 못했습니다')`);
    ok(await evaluate(`!!document.querySelector('dialog[open]') && !document.querySelector('.memo-band').textContent.includes('거절될 메모') && Array.from(document.querySelectorAll('.otoast-text'), (e) => e.textContent).join(' ').includes('보호된 구역')`), '거절은 이유를 알리고 View 를 바꾸지 않음');
    // 성공: 메모를 고쳐 적용하면 set_metadata 한 줄이 가고 응답의 View 로 띠가 바뀐다.
    await evaluate(`window.__metaFail = null; window.__calls.length = 0; document.querySelector('dialog textarea').value = '고친 메모\\n둘째 줄'; document.querySelectorAll('dialog textarea')[1].value = '확인\\n검토\\n확인'`);
    await press({key:'Enter',code:'Enter',vk:13,mods:2});
    await until('set_metadata 저장', `window.__calls.some(c => c.cmd === 'doc_apply' && c.args.op.op === 'set_metadata')`);
    await until('띠 갱신', `document.querySelector('[data-region-id="t1"] .memo-band').textContent.includes('고친 메모')`);
    const saved = (await calls()).find(c => c.cmd === 'doc_apply').args.op;
    ok(saved.region === 't1' && saved.memo === '고친 메모\n둘째 줄' && JSON.stringify(saved.tags) === JSON.stringify(['확인', '검토']), `op 모양(포커스가 있던 글 영역, 태그는 한 줄 하나·중복 제거): ${JSON.stringify(saved)}`);
    ok(await evaluate(`!document.querySelector('dialog[open]')`), '적용하면 대화상자가 닫힘');
    await evaluate('window.__calls.length = 0');
    await evaluate(`document.querySelector('.ProseMirror').focus()`);
    await press({key:'F10',code:'F10',vk:121,mods:8}); // Shift+F10
    await until('맥락 메뉴', `!!document.querySelector('dialog[open]')`);
    ok(await evaluate(`document.querySelector('dialog').textContent.includes('메모·태그')`), '키보드 맥락 메뉴');
    await esc();
    await clickOn('.ProseMirror a');
    ok(await evaluate(`document.activeElement.tagName === 'H2'`), '클릭으로 정확한 제목 초점');
    await evaluate(`(() => { const a = document.querySelector('.ProseMirror a'); a.parentElement.focus(); document.getSelection().collapse(a.firstChild, 1); })()`);
    await evaluate('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
    await press({key:'Enter',code:'Enter',vk:13,mods:1}); // Alt+Enter
    ok(await evaluate(`document.activeElement.tagName === 'H2'`), '키보드로 제목 따라가기');
    await evaluate(`(() => { const pm = document.querySelector('.ProseMirror'), t = pm.lastElementChild.firstChild; pm.focus(); document.getSelection().setBaseAndExtent(t, 0, t, t.length); })()`);
    await evaluate('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
    await press({key:'L',code:'KeyL',vk:76,mods:10}); // Ctrl+Shift+L
    await until('링크 목적지 선택', `!!document.querySelector('dialog[open] select')`);
    await evaluate(`document.querySelector('dialog select').value = '#t1?heading=0'`);
    await enter();
    await until('새 링크 적용', `document.querySelectorAll('.ProseMirror a').length === 2`);
    await press({key:'L',code:'KeyL',vk:76,mods:10});
    await until('링크 지우기 선택', `!!document.querySelector('dialog[open] select')`);
    await press({key:'Tab',code:'Tab',vk:9}); await press({key:'Tab',code:'Tab',vk:9});
    ok(await evaluate(`document.activeElement.textContent === '링크 지우기'`), 'Tab으로 링크 지우기');
    await enter();
    await until('링크 지워짐', `document.querySelectorAll('.ProseMirror a').length === 1`);
    await clickOn('#add-open'); await esc();
    await until('set_body 저장', `window.__calls.some(c => c.cmd === 'doc_apply' && c.args.op.op === 'set_body')`);
    ok((await calls()).filter(c => c.cmd === 'doc_apply').every(c => c.args.op.op === 'set_body'), '메모 저장 뒤 글 확정은 기존 set_body만 사용');
    for (const theme of ['dark']) {
      await writeFile(join(SCRATCH, `memo-links-${theme}.png`), Buffer.from((await cdp('Page.captureScreenshot', {format:'png'})).data, 'base64'));
      // 출처: WCAG 2.2 SC 1.4.3, contrast ratio·relative luminance 정의(2026-10-04 판, 2026-11-13 확인).
      // https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html#dfn-relative-luminance
      ok(await evaluate(`(() => {
        const band = document.querySelector('.memo-band'), a = document.querySelector('.ProseMirror a');
        const rgb = s => s.match(/[\\d.]+/g).slice(0,3).map(Number).map(x => { x /= 255; return x <= .04045 ? x / 12.92 : ((x + .055) / 1.055) ** 2.4; });
        const lum = s => { const c = rgb(s); return .2126*c[0]+.7152*c[1]+.0722*c[2]; };
        const ratio = (fg, bg) => (Math.max(lum(fg),lum(bg))+.05)/(Math.min(lum(fg),lum(bg))+.05);
        return ratio(getComputedStyle(band).color, getComputedStyle(band).backgroundColor) >= 4.5 &&
          ratio(getComputedStyle(a).color, getComputedStyle(document.body).backgroundColor) >= 4.5;
      })()`), theme + ' 글·링크 대비 4.5:1');
    }
    ok(problems().length === 0, problems().join(' | '));
    ok(await evaluate('window.__csp.length === 0'), 'CSP 위반 없음');
  }, {doc: {...summary, regions: [{ ...mview('m1', 'a', 'a'), tags: ['검토', '승인 전'], memo: '<검토 메모>\n근거 확인' }, tview('t1', {type:'doc',content:[
    {type:'heading',attrs:{level:2},content:[{type:'text',text:'검토 제목'}]},
    {type:'paragraph',content:[{type:'text',text:'제목으로 가기',marks:[{type:'link',attrs:{href:'#t1?heading=0'}}]}]},
    para('새 링크'),
  ]})]}})],
  ['44 W6-6 수식: 단축키·연산자 줄나눔·라벨 7종·Word MathML 복사 뒤 원문·확정 불변', () => withBrowser(async () => {
    await openField();
    await evaluate(`(() => {
      const f = document.querySelector('math-field');
      f.value = 'x+2-3'; f.selection = { ranges: [[0, 1]] };
      window.__mathBefore = f.value;
      window.__calls.length = 0;
    })()`);
    await press({ key: 'Enter', code: 'Enter', vk: 13, mods: 10 });
    await until('연산자 표시 3줄', 'document.querySelectorAll(".pad-math-preview .pad-math-line").length === 3');
    for (const label of ['variable', 'unit', 'constant', 'function', 'system', 'keyword', 'automatic']) {
      await press({ key: 'q', code: 'KeyQ', vk: 81, mods: 2 });
      ok(await evaluate(`!!document.querySelector('.pad-math-preview .pad-label-${label}')`), `라벨 ${label} 조판`);
      ok(await evaluate('document.querySelector("math-field").value === window.__mathBefore && window.__calls.length === 0'), `라벨 ${label}: 원문·op 불변`);
    }
    ok(await evaluate(`(() => {
      const f = document.querySelector('math-field');
      return ['pad-shortcuts', 'pad-wrap', 'pad-labels', 'pad-copy-word'].every(id => f.menuItems.some(m => m.id === id));
    })()`), '메뉴에 단축키·줄나눔·라벨·복사');
    // OS 클립보드 권한과 별개로 실제 MathLive 변환 결과·웹 형식 한 항목을 검사한다.
    await evaluate(`(() => {
      navigator.clipboard.write = async items => {
        window.__wordClipboard = await Promise.all(items.map(async item => Object.fromEntries(await Promise.all(item.types.map(async type => [type, await (await item.getType(type)).text()])))));
      };
    })()`);
    await press({ key: 'C', code: 'KeyC', vk: 67, mods: 10 });
    await until('Word 복사 완료', '!!window.__wordClipboard');
    ok(await evaluate(`(() => {
      const items = window.__wordClipboard, item = items[0];
      const doc = new DOMParser().parseFromString(item['text/html'], 'text/html');
      const math = doc.querySelector('math');
      return items.length === 1 && item['text/plain'] === 'T(' + window.__mathBefore + ')' && math?.namespaceURI === 'http://www.w3.org/1998/Math/MathML' && math.querySelector('mi')?.textContent === 'x' && !math.querySelector('merror');
    })()`), '같은 ClipboardItem: 패드 원문 + Word용 MathML HTML');
    ok(await evaluate('document.querySelector("math-field").value === window.__mathBefore && !window.__calls.some(c => c.cmd === "doc_apply")'), '복사 뒤 원문·저장 op 불변');
    // 패드 사용자 매크로도 실제 MathLive 의 MathML 내보내기를 거친다.
    for (const [latex, tokens] of [
      [String.raw`a\pbeq b`, ['a', '=', 'b']],
      [String.raw`a\mathrel{\coloneq}b`, ['a', '≔', 'b']],
      [String.raw`x \coloneq 1`, ['x', '≔', '1']],
      [String.raw`x\equiv 1`, ['x', '≡', '1']],
      ['x=', ['x', '=']],
      [String.raw`i\mathrel{\coloneq}1,3..9`, ['i', '≔', '1', ',', '3..9']],
      [String.raw`\ptr{M}`, ['M', 'T']],
      [String.raw`\pidx{v}{2}`, ['v', '[', '2', ']']],
      [String.raw`2\pto\mathrm{mm}`, ['2', 'to', 'mm']],
      [String.raw`\pnum{1e-3}`, ['1', 'e', '−', '3']],
      [String.raw`\operatorname{unit}\;\mathrm{u}\mathrel{\coloneq}2\mathrm{m}`, ['unit', 'u', '≔', '2', 'm']],
      [String.raw`x\to 1`, ['x', '→', '1']],
      [String.raw`a\cdot b\times c`, ['a', '⋅', 'b', '×', 'c']],
      [String.raw`a\ne b\le c\ge d`, ['a', '≠', 'b', '≤', 'c', '≥', 'd']],
      [String.raw`\lnot a\land b\lor c\veebar d`, ['¬', 'a', '∧', 'b', '∨', 'c', '⊻', 'd']],
      [String.raw`\frac{1}{2}+\sqrt{4}`, ['1', '2', '+', '4']],
      [String.raw`\sum_{i=1}^{3}i+\prod_{j=1}^{2}j`, ['∑', 'i', '=', '1', '3', '∏', 'j', '2']],
    ]) {
      const result = await evaluate(`(async () => {
        const f = document.querySelector('math-field'), old = f.value;
        f.value = ${JSON.stringify(latex)};
        const beforeCopy = f.value;
        window.__macroExpanded = f.getValue('latex-expanded');
        try { await window.padMath.copyWord(f); }
        catch (e) { throw new Error(${JSON.stringify(latex)} + ': ' + e.message + ' / ' + f.getValue('math-ml') + ' / expanded: ' + f.getValue('latex-expanded')); }
        const text = window.__wordClipboard[0]['text/html'];
        if (f.value !== beforeCopy || window.__wordClipboard[0]['text/plain'] !== 'T(' + beforeCopy + ')') throw new Error('복사 뒤 원문/plain 변경');
        f.value = old;
        return text;
      })()`);
      ok(!result.includes('merror') && !result.includes('Unknown'), `${latex}: 매크로가 MathML로 조판됨`);
      ok(await evaluate(`(() => { const d = new DOMParser().parseFromString(${JSON.stringify(result)}, 'text/html'); return ${JSON.stringify(tokens)}.every(t => d.querySelector('math').textContent.normalize('NFKC').includes(t)); })()`), `${latex}: 매크로 내용 보존 / ${result} / expanded: ${await evaluate('window.__macroExpanded')}`);
      if (tokens.includes('≔')) ok(await evaluate(`(() => { const d = new DOMParser().parseFromString(${JSON.stringify(result)}, 'text/html'); return [...d.querySelectorAll('math mo')].some(m => m.textContent === '≔'); })()`), `${latex}: U+2254 mo 보존`);
    }
    // 어두운 판 토큰 스타일로 캡처한다. 화면 위 창은 띄우지 않는다.
    await evaluate(`document.querySelector('math-field').menuItems.find(m => m.id === 'pad-wrap').onMenuSelect()`);
    await evaluate(`document.querySelector('math-field').menuItems.find(m => m.id === 'pad-wrap').onMenuSelect()`);
    const shot = await cdp('Page.captureScreenshot', { format: 'png' });
    await writeFile(join(SCRATCH, `math-editor.png`), Buffer.from(shot.data, 'base64'));
    ok((await evaluate('window.__csp')).length === 0, '새 수식 표시 CSP 위반 없음');
  })],
  ['39 왼쪽 띠: 모든 명령 아이콘 단추·눌림·여닫기·단축키·480/800/1280 넘침·판 불투명·인쇄 숨김', () => withBrowser(async () => {
    const ids = ['new', 'open', 'save', 'undo', 'redo', 'add-open', 'find-open', 'pack-list', 'pack-import', 'styles-open', 'docopts-open', 'page', 'pdf', 'ribbon-more', 'background-settings', 'close'];
    ok(await evaluate(`JSON.stringify([...document.querySelectorAll('.ribbon button')].map(b => b.id)) === ${JSON.stringify(JSON.stringify(ids))}`), '띠 단추 순서');
    ok(await evaluate(`${JSON.stringify(ids)}.every(id => {
      const b = document.getElementById(id);
      const r = b.getBoundingClientRect();
      return b.title && b.getAttribute('aria-label') && b.querySelector('use') && !b.textContent.trim() && (b.hidden || r.width === 44 && r.height >= 44);
    })`), '띠 단추 전부 아이콘만·이름(title·aria-label)·44px 누름 영역');
    ok(await evaluate(`!document.getElementById('background-toggle')`), '띠에 배경 켬·끔 단추 없음');
    ok(await evaluate(`document.getElementById('add-open').getAttribute('aria-haspopup') === 'menu' && document.getElementById('add-open').getAttribute('aria-expanded') === 'false'`), '메뉴 단추는 aria-haspopup·aria-expanded');
    ok(await evaluate(`!document.getElementById('more-open') && !document.getElementById('more-pop') && !document.querySelector('.cmdrow, #cmds, .fx')`), '옛 더 보기·명령 줄 없음');
    ok(await evaluate(`[...document.querySelectorAll('.topbar button')].every(b => b.closest('#tabs')) && !document.querySelector('.topbar #new')`), '위 줄에는 탭 줄뿐(명령 단추 없음, 창 단추는 따로 .wincontrols)');
    await evaluate(`document.querySelector('.ribbon-scroll').scrollTop = 0`);
    for (const [id, panel, close] of [['find-open','find-bar','find-close']]) {
      for (const width of [480, 800, 1280]) {
        await cdp('Emulation.setDeviceMetricsOverride', { width, height: 800, deviceScaleFactor: 1, mobile: false });
        await clickOn('#' + id);
        await until(id + ' 열림', `!document.getElementById('${panel}').hidden && document.getElementById('${id}').getAttribute('aria-expanded') === 'true'`);
        ok(await evaluate(`(() => {
          const rail = document.querySelector('.ribbon').getBoundingClientRect(), p = document.getElementById('${panel}').getBoundingClientRect();
          const app = document.querySelector('.app'), regions = document.querySelector('#regions');
          return rail.x === 8 && rail.y >= 8 && rail.width === 44 && rail.bottom === innerHeight - 8 && p.left >= rail.right && p.right <= innerWidth &&
            document.documentElement.scrollWidth <= innerWidth && app.scrollWidth <= app.clientWidth && regions.scrollWidth <= regions.clientWidth;
        })()`), `${id} ${width}: 띠 높이(창 아래 8px 띄움)·패널 위치·가로 넘침 0`);
        ok(await evaluate(`getComputedStyle(document.getElementById('${id}'), '::before').backgroundColor !== 'rgba(0, 0, 0, 0)'`), id + ' 눌림 표시');
        await clickOn('#' + id);
        await until(id + ' 다시 누르면 닫힘', `document.getElementById('${panel}').hidden && document.getElementById('${id}').getAttribute('aria-expanded') === 'false'`);
      }
      await clickOn('#' + id); await clickOn('#' + close);
      await until(id + ' 안쪽 닫기 상태', `document.getElementById('${panel}').hidden && document.getElementById('${id}').getAttribute('aria-expanded') === 'false'`);
    }
    // 낮은 창(480×360 을 125 % 확대 = CSS 높이 288)에서도 띠 단추가 띠 밖으로 넘치지 않는다(rv1-w6-rail #4).
    await cdp('Emulation.setDeviceMetricsOverride', { width: 384, height: 288, deviceScaleFactor: 1, mobile: false });
    // CDP 응답 뒤에 오는 resize·Observer를 끝낸 뒤 치수·키 조작을 검사한다.
    await evaluate('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
    ok(await evaluate(`document.documentElement.scrollHeight <= innerHeight && document.querySelector('.ribbon').getBoundingClientRect().bottom <= innerHeight`), '높이 288 에서 세로 넘침 0');
    await until('높이 288 더 보기 표시', `!document.getElementById('ribbon-more').hidden && document.getElementById('pdf').hidden`);
    ok(await evaluate(`['ribbon-more','background-settings','close'].every(id => { const r = document.getElementById(id).getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight && r.width === 44 && r.height >= 44; }) && getComputedStyle(document.querySelector('.ribbon-scroll')).overflowY === 'hidden'`), '높이 288: 더 보기·아래 묶음 보임·위 묶음 숨은 스크롤 없음');
    await clickOn('#ribbon-more');
    ok(await evaluate(`document.querySelectorAll('#ribbon-more-pop [data-command]').length === 12`), '높이 288: 더 보기 항목 12개(R0737 ErgoBot 단추 걷음·5단계 탐색·섹션·속성 단추 걷음)');
    ok(await evaluate(`JSON.stringify([...document.querySelectorAll('#ribbon-more-pop [data-command]')].map(b => b.dataset.command)) === JSON.stringify([...document.querySelectorAll('.ribbon-scroll > button[hidden]')].map(b => b.id))`), '숨긴 명령과 메뉴 항목 순서 일치');
    ok(await evaluate(`(() => { const rail = document.querySelector('.ribbon').getBoundingClientRect(), m = document.getElementById('ribbon-more-pop').getBoundingClientRect(); return m.left >= rail.right && m.top >= 0 && m.bottom <= innerHeight; })()`), '더 보기 메뉴는 띠 오른쪽·창 안');
    await press({ key: 'ArrowDown', code: 'ArrowDown', vk: 40 });
    await esc();
    ok(await evaluate(`document.getElementById('ribbon-more-pop').hidden && document.activeElement.id === 'ribbon-more' && document.getElementById('ribbon-more').getAttribute('aria-expanded') === 'false'`), '더 보기 Esc 닫힘·초점 복귀');
    await evaluate('window.__calls.length = 0; window.__pdfTo = "overflow.pdf"');
    await clickOn('#pdf');
    await until('더 보기 PDF 원래 명령', `window.__calls.some(c => c.cmd === 'doc_print_pdf' && c.args.path === 'overflow.pdf')`);
    ok(await evaluate(`document.getElementById('ribbon-more-pop').hidden`), 'PDF 고르면 더 보기 닫힘');
    await clickOn('#pack-list');
    await until('더 보기 팩 목록 원래 명령', `!document.getElementById('ask').hidden && window.__calls.some(c => c.cmd === 'pack_list')`);
    ok(await evaluate(`document.getElementById('ribbon-more-pop').hidden`), '팩 목록 고르면 더 보기 닫힘');
    await esc();
    await until('팩 목록 닫힘', `document.getElementById('ask').hidden && document.getElementById('ribbon-more-pop').hidden`);
    await clickOn('#ribbon-more');
    await until('바깥 클릭 전 더 보기 열림', `!document.getElementById('ribbon-more-pop').hidden && document.getElementById('ribbon-more').getAttribute('aria-expanded') === 'true'`);
    // 낮은 창의 메뉴는 위 줄 가운데를 덮는다. 메뉴 밖으로 드러난 위 줄 왼쪽 위(둥근 모서리 안쪽)를 실제로 누른다.
    await clickOn('.topbar', { x: 26, y: 4 });
    ok(await evaluate(`document.getElementById('ribbon-more-pop').hidden && document.getElementById('ribbon-more').getAttribute('aria-expanded') === 'false'`), '더 보기 바깥 클릭 닫힘·펼침 상태 해제');
    await cdp('Emulation.setDeviceMetricsOverride', { width: 1280, height: 1000, deviceScaleFactor: 1, mobile: false });
    await until('큰 높이 더 보기 숨김', `document.getElementById('ribbon-more').hidden && [...document.querySelectorAll('.ribbon-scroll > button:not(#ribbon-more)')].every(b => !b.hidden)`);
    await cdp('Emulation.setDeviceMetricsOverride', { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
    for (const id of ['pack-list', 'background-settings']) {
      await clickOn('#' + id);
      await until(id + ' 질문 열림', `!document.getElementById('ask').hidden && document.getElementById('${id}').getAttribute('aria-expanded') === 'true'`);
      ok(await evaluate(`getComputedStyle(document.getElementById('${id}'), '::before').backgroundColor !== 'rgba(0, 0, 0, 0)'`), id + ' 질문 눌림');
      await esc();
      await until(id + ' 닫힘·보이는 여는 단추로 초점 복귀', `document.getElementById('ask').hidden && document.getElementById('${id}').getAttribute('aria-expanded') === 'false' && document.activeElement.id === (document.getElementById('${id}').hidden ? 'ribbon-more' : '${id}')`);
    }
    await press({ key: 'k', code: 'KeyK', vk: 75, mods: 2 });
    await until('Ctrl+K 유지', `document.activeElement.id === 'find-query' && document.getElementById('find-open').getAttribute('aria-expanded') === 'true'`);
    await esc();
    await saveBackground();
    ok(await evaluate(`(() => { const g = (q) => getComputedStyle(document.querySelector(q)).backgroundImage; return ['.ribbon', '.topbar', '#regions'].every((q) => /linear-gradient/.test(g(q)) && !/rgba|\\/ 0\\./.test(g(q))); })()`), '판 불투명: 띠·위 줄·영역·상태 줄이 알파 없는 그라데이션');
    await clickOn('#find-open');
    await until('찾기 열림', `!document.getElementById('find-bar').hidden`);
    ok(await evaluate(`(() => {
      const bar = getComputedStyle(document.getElementById('find-bar')).backgroundImage, top = getComputedStyle(document.querySelector('.topbar')).backgroundImage;
      const q = getComputedStyle(document.getElementById('find-query')).backgroundColor, src = document.querySelector('math-field, .src, .sel-in');
      return bar === top && (!src || q === getComputedStyle(src).backgroundColor);
    })()`), '배경: 찾기 막대도 topbar와 같은 판, 입력칸은 문서 입력칸과 같은 바탕');
    ok(await evaluate(`getComputedStyle(document.documentElement).colorScheme === 'dark'`), '체크박스·검색칸 같은 기본 입력도 어두운 판(color-scheme)');
    await esc();
    await writeFile(join(SCRATCH, 'rail.png'), Buffer.from((await cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
    await cdp('Emulation.setEmulatedMedia', { media: 'print' });
    ok(await evaluate(`getComputedStyle(document.querySelector('.ribbon')).display === 'none' && getComputedStyle(document.querySelector('.app')).paddingLeft === '0px'`), '인쇄에서 띠와 폭 제거');
    await cdp('Emulation.setEmulatedMedia', { media: '' });
    // Tauri의 빈 곳 끌기 속성은 빈 칸에만 붙고 실제 단추·아이콘에는 붙지 않는다.
    ok(await evaluate(`(() => {
      const top = document.querySelector('.ribbon-top');
      top.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
      const b = document.getElementById('find-open');
      b.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
      return top.getBoundingClientRect().height === document.querySelector('.tabrow').getBoundingClientRect().height && top.hasAttribute('data-tauri-drag-region') && !b.hasAttribute('data-tauri-drag-region');
    })()`), '맨 위 칸 높이·끌기 자리');
    ok(problems().length === 0, problems().join(' | '));
    ok((await evaluate('window.__csp')).length === 0, 'CSP 위반 0');
  })],
  ['40 띠 단추 동작: 새 문서·저장·영역 넣기 메뉴·용지·배경 설정이 원래 명령을 부르고, 단축키 Ctrl+S 도 그대로', () => withBrowser(async () => {
    await clickOn('#new');
    await until('새 문서 탭', 'document.querySelectorAll("#tabs .tab").length === 2');
    ok((await cmds()).includes('doc_new'), '새 문서 단추가 doc_new 를 부름');
    // Ctrl+N 은 브라우저(Edge)가 먼저 가로채는 단축키라 CDP 로 못 보낸다 — 같은 길(frame.js bindKeys → 단추 click)을 Ctrl+S 로 본다.
    ok(await evaluate('!document.getElementById("save").disabled'), '문서가 있으면 저장 단추가 켜짐');
    await evaluate('window.__saveClicks = 0; document.getElementById("save").addEventListener("click", () => { window.__saveClicks += 1; })');
    await ctrl('s');
    await until('Ctrl+S 가 저장 단추를 누름', 'window.__saveClicks === 1');
    await clickOn('#add-open');
    await until('영역 넣기 메뉴', '!document.querySelector("#add-pop").hidden && document.getElementById("add-open").getAttribute("aria-expanded") === "true"');
    await evaluate('document.querySelector("#add-pop #add-text").click()');
    await until('영역 넣기 편집', `window.__calls.some((c) => c.cmd === 'doc_apply')`);
    ok(await evaluate('document.querySelector("#add-pop").hidden && document.getElementById("add-open").getAttribute("aria-expanded") === "false"'), '메뉴 항목을 고르면 메뉴가 닫힘');
    await saveBackground();
    ok(problems().length === 0, problems().join(' | '));
  })],
  ['X2 B·D·E: 서식 삭제 뒤 flush 보존, 띠 밖 Esc와 Ctrl+K 초점 갱신', () => withBrowser(async () => {
    await evaluate('document.querySelector(".ProseMirror").focus()');
    await press({ key:'k', code:'KeyK', vk:75, mods:2 });
    await until('찾기 초점', 'document.activeElement.id === "find-query"');
    await commitText('b'); await clickOn('#find-one');
    await until('정규화 본문 다시 싣기', 'document.querySelector(".ProseMirror").textContent === "ac"');
    await esc();
    await press({ key:'k', code:'KeyK', vk:75, mods:2 });
    await until('다시 찾기', 'document.activeElement.id === "find-query"');
    ok(await evaluate('document.querySelector(".ProseMirror").textContent === "ac"'), 'flush 뒤에도 바뀐 글 유지');
    ok((await calls()).filter(c => c.cmd === 'doc_apply' && c.args.op.op === 'set_body').length === 1, '옛 본문을 다시 전송하지 않음');
    await openField();
    await esc();
    ok(await evaluate('!document.querySelector("#find-bar").hidden && !document.querySelector("math-field")'), 'D 수식칸 Esc는 수식칸을 닫고 띠는 유지');
    await openField();
    await press({ key:'k', code:'KeyK', vk:75, mods:2 });
    await until('열린 띠 다시 초점', 'document.activeElement.id === "find-query"');
    await esc();
    await until('E 새 호출 위치로 복귀', 'document.querySelector("#find-bar").hidden && document.activeElement.tagName === "MATH-FIELD"').catch(async e => {
      throw new Error(e.message + ' / ' + await evaluate('document.activeElement.outerHTML.slice(0,250)'));
    });
    ok(problems().filter(m => !m.includes('stopCoalescingUndo')).length === 0, problems().join(' | '));
  }, { doc: { ...summary, regions:[mview('m1','a','a'), tview('t1', { type:'doc', content:[{ type:'paragraph', content:[{type:'text',text:'a'}, {type:'text',text:'b',marks:[{type:'strong'}]}, {type:'text',text:'c'}] }] })] } })],
  ['23 찾기: Ctrl+K → 찾기 → 바꾸기 → Esc, 순환·탐색·질문 글 선택', () => withBrowser(async () => {
    await evaluate('document.querySelector(".ProseMirror").focus()');
    await press({ key: 'k', code: 'KeyK', vk: 75, mods: 2 });
    await until('찾기 띠', '!document.querySelector("#find-bar").hidden && document.activeElement.id === "find-query"');
    await press({ key: 'Tab', code: 'Tab', vk: 9, mods: 2 });
    ok(await evaluate('document.activeElement.id === "find-query"'), 'Ctrl+Tab은 기존 문서 탭 단축키에 맡긴다');
    await commitText('안녕');
    await until('글 일치', 'document.querySelector("#find-count").textContent === "1 / 1개 일치"');
    ok(await evaluate(`(() => {
      const q = document.querySelector('#find-query');
      for (const extra of [{isComposing:true}, {keyCode:229}]) {
        const e = new KeyboardEvent('keydown', {key:'Enter', bubbles:true, cancelable:true, ...extra});
        q.dispatchEvent(e);
        if (!e.defaultPrevented) return false;
      }
      return !window.__calls.some(c => c.cmd === 'doc_apply');
    })()`), 'I 조합 Enter는 기본 실행도 차단');
    await clickOn('#find-replacement'); await commitText('새 글');
    await clickOn('#find-one');
    await until('기존 body op 바꾸기', 'document.querySelector(".ProseMirror").textContent === "새 글"');
    ok((await calls()).filter((c) => c.cmd === 'doc_apply').length === 1, '바꾸기는 op 한 개');
    ok((await calls()).find((c) => c.cmd === 'doc_apply').args.op.op === 'set_body', '기존 set_body 경로');
    await evaluate('document.querySelector("#find-close").focus()');
    await press({ key: 'Tab', code: 'Tab', vk: 9 });
    ok(await evaluate('document.activeElement.id === "find-replacement"'), 'Tab은 띠 안에서 다음 입력으로');
    await evaluate('document.querySelector("#find-sub").focus()');
    await press({ key: 'Tab', code: 'Tab', vk: 9 });
    ok(await evaluate('!document.activeElement.closest("#find-bar")'), 'F 마지막 Tab은 비모달 띠 밖으로');
    await press({ key: 'Tab', code: 'Tab', vk: 9, mods: 8 });
    ok(await evaluate('document.activeElement.id === "find-sub"'), 'Shift+Tab은 띠로 돌아옴');
    await esc();
    ok(await evaluate('document.querySelector("#find-bar").hidden && document.activeElement.classList.contains("ProseMirror")'), 'Esc 원래 글 초점 복귀');

    // 같은 영역 모든 일치는 set_source 하나. 되돌리기 IPC 하나의 이전 View 반영을 확인한다.
    await evaluate(`(() => {
      window.__undoView = { id:'d1', order:['m1','t1'], changed:[{section:'s',id:'m1',kind:'math',source:'a+a',latex:'a+a'}], results:{}, can_undo:false, can_redo:true, dirty:false, focus:null };
    })()`);
    await press({ key: 'k', code: 'KeyK', vk: 75, mods: 2 });
    await commitText('a');
    await until('반복 일치', 'document.querySelector("#find-count").textContent === "1 / 2개 일치"');
    await clickOn('#find-next');
    ok(await evaluate('document.querySelector("#find-count").textContent === "2 / 2개 일치"'), '다음 이동');
    await clickOn('#find-next');
    ok(await evaluate('document.querySelector("#find-count").textContent === "1 / 2개 일치"'), '끝에서 처음');
    await clickOn('#find-replacement'); await selectAll(); await commitText('b');
    await clickOn('#find-all');
    await until('모두 바꾸기', 'window.__calls.some(c => c.cmd === "doc_apply" && c.args.op.source === "b+b")');
    ok((await calls()).filter((c) => c.cmd === 'doc_apply' && c.args.op.op === 'set_source').length === 1, '모두 바꾸기 op 하나');
    // R4: 마우스로 누른 단추가 꺼진 뒤에도 Esc가 띠를 닫고 원래 글로 돌아간다.
    console.log('R4 모두 바꾸기 직후 초점:', await evaluate('document.activeElement.id || document.activeElement.tagName'));
    await esc();
    ok(await evaluate('document.querySelector("#find-bar").hidden && document.activeElement.classList.contains("ProseMirror")'), 'R4 단추 클릭 뒤 Esc: 띠 닫힘·초점 복귀');
    await press({ key: 'k', code: 'KeyK', vk: 75, mods: 2 });
    await until('R4 다시 열기', '!document.querySelector("#find-bar").hidden && document.activeElement.id === "find-query"');
    await evaluate('document.querySelector("#find-case").focus()'); await ctrl('z');
    await until('되돌리기 응답 반영', 'document.querySelector(".mathview")?.textContent.includes("a")');
    ok((await calls()).filter((c) => c.cmd === 'doc_undo').length === 1, 'F 체크 상자 Ctrl+Z는 문서 되돌리기 한 번');
    await esc();

    await press({ key: 'k', code: 'KeyK', vk: 75, mods: 2 });
    for (const theme of ['dark']) {
      await writeFile(join(SCRATCH, `find-${theme}.png`), Buffer.from((await cdp('Page.captureScreenshot', { format:'png' })).data, 'base64'));
      for (const width of [480, 260]) {
        await cdp('Emulation.setDeviceMetricsOverride', { width, height:800, deviceScaleFactor:1, mobile:false });
        await until(`찾기 ${theme} ${width} 가로 넘침 해소`, 'document.documentElement.scrollWidth <= innerWidth');
      }
      await cdp('Emulation.clearDeviceMetricsOverride');
    }
    await esc();
    await clickOn('#find-open');
    await until('띠에서 찾기 초점', 'document.activeElement.id === "find-query" && document.querySelector("#add-pop").hidden');
    await esc();
    ok(await evaluate('document.activeElement.id === (document.getElementById("find-open").hidden ? "ribbon-more" : "find-open")'), '찾기 띠 또는 더 보기로 초점 복귀');
    await clickOn('#pack-list');
    await until('선택할 질문 글', '!document.querySelector("#ask").hidden && !document.querySelector("#ask").getAnimations({ subtree: true }).some((a) => a.playState === "running")'); // 커지며 뜨는 중에 끌면 선택이 비는 때가 있다
    const bounds = await evaluate('(() => { const b=document.querySelector("#ask-text").getBoundingClientRect(); return {x:b.x,y:b.y,w:b.width,h:b.height}; })()');
    await cdp('Input.dispatchMouseEvent', {type:'mousePressed',x:bounds.x+2,y:bounds.y+bounds.h/2,button:'left',clickCount:1});
    await cdp('Input.dispatchMouseEvent', {type:'mouseMoved',x:bounds.x+Math.min(bounds.w-2,150),y:bounds.y+bounds.h/2,button:'left',buttons:1});
    await cdp('Input.dispatchMouseEvent', {type:'mouseReleased',x:bounds.x+Math.min(bounds.w-2,150),y:bounds.y+bounds.h/2,button:'left',clickCount:1});
    ok(await evaluate('getSelection().toString().length > 0 && document.querySelector("#ask").contains(document.activeElement)'), '질문 글 드래그 선택과 안쪽 초점');
    await enter();
    await until('G 질문 글 선택 뒤 첫 Enter로 닫힘', 'document.querySelector("#ask").hidden');
    await clickOn('#pack-list');
    await until('다시 질문', '!document.querySelector("#ask").hidden');
    await evaluate('document.querySelector("#save").focus()');
    ok(await evaluate('document.querySelector("#ask").contains(document.activeElement)'), '질문 밖 초점 차단');
    await esc();
    ok(problems().filter((m) => !m.includes('stopCoalescingUndo')).length === 0, problems().join(' | '));
  }, { doc: { ...summary, regions:[mview('m1','a+a','a+a'), tview('t1',hello)] } })],
  ['22 배경 설정: 카드 바탕 한 줄만(번짐·칸 불투명·테마 칸 없음)·숫자 칸·미닫이·저장 odyssey.pad.card·취소·Esc·재시작·옛 저장값 그대로', () => withBrowser(async () => {
    const OLD = JSON.stringify({ v: 3, skin: 'base', s1: 45, c1: '#ff0000', panel: 40 });
    await evaluate(`localStorage.setItem('odyssey.pad.bg', ${JSON.stringify(OLD)})`);
    await cdp('Page.reload'); await until('다시 열기', 'document.querySelectorAll("#regions .region").length >= 1'); await sleep(200);
    const open = async () => { await clickOn('#background-settings'); await until('배경 설정 열기', '!document.querySelector("#ask").hidden && !!document.querySelector(".bg-settings")'); await sleep(150); };
    const rootVar = (p) => evaluate(`document.documentElement.style.getPropertyValue(${JSON.stringify(p)}) || null`);
    ok(await evaluate('getComputedStyle(document.documentElement).getPropertyValue("--card-op").trim() === "15%"'), '기본 카드 바탕 15%');
    await open();
    ok(await evaluate('document.querySelectorAll(".bg-settings input:not(.pe-check)").length === 2 && document.querySelectorAll(".bg-settings .pe-check").length === 1 && !document.querySelector(".set-bg-on, .set-skin, .set-bg-c1, .set-bg-s1, .set-bg-panel, .set-bg-reset, .bg-switch, .bg-group") && document.querySelector(".set-bg-card").value === "15" && document.querySelector(".set-bg-num-card").value === "15"'), '카드 바탕 한 줄(미닫이·숫자 칸)과 팩 결과 설명 체크 상자(R0749)만, 기본 15');
    ok(await evaluate('[".set-bg-card", ".set-bg-num-card"].every((q) => { const e = document.querySelector(q); return e.min === "0" && e.max === "60" && e.step === "1"; }) && document.querySelector(".set-bg-card").getAttribute("aria-label") === "카드 바탕"'), '범위 0~60·1 단위·이름');
    await evaluate(`(() => { const r = document.querySelector('.set-bg-card'); r.value = '40'; r.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    ok(await evaluate('document.querySelector(".set-bg-num-card").value === "40"') && await rootVar('--card-op') === '40%', '미닫이 → 숫자 칸·미리 보기 40%');
    ok(await evaluate('localStorage.getItem("odyssey.pad.card") === null'), '미리 보기는 저장하지 않음');
    await evaluate(`(() => { const n = document.querySelector('.set-bg-num-card'); n.value = '99'; n.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    ok(await evaluate('document.querySelector(".set-bg-card").value === "60"') && await rootVar('--card-op') === '60%', '숫자 칸 범위 밖(99)은 60 으로 잘라 맞춤');
    await evaluate(`document.querySelector('.set-bg-num-card').dispatchEvent(new Event('change', { bubbles: true }))`);
    ok(await evaluate('document.querySelector(".set-bg-num-card").value === "60"'), '칸을 떠나면 잘라 맞춘 글');
    await writeFile(join(SCRATCH, 'background-settings.png'), Buffer.from((await cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
    await esc(); await until('Esc 닫기', 'document.querySelector("#ask").hidden');
    ok(await rootVar('--card-op') === null && await evaluate('localStorage.getItem("odyssey.pad.card") === null && document.activeElement.id === "background-settings"'), 'Esc 는 열기 전 값(기본)으로 되돌림·저장소 그대로·초점 복귀');
    await open();
    await evaluate(`(() => { const r = document.querySelector('.set-bg-card'); r.value = '30'; r.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    await clickOn('#ask-buttons button:first-child'); await until('저장', 'document.querySelector("#ask").hidden');
    ok(await evaluate('localStorage.getItem("odyssey.pad.card") === "30"') && await rootVar('--card-op') === '30%', '저장하면 odyssey.pad.card = "30"');
    await open();
    await evaluate(`(() => { const r = document.querySelector('.set-bg-card'); r.value = '5'; r.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    await clickOn('#ask-buttons button:last-child'); await until('취소', 'document.querySelector("#ask").hidden');
    ok(await rootVar('--card-op') === '30%' && await evaluate('localStorage.getItem("odyssey.pad.card") === "30"'), '취소는 저장값(30)으로 되돌림');
    await cdp('Page.reload'); await until('재시작', 'document.querySelectorAll("#regions .region").length >= 1'); await sleep(200);
    ok(await rootVar('--card-op') === '30%', '재시작해도 30%');
    ok(await evaluate(`(() => { const c = document.querySelector('#regions .region:not(.section-placed)'); return !c || /0\\.3\\b/.test(getComputedStyle(c).backgroundColor); })()`), '카드 바탕 알파가 30% 로 먹음');
    ok(await evaluate(`localStorage.getItem('odyssey.pad.bg') === ${JSON.stringify(OLD)}`), '옛 번짐 저장값(odyssey.pad.bg)은 읽지도 지우지도 않음');
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  }, {doc: {...selSummary, regions: [...summary.regions, ...selSummary.regions]}, count: 3})],
  ['22b 대표색(R0660): 명령이 값을 주면 변수·큰 도형이 따라가고, 배경 설정에 견본 여덟·고르개·기본값 줄이 있고, 고르면 app_color_set 을 부르고, 어두운 색은 오류 글, 기본값은 원래 모양', () => withBrowser(async () => {
    const rootVar = (p) => evaluate(`document.documentElement.style.getPropertyValue(${JSON.stringify(p)}) || null`);
    const computed = (p) => evaluate(`getComputedStyle(document.documentElement).getPropertyValue(${JSON.stringify(p)}).trim()`);
    await until('시작 때 색 반영', 'document.documentElement.style.getPropertyValue("--acc-mid") === "#ff5c8a"');
    ok(await rootVar('--acc-hi') === '#ff91b0' && await rootVar('--acc-lo') === '#d14b71', '세 점이 따라옴');
    ok(await computed('--primary') === '#ff5c8a', 'primary 는 acc-mid 를 따른다');
    ok(await evaluate('(document.documentElement.style.getPropertyValue("--ghost-img") || "").startsWith("url(\\"data:image/svg+xml,")') && await evaluate('decodeURIComponent(document.documentElement.style.getPropertyValue("--ghost-img")).includes("fill=\'#ff5c8a\'")'), '큰 도형 data URI 가 새 색 svg');
    ok(await evaluate('decodeURIComponent(document.documentElement.style.getPropertyValue("--ghost-img")).includes("linearGradient") && !decodeURIComponent(document.documentElement.style.getPropertyValue("--ghost-img")).includes("#ff8f2e")'), '그 svg 는 실제 ghost.svg 꼴(그라데이션 있음)이고 기본 주황이 안 남음');
    ok(await evaluate('getComputedStyle(document.querySelector("#regions")).backgroundImage.includes("data:image/svg+xml")'), '큰 도형이 본문 바탕에 실제로 깔림(CSP 가 data: 그림을 막지 않음)');
    const ink = await computed('--primary-ink');
    ok(ink.length > 0 && ink !== '#ff5c8a' && ink !== '#ff91b0', `링크 색(--primary-ink)은 덮지 않음: ${ink}`);
    await clickOn('#background-settings'); await until('배경 설정 열기', '!document.querySelector("#ask").hidden && !!document.querySelector(".app-color")');
    ok(await evaluate('document.querySelectorAll(".app-color .ac-sw").length === 8 && !!document.querySelector(".app-color input[type=color]") && document.querySelector(".ac-reset").textContent === "기본값" && document.querySelector(".ac-reset").disabled === false'), '견본 여덟·직접 고르기·기본값(바꾼 색이라 켜짐)');
    ok(await evaluate('document.querySelector(".ac-sw[data-hex=\'#ff5c8a\']").getAttribute("aria-pressed") === "true"'), '지금 색 견본이 눌림 표시');
    await writeFile(join(SCRATCH, 'app-color-settings.png'), Buffer.from((await cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
    await evaluate('window.__calls.length = 0');
    await clickOn('.ac-sw[data-hex="#5ad15a"]');
    await until('고른 색 반영', 'document.documentElement.style.getPropertyValue("--acc-mid") === "#5ad15a"');
    ok((await calls()).filter((c) => c.cmd === 'app_color_set').length === 1 && (await calls()).some((c) => c.cmd === 'app_color_set' && c.args.hex === '#5ad15a'), 'app_color_set 한 번(hex)');
    await evaluate('window.__appColorFail = "더 밝은 색을 골라 주세요"');
    await clickOn('.ac-sw[data-hex="#a7b0bd"]');
    await until('오류 글', 'document.querySelector(".ac-msg").textContent === "더 밝은 색을 골라 주세요"');
    ok(await rootVar('--acc-mid') === '#5ad15a', '거절하면 화면 그대로');
    await evaluate('window.__appColorFail = null');
    await clickOn('.ac-reset');
    await until('기본값', 'document.documentElement.style.getPropertyValue("--acc-mid") === "" && document.documentElement.style.getPropertyValue("--ghost-img") === ""');
    ok(await computed('--acc-mid') === '#ff8f2e' && await computed('--acc-hi') === '#ffba52', '기본값 = deep.css 원래 값으로 돌아감');
    ok(await evaluate('document.querySelector(".ac-reset").disabled === true'), '기본색이면 기본값 단추 꺼짐');
    await esc(); await until('Esc 닫기', 'document.querySelector("#ask").hidden');
    await until('Esc 닫기·초점 복귀', 'document.querySelector("#ask").hidden && document.activeElement.id === "background-settings"');
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  }, { doc: { ...summary, appColors: APP_COLOR_PINK } })],
  ['24 제목 줄: 단추·좁은 폭·많은 탭·닫기 저장 확인', () => withBrowser(async () => {
    ok(await evaluate('document.querySelectorAll(".wc-btn").length === 3'), '창 단추 셋');
    await clickOn('.wc-min');
    ok(await evaluate('window.__minimized'), '최소화 호출');
    await clickOn('.wc-max');
    await until('최대화 상태 반영', 'document.querySelector(".wc-max").getAttribute("aria-label") === "이전 크기로" && document.documentElement.hasAttribute("data-maximized")');
    await clickOn('.wc-max');
    await until('복원 상태 반영', 'document.querySelector(".wc-max").getAttribute("aria-label") === "최대화" && !document.documentElement.hasAttribute("data-maximized")');
    for (let i = 0; i < 9; i++) { await clickOn('#new'); await until('새 탭', `document.querySelectorAll('.tab').length === ${i + 2}`); }
    for (const width of [1280, 800, 480, 260]) {
      await cdp('Emulation.setDeviceMetricsOverride', {width, height: 800, deviceScaleFactor: 1, mobile: false});
      await sleep(100);
      const layout = await evaluate(`(() => {
        const bar = document.querySelector('.wincontrols').getBoundingClientRect(), top = document.querySelector('.topbar').getBoundingClientRect();
        const tabrow = document.querySelector('.tabrow').getBoundingClientRect();
        return {width: innerWidth, scroll: document.documentElement.scrollWidth, bar: bar.left, tab: tabrow.right, height: top.height, buttons: bar.height};
      })()`);
      ok(layout.scroll <= width && layout.tab <= layout.bar && layout.height === 44 && layout.buttons === 44, `${width}px 창 단추 겹침·넘침: ${JSON.stringify(layout)}`);
    }
    // 설치형의 최소 창 너비(tauri.conf.json)는 480. 그 이상에서는 어느 폭에서도 현재 탭이 보이고 탭 줄이 창 단추 앞에서 끝나야 한다.
    for (let width = 480; width <= 1500; width += 8) {
      await cdp('Emulation.setDeviceMetricsOverride', {width, height: 800, deviceScaleFactor: 1, mobile: false});
      await evaluate('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
      const clear = await evaluate(`(() => {
        const rect = sel => document.querySelector(sel).getBoundingClientRect();
        const buttons = rect('.wincontrols'), tabs = rect('#tabs'), active = rect('.tab.on'), row = rect('.tabrow');
        return row.right <= buttons.left && active.right <= tabs.right + 1 && (active.width > tabs.width || active.left >= tabs.left - 1);
      })()`);
      ok(clear, `${width}px 설치형: 탭 줄·창 단추가 겹치거나 현재 탭이 안 보임`);
    }
    await cdp('Emulation.setDeviceMetricsOverride', {width: 1200, height: 800, deviceScaleFactor: 1, mobile: false});
    for (const theme of ['dark']) {
      await sleep(50);
      ok(await evaluate(`getComputedStyle(document.querySelector('.wc-btn')).backgroundColor === 'rgba(0, 0, 0, 0)' && getComputedStyle(document.querySelector('.wc-btn')).color === getComputedStyle(document.querySelector('.tab:not(.on)')).color`), '제목 줄 테마 색·투명 바탕');
      await writeFile(join(SCRATCH, `titlebar-${theme}.png`), Buffer.from((await cdp('Page.captureScreenshot', {format: 'png'})).data, 'base64'));
    }
    // 여러 탭을 돌며 묻는 실제 경로에 필요한 Rust 요약 응답(저장 안 한 문서).
    await evaluate(`window.__summaryReply = ${JSON.stringify({...summary, dirty: true})}`);
    await clickOn('.wc-close');
    ok(await evaluate('window.__closeRequested && window.__closePrevented && window.__hidden === 1 && !window.__destroyed && document.querySelector("#ask").hidden'), '닫기 단추: close-requested 를 막고 숨기기만(질문·종료 없음)');
    await quit();
    await until('트레이 끝내기 저장 질문', '!document.querySelector("#ask").hidden');
    ok(await evaluate('window.__calls.some(c => c.cmd === "reveal_main") && !window.__destroyed'), '숨은 창에서 끝내기 질문이 뜨면 창을 보임');
    await esc();
    ok(await evaluate('!window.__destroyed'), '저장 질문 취소는 창 유지');
    ok(problems().length === 0, problems().join(' | '));
  })],
  ['31 질문 위 창 단추: 배경·팩·복구·저장 질문 중 최소화·최대화·닫기', () => withBrowser(async () => {
    const controls = async (label) => {
      ok(await evaluate(`['.wc-min','.wc-max','.wc-close'].every(s => {
        const el=document.querySelector(s), b=el.getBoundingClientRect();
        return el.contains(document.elementFromPoint(b.x+b.width/2,b.y+b.height/2));
      })`), label + ': 질문 위 창 단추 hit-test');
      await evaluate('window.__minimized = false');
      await clickOn('.wc-min');
      ok(await evaluate('window.__minimized && !document.querySelector("#ask").hidden'), label + ': 최소화');
      const maximized = await evaluate('!!window.__maximized');
      await clickOn('.wc-max');
      ok(await evaluate(`!!window.__maximized !== ${maximized} && !document.querySelector('#ask').hidden`), label + ': 최대화');
    };
    await evaluate(`window.__summaryReply = ${JSON.stringify({...summary, dirty:true})}`);
    for (const [opener, label] of [['#background-settings','배경'], ['#pack-list','팩']]) {
      await clickOn(opener);
      await until(label + ' 질문', '!document.querySelector("#ask").hidden');
      await controls(label);
      await quit();
      await esc();
      await until('이어지는 저장 확인', 'document.querySelector("#ask-text").textContent.includes("저장 안 한 변경")');
      await controls('저장');
      await esc();
      await until('닫기 취소', 'document.querySelector("#ask").hidden');
      ok(await evaluate('!window.__destroyed'), '저장 확인 취소는 창 유지');
    }
    await evaluate(`window.__openTo='recover.odpad'; window.__openResult={recover:{path:'recover.odpad',journal:'j1',applied:1}}`);
    await clickOn('#open');
    await until('복구 질문', 'document.querySelector("#ask-text").textContent.includes("복구할까요?")');
    await controls('복구');
    await quit();
    ok(await evaluate('!window.__destroyed'), '복구 답변 전에 창 유지');
    await clickOn('#ask-buttons button:last-child');
    await until('복구 뒤 저장 확인', 'document.querySelector("#ask-text").textContent.includes("저장 안 한 변경")');
    await esc();
    ok(await evaluate('!window.__destroyed'), '복구 뒤 닫기 취소');
    ok(problems().length === 0, problems().join(' | '));
  }, {doc:{...summary, dirty:true}})],
  ['32 영역 넣기 메뉴가 창 단추보다 위', () => withBrowser(async () => {
    // 낮은 창에서는 메뉴 위치 보정으로 제목 줄과 겹친다. 실제 겹친 픽셀의 대상을 검사한다.
    // 메뉴는 왼쪽 띠 오른쪽에서 열리므로 창 단추와 겹치게 폭을 줄인다.
    await cdp('Emulation.setDeviceMetricsOverride', {width:300,height:160,deviceScaleFactor:1,mobile:false});
    // 기존 높이에서도 더 보기는 보인다. resize가 끝나기 전에 열면 resize 닫기와 경합한다.
    await evaluate('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
    await until('아주 낮은 창 더 보기', '!document.querySelector("#ribbon-more").hidden');
    await evaluate('document.querySelector("#ribbon-more").focus()');
    await press({ key: 'ArrowDown', code: 'ArrowDown', vk: 40 });
    await until('아주 낮은 창 더 보기 메뉴', '!document.querySelector("#ribbon-more-pop").hidden');
    await clickOn('#ribbon-more-pop [data-command="add-open"]');
    await until('영역 넣기 메뉴', '!document.querySelector("#add-pop").hidden');
    const overlap = await evaluate(`(() => {
      const menu=document.querySelector('#add-pop'), controls=document.querySelector('.wincontrols');
      const a=menu.getBoundingClientRect(), b=controls.getBoundingClientRect();
      const left=Math.max(a.left,b.left), right=Math.min(a.right,b.right), top=Math.max(a.top,b.top), bottom=Math.min(a.bottom,b.bottom);
      return {width:right-left,height:bottom-top,menuOnTop:menu.contains(document.elementFromPoint((left+right)/2,(top+bottom)/2))};
    })()`);
    ok(overlap.width > 0 && overlap.height > 0, '메뉴와 창 단추가 실제로 겹치는 시험 배치: ' + JSON.stringify(overlap));
    ok(overlap.menuOnTop, '겹친 영역에서 메뉴를 누를 수 있어야 함');
  })],
  ['33 배경 설정: 글·이름·값·틈 클릭과 Tab 초점 가두기', () => withBrowser(async () => {
    await clickOn('#background-settings');
    await until('배경 질문', '!!document.querySelector(".bg-settings")');
    for (const enabled of [true]) {
      for (const selector of ['.bg-note', '.bg-name', '.bg-knob .bg-unit', '.bg-settings']) {
        await evaluate('document.querySelector("#ask-buttons button").focus()');
        if (selector === '.bg-settings') {
          const point = await evaluate(`(() => {const b=document.querySelector('.bg-settings').getBoundingClientRect(), row=document.querySelector('.bg-knob').getBoundingClientRect();return {x:b.x+b.width/2,y:row.bottom+2}})()`);
          for (const type of ['mousePressed','mouseReleased']) await cdp('Input.dispatchMouseEvent', {type,...point,button:'left',clickCount:1});
        } else await clickOn(selector);
        ok(await evaluate('document.querySelector("#ask").contains(document.activeElement)'), `${selector} 클릭 뒤 초점 (배경 ${enabled})`);
        await press({key:'Tab',code:'Tab',vk:9});
        ok(await evaluate('document.querySelector("#ask").contains(document.activeElement)'), 'Tab 초점 유지');
        await press({key:'Tab',code:'Tab',vk:9,mods:8});
        ok(await evaluate('document.querySelector("#ask").contains(document.activeElement)'), 'Shift+Tab 초점 유지');
      }
    }
    await esc();
    await until('Esc 닫기·초점 복귀', 'document.querySelector("#ask").hidden && document.activeElement.id === "background-settings"');
  })],
  ['34 제목 줄 실제 DOM: 빈 tabrow·띠 맨 위 칸만 끌기, 탭·띠 단추·창 단추 제외', () => withBrowser(async () => {
    for (const [selector, expected] of [['.tabrow',true],['.ribbon-top',true],['.tab .tb',false],['#new',false],['.wc-min',false],['.wc-max',false],['.wc-close',false]]) {
      const point = await evaluate(`(() => {
        const el=document.querySelector(${JSON.stringify(selector)}), b=el.getBoundingClientRect();
        for(let y=b.top+.5;y<b.bottom;y+=.5) for(let x=b.left+.5;x<b.right;x+=.5) {
          if(document.elementFromPoint(x,y)===el) return {x,y};
        }
        return null;
      })()`);
      ok(point, selector + ' 실재하는 빈 곳 또는 단추 표면');
      await evaluate('document.querySelectorAll("[data-tauri-drag-region]").forEach(el=>el.removeAttribute("data-tauri-drag-region"))');
      await cdp('Input.dispatchMouseEvent', {type:'mousePressed',...point,button:'left',clickCount:1});
      ok(await evaluate(`document.querySelector(${JSON.stringify(selector)}).hasAttribute('data-tauri-drag-region') === ${expected}`), selector + ' 끌기 속성');
      ok(await evaluate(`document.querySelectorAll('[data-tauri-drag-region]').length === ${expected ? 1 : 0}`), selector + ' 상위 요소도 끌기 제외');
      // 단추를 실행하지 않고 누르기만 검사한다.
      await cdp('Input.dispatchMouseEvent', {type:'mouseReleased',x:10,y:120,button:'left',clickCount:1});
    }
  })],
  ['35 질문 열기: 열린 메뉴 모두 닫기·뒤 문서 편집 차단', () => withBrowser(async () => {
    await evaluate(`window.__summaryReply = ${JSON.stringify({...summary, dirty:true})}`);
    for (const menu of ['add', 'ctx']) {
      if (menu === 'ctx') {
        const point = await evaluate(`(() => {const b=document.querySelector('.tab .tb').getBoundingClientRect();return {x:b.x+b.width/2,y:b.y+b.height/2}})()`);
        for (const type of ['mousePressed','mouseReleased']) await cdp('Input.dispatchMouseEvent', {type,...point,button:'right',clickCount:1});
      } else await clickOn(`#${menu}-open`);
      await until(menu + ' 메뉴 열림', `!document.querySelector('${menu === 'ctx' ? '#ctx' : '#' + menu + '-pop'}').hidden`);
      const pagePoint = menu === 'add' ? await evaluate(`(() => {const b=document.querySelector('#add-pop .mi:not(:disabled)').getBoundingClientRect();return {x:b.x+b.width/2,y:b.y+b.height/2}})()`) : null;
      await quit(); // 트레이 끝내기 경로: 메뉴를 누르지 않고 질문을 연다.
      await until('저장 질문', '!document.querySelector("#ask").hidden');
      ok(await evaluate(`[...document.querySelectorAll('.menu')].every(e=>e.hidden) && document.getElementById('add-open').getAttribute('aria-expanded')==='false'`), menu + ': 질문이 열린 순간 메뉴·펼침 상태 닫힘');
      const before = (await calls()).filter(c=>c.cmd === 'doc_apply').length;
      if (menu === 'add') for (const type of ['mousePressed','mouseReleased']) await cdp('Input.dispatchMouseEvent', {type,...pagePoint,button:'left',clickCount:1});
      ok((await calls()).filter(c=>c.cmd === 'doc_apply').length === before, menu + ': 옛 메뉴 위치 클릭으로 문서 편집 없음');
      ok(await evaluate('!document.querySelector("#ask").hidden'), '저장 질문 유지');
      await esc();
      await until('질문 취소', 'document.querySelector("#ask").hidden');
    }
    ok(problems().length === 0, problems().join(' | '));
  }, {doc:{...summary, dirty:true}})],
  ['36 낮은 창 질문: 260~480×360에서 창 단추 겹침·상자 넘침 0', () => withBrowser(async () => {
    await evaluate(`window.__packs = Array.from({length:5},(_,i)=>({name:'pack'+i,title:'아주 긴 선정기 팩 이름'.repeat(4)+i,version:'1.0',tools:[],state:'정상',signer:'시험'}))`);
    for (const opener of ['#background-settings', '#pack-list']) {
      await clickOn(opener);
      await until('긴 질문', '!document.querySelector("#ask").hidden');
      const widths = opener === '#pack-list' ? Array.from({length:221},(_,i)=>260+i) : [260,320,360,400,480];
      for (const width of widths) {
        await cdp('Emulation.setDeviceMetricsOverride', {width,height:360,deviceScaleFactor:1,mobile:false});
        const layout = await evaluate(`(() => {
          const box=document.querySelector('#ask .box'), b=box.getBoundingClientRect(), c=document.querySelector('.wincontrols').getBoundingClientRect();
          return {top:b.top,bottom:b.bottom,left:b.left,right:b.right,scroll:box.scrollWidth,client:box.clientWidth,overlap:Math.max(0,Math.min(b.right,c.right)-Math.max(b.left,c.left))*Math.max(0,Math.min(b.bottom,c.bottom)-Math.max(b.top,c.top)),controlsBottom:c.bottom};
        })()`);
        layout.wide = await evaluate(`[...document.querySelectorAll('#ask .box *')].filter(e => e.getBoundingClientRect().right > document.querySelector('#ask .box').getBoundingClientRect().right).map(e => e.className + ':' + Math.round(e.getBoundingClientRect().right)).slice(0,6).join()`);
        ok(layout.overlap === 0 && layout.top >= layout.controlsBottom && layout.bottom <= 360 && layout.left >= 0 && layout.right <= width && layout.scroll <= layout.client, `${opener} ${width}×360 겹침·넘침: ${JSON.stringify(layout)}`);
        if (width === 260 || width === 480) await writeFile(join(SCRATCH, `ask-${opener.slice(1)}-${width}.png`), Buffer.from((await cdp('Page.captureScreenshot', {format:'png'})).data,'base64'));
      }
      console.log(`      ${opener}: ${widths.length}개 폭, 겹침·가로 넘침 0, 상자 창 안`);
      await esc();
    }
    ok(problems().length === 0, problems().join(' | '));
  })],
  ['37 창 단추 마우스: 질문의 원래 초점·Enter 선택 보존', () => withBrowser(async () => {
    await clickOn('#background-settings');
    await until('배경 질문', '!!document.querySelector(".bg-settings")');
    await evaluate(`document.querySelector('.bg-settings input:not(:disabled)').focus(); window.__focusBefore=document.activeElement`);
    for (const control of ['.wc-min','.wc-max']) {
      await clickOn(control);
      ok(await evaluate('document.activeElement === window.__focusBefore'), control + ': 배경 입력 초점 보존');
    }
    await esc();
    await evaluate(`window.__summaryReply = ${JSON.stringify({...summary, dirty:true})}`);
    await quit();
    await until('저장 질문', '!document.querySelector("#ask").hidden');
    await evaluate(`document.querySelector('#ask-buttons button:nth-child(2)').focus(); window.__focusBefore=document.activeElement`);
    ok(await evaluate('document.activeElement.textContent === "버림"'), '버림에 초점');
    for (const control of ['.wc-min','.wc-max','.wc-max']) {
      const before = await evaluate('!!window.__maximized');
      await clickOn(control);
      ok(await evaluate('document.activeElement === window.__focusBefore'), control + ': 버림 초점 보존');
      if (control === '.wc-max') ok(await evaluate(`!!window.__maximized !== ${before}`), '최대화 클릭 실행');
      else ok(await evaluate('window.__minimized'), '최소화 클릭 실행');
    }
    await enter();
    await until('버림 뒤 창 닫힘', 'window.__destroyed === 1');
    ok(!(await calls()).some(c=>['doc_save','doc_save_as','dialog_save'].includes(c.cmd)), 'Enter로 저장하지 않고 버림 실행');
    ok(problems().length === 0, problems().join(' | '));
  }, {doc:{...summary, dirty:true}})],
  ['38 닫기 흐름: 질문 중 X 두 번은 한 번·취소 뒤 재요청 허용', () => withBrowser(async () => {
    await evaluate(`window.__summaryReply = ${JSON.stringify({...summary, dirty:true})}`);
    await evaluate(`window.__saveQuestions=0; new MutationObserver(records=>{if(document.querySelector('#ask-text').textContent.includes('저장 안 한 변경')) window.__saveQuestions+=records.length}).observe(document.querySelector('#ask-text'),{childList:true})`);
    await clickOn('#background-settings');
    await until('배경 질문', '!!document.querySelector(".bg-settings")');
    await quit(); await quit();
    await esc();
    await until('저장 질문 한 번', 'document.querySelector("#ask-text").textContent.includes("저장 안 한 변경")');
    await quit(); await quit();
    await esc();
    await sleep(200); // 질문 대기열의 다음 항목까지 진행시킨 뒤 중복이 없음을 검사한다.
    await until('취소 뒤 두 번째 저장 질문 없음', 'document.querySelector("#ask").hidden && !window.__destroyed');
    ok(await evaluate('window.__saveQuestions === 1'), '저장 질문 하나만 실행');
    await quit();
    await until('취소 뒤 새 저장 질문', '!document.querySelector("#ask").hidden');
    await esc();
    await until('재요청도 취소', 'document.querySelector("#ask").hidden');
    await quit();
    await until('마지막 저장 질문', '!document.querySelector("#ask").hidden');
    await clickOn('#ask-buttons button:nth-child(2)');
    await until('한 번만 종료', 'window.__destroyed === 1');
    ok((await calls()).filter(c=>c.cmd === 'doc_close').length === 1, '문서 닫기도 한 번');
    ok(problems().length === 0, problems().join(' | '));
  }, {doc:{...summary, dirty:true}})],
  ['21 팩 질문: 긴 단추 6개가 800·480·260px 창 안, Tab·Esc·초점 복귀', () => withBrowser(async () => {
    await evaluate(`window.__packs = Array.from({length: 5}, (_, i) => ({name: 'pack' + i, title: '아주 긴 선정기 팩 이름'.repeat(4) + i, version: '1.0', tools: [], state: '정상', signer: '시험'}))`);
    await clickOn('#pack-list');
    await until('팩 질문', '!document.querySelector("#ask").hidden');
    ok(await evaluate('document.activeElement.textContent === "닫기" && document.activeElement.classList.contains("primary")'), '목록 첫 초점·강조는 닫기');
    await enter();
    await until('Enter로 목록 닫힘·보이는 단추로 복귀', 'document.querySelector("#ask").hidden && document.activeElement.id === (document.getElementById("pack-list").hidden ? "ribbon-more" : "pack-list")');
    await enter();
    if (await evaluate('document.getElementById("pack-list").hidden')) {
      await until('Enter로 더 보기 다시 열기', '!document.getElementById("ribbon-more-pop").hidden');
      const packIndex = await evaluate(`[...document.querySelectorAll('#ribbon-more-pop .mi:not(:disabled)')].findIndex(b => b.dataset.command === 'pack-list')`);
      ok(packIndex >= 0, '더 보기에 활성 팩 목록 명령 있음');
      await press({ key: 'Home', code: 'Home', vk: 36 });
      for (let i = 0; i < packIndex; i++) await press({ key: 'ArrowDown', code: 'ArrowDown', vk: 40 });
      ok(await evaluate('document.activeElement.dataset.command === "pack-list"'), '방향키로 팩 목록에 도착');
      await enter();
    }
    await until('Enter로 띠에서 목록 다시 열기', '!document.querySelector("#ask").hidden');
    ok(!(await calls()).some(c => c.cmd === 'pack_remove'), 'Enter 연타로 제거하지 않는다');
    await esc(); // 두 번째 Enter가 띠에서 다시 연 목록을 닫는다.
    await clickOn('#pack-list');
    await until('팩 질문 다시 열기', '!document.querySelector("#ask").hidden');
    for (const width of [800, 480, 260]) {
      await cdp('Emulation.setDeviceMetricsOverride', { width, height: 600, deviceScaleFactor: 1, mobile: false });
      const r = await evaluate(`(() => { const box = document.querySelector('#ask .box'), b = box.getBoundingClientRect(); return {left: b.left, right: b.right, scroll: box.scrollWidth, width: box.clientWidth,
        buttons: [...document.querySelectorAll('#ask-buttons button')].map(e => {const r = e.getBoundingClientRect(); return {left: r.left, right: r.right, top: r.top, bottom: r.bottom, scroll: e.scrollWidth, width: e.clientWidth, text: e.textContent}})} })()`);
      ok(r.left >= 0 && r.right <= width && r.scroll <= r.width, `상자 넘침 ${width}px: ${JSON.stringify(r)}`);
      ok(r.buttons.length === 6 && r.buttons.at(-1).text === '닫기', '단추 6개·닫기 마지막');
      r.buttons.forEach((b, i) => ok(b.left >= r.left && b.right <= r.right && b.scroll <= b.width && (!i || b.top >= r.buttons[i - 1].bottom), `단추 넘침·세로 순서 ${width}px: ${JSON.stringify(b)}`));
      console.log(`      질문 ${width}px: 상자 ${r.left}..${r.right}, 단추 ${r.buttons.length}개, 가로 넘침 0`);
      await evaluate('document.querySelector("#ask-buttons").className = ""');
      ok(await evaluate(`(() => {const box=document.querySelector('#ask .box'),r=box.getBoundingClientRect();return r.left>=0 && r.right<=${width} && box.scrollWidth<=box.clientWidth && [...document.querySelectorAll('#ask-buttons button')].every(b=>b.scrollWidth<=b.clientWidth)})()`), `일반 질문 줄바꿈 ${width}px`);
      await evaluate('document.querySelector("#ask-buttons").className = "stacked"');
    }
    await evaluate('document.querySelector("#ask-buttons button").focus()');
    await press({key: 'Tab', code: 'Tab', vk: 9});
    ok(await evaluate('document.activeElement === document.querySelectorAll("#ask-buttons button")[1]'), 'Tab 단추 순서');
    await cdp('Emulation.setDeviceMetricsOverride', { width: 800, height: 600, deviceScaleFactor: 1, mobile: false });
    await clickOn('#ask-text');
    ok(await evaluate('document.activeElement === document.querySelector("#ask-text")'), '질문 글 클릭 뒤 글 선택용 안쪽 초점');
    for (const type of ['mousePressed', 'mouseReleased']) await cdp('Input.dispatchMouseEvent', { type, x: 30, y: 30, button: 'left', clickCount: 1 });
    ok(await evaluate('document.querySelector("#ask-buttons").contains(document.activeElement)'), '가림막 클릭 뒤 단추 초점 유지');
    await evaluate('document.activeElement.blur()');
    const before = await evaluate('document.querySelector("#regions").textContent');
    const applied = (await calls()).filter(c => c.cmd === 'doc_apply').length;
    await typeChars('x');
    ok(await evaluate('document.activeElement.textContent === "닫기"'), 'BODY 에서 글자를 쳐도 질문 단추로 복귀');
    ok(await evaluate('document.querySelector("#regions").textContent') === before, '뒤 문서에 글자 입력 없음');
    ok((await calls()).filter(c => c.cmd === 'doc_apply').length === applied, '뒤 문서 편집 명령 없음');
    await evaluate('document.activeElement.blur()');
    await press({key: 'Tab', code: 'Tab', vk: 9, mods: 8});
    ok(await evaluate('document.activeElement.textContent === "닫기"'), 'BODY 에서 Shift+Tab 도 질문 안으로');
    await evaluate('document.activeElement.blur()');
    await esc();
    await until('Esc 뒤 보이는 팩 띠 단추 또는 더 보기로 초점 복귀', 'document.querySelector("#ask").hidden && document.activeElement.id === (document.getElementById("pack-list").hidden ? "ribbon-more" : "pack-list")');
    ok(!(await calls()).some(c => c.cmd === 'pack_remove'), 'Esc 에서 팩 제거 호출 없음');
    await evaluate('window.__packs[1].title = window.__packs[0].title');
    await clickOn('#pack-list');
    await until('같은 제목 목록', '!document.querySelector("#ask").hidden');
    await clickOn('#ask-buttons button:nth-child(2)');
    await until('삭제 확인', 'document.querySelector("#ask-text").textContent.includes("팩을 지울까요")');
    ok(await evaluate('document.activeElement.textContent === "취소" && document.activeElement.classList.contains("primary")'), '삭제 확인 첫 초점·강조는 취소');
    await enter();
    ok(!(await calls()).some(c => c.cmd === 'pack_remove'), '확인 질문 Enter 는 취소');
    await clickOn('#pack-list');
    await until('삭제 대상 선택', '!document.querySelector("#ask").hidden');
    await clickOn('#ask-buttons button:nth-child(2)');
    await until('삭제 재확인', 'document.querySelector("#ask-text").textContent.includes("팩을 지울까요")');
    await clickOn('#ask-buttons button:first-child');
    await until('팩 지우기 완료', 'window.__calls.some(c => c.cmd === "pack_remove")');
    ok((await calls()).filter(c => c.cmd === 'pack_remove').at(-1).args.name === 'pack1', '같은 제목 두 번째 팩의 name 으로 제거');
  })],
  ['1 로딩: CSP 아래 오류·위반 0, padMath·padText, 영역 2', () => withBrowser(async () => {
    await sleep(500);
    ok(await evaluate('!!window.padMath && !!window.padText'), 'padMath/padText 없음');
    const csp = await evaluate('window.__csp');
    ok(csp.length === 0, `CSP 위반: ${csp}`);
    const p = problems();
    ok(p.length === 0, p.join(' | '));
    ok(await evaluate('document.querySelectorAll("#regions .region").length') === 2, '영역 수');
    ok(await evaluate('!!document.querySelector("#regions .mathview .ML__latex, #regions .mathview .ML__mathlive")'), '정적 렌더 마크업 없음');
  })],
  ['2 수식: 클릭 → 수식칸 → x+1 Enter → latex_to_text, apply(set_source)', () => withBrowser(async () => {
    await openField();
    await selectAll();
    await typeChars('x+1');
    await enter();
    await until('doc_apply', 'window.__calls.some((c) => c.cmd === "doc_apply")');
    const c = (await calls()).filter((k) => !START_CMDS.has(k.cmd));
    ok(c.map((k) => k.cmd).join() === 'doc_latex_to_text,doc_apply', `IPC 순서: ${c.map((k) => k.cmd)}`);
    ok(c[0].args.latex === 'x+1', `LaTeX: ${c[0].args.latex}`);
    ok(c[1].args.op.op === 'set_source' && c[1].args.op.source === 'T(x+1)', `op: ${JSON.stringify(c[1].args.op)}`);
  })],
  ['3 한글: 수식칸 조합 입력 넓이 → Enter → LaTeX 에 넓이', () => withBrowser(async () => {
    await openField();
    await selectAll();
    await hangul([['c', 'ㄴ'], ['c', '너'], ['c', '널'], ['c', '넓'], ['m', '넓'], ['c', 'ㅇ'], ['c', '이'], ['m', '이']]);
    await enter();
    await until('doc_latex_to_text', 'window.__calls.some((c) => c.cmd === "doc_latex_to_text")');
    const latex = (await calls()).find((k) => k.cmd === 'doc_latex_to_text').args.latex;
    ok(latex.includes('넓이'), `LaTeX 에 넓이 없음: ${JSON.stringify(latex)}`);
  })],
  // 틀린 식을 Enter 로 확정하려다 막힌 상태(빨간 밑줄·오류 글)까지 만든다. 칸은 Enter 와 함께 닫혀 있어 다시 눌러 포커스한다.
  ['4a 틀린 식 Esc: 값 그대로면 Rust 판으로 되돌림(IPC 더 없음)', () => withBrowser(async () => {
    await badField();
    await clickOn(sel.field);
    await until('수식칸 포커스', 'document.activeElement?.tagName === "MATH-FIELD"');
    await esc();
    await until('되돌림', '!document.querySelector("math-field.bad") && !!document.querySelector("#regions .mathview")');
    await sleep(500); // 뒤늦은 IPC 가 있으면 잡으려는 기다림(시간 단언 아님)
    ok((await cmds()).join() === 'doc_latex_to_text', `Esc 버림이 변환을 더 불렀음: ${await cmds()}`);
  })],
  ['4b 틀린 식 Esc: 고쳐 친 뒤 Esc 는 확정 시도(변환 다시)', () => withBrowser(async () => {
    await badField();
    await clickOn(sel.field);
    await until('수식칸 포커스', 'document.activeElement?.tagName === "MATH-FIELD"');
    await typeChars('y'); // input 이 빨간 밑줄을 지운다
    await until('밑줄 지움', '!document.querySelector("math-field.bad")');
    await esc();
    await until('확정 시도', 'window.__calls.filter((c) => c.cmd === "doc_latex_to_text").length === 2');
    ok(!(await cmds()).includes('doc_apply'), '실패한 변환 뒤에 doc_apply 가 감');
  })],
  ['5 글 영역: 영문·한글 조합·굵게 → blur → set_body 한 번', () => withBrowser(async () => {
    await clickOn(sel.text);
    await until('편집기 포커스', 'document.activeElement?.classList.contains("ProseMirror")');
    await press({ key: 'End', code: 'End', vk: 35 });
    await typeChars('abc');
    await ctrl('z'); // 미확정 중 Ctrl+Z 는 편집기 자체가 되돌린다 — IPC 없음
    await sleep(150);
    ok((await cmds()).length === 0, `Ctrl+Z 가 IPC 를 불렀음: ${await cmds()}`);
    await typeChars('abc');
    await hangul([['c', 'ㅇ'], ['c', '아'], ['c', '안'], ['m', '안']]);
    await ctrl('b');
    await typeChars('b');
    await clickOn('.ribbon-top'); // 단추 없는 곳(머리 줄 가운데는 단추가 늘면 단추가 된다)
    await until('set_body', 'window.__calls.some((c) => c.cmd === "doc_apply")');
    await sleep(300);
    const c = (await calls()).filter((k) => !START_CMDS.has(k.cmd));
    ok(c.length === 1 && c[0].cmd === 'doc_apply' && c[0].args.op.op === 'set_body', `IPC: ${JSON.stringify(c.map((k) => k.cmd))}`);
    const body = JSON.parse(c[0].args.op.body);
    const nodes = body.content[0].content;
    ok(nodes.map((n) => n.text).join('') === '안녕abc안b', `글: ${JSON.stringify(nodes)}`);
    ok(nodes.some((n) => n.text === 'b' && n.marks?.some((m) => m.type === 'strong')), `strong 없음: ${JSON.stringify(nodes)}`);
  })],
  ['6 붙여넣기 흉내: 여러 줄 글 → blur → set_body 가 스키마 안', () => withBrowser(async () => {
    await clickOn(sel.text);
    await until('편집기 포커스', 'document.activeElement?.classList.contains("ProseMirror")');
    await cdp('Input.insertText', { text: '첫줄\n둘째줄\n셋째줄' });
    await sleep(150);
    await clickOn('.ribbon-top'); // 단추 없는 곳(머리 줄 가운데는 단추가 늘면 단추가 된다)
    await until('set_body', 'window.__calls.some((c) => c.cmd === "doc_apply")');
    const c = (await calls()).find((k) => k.cmd === 'doc_apply');
    ok(c.args.op.op === 'set_body', 'set_body 아님');
    const body = JSON.parse(c.args.op.body);
    const allowed = new Set(['doc', 'paragraph', 'heading', 'bullet_list', 'ordered_list', 'list_item', 'text']);
    const walk = (n) => { ok(allowed.has(n.type), `스키마 밖 노드: ${n.type}`); (n.content ?? []).forEach(walk); };
    walk(body);
    const text = JSON.stringify(body);
    ok(['첫줄', '둘째줄', '셋째줄'].every((t) => text.includes(t)), `글이 빠짐: ${text}`);
  })],
  ['7 인라인 수식: Ctrl+M → x+1 → Enter 정적 렌더 → 눌러 다시 열고 Esc → blur → set_body 한 번에 math_inline', () => withBrowser(async () => {
    const inner = (what) => `document.querySelector('.ProseMirror .math-inline ${what}')`;
    await clickOn(sel.text);
    await until('편집기 포커스', 'document.activeElement?.classList.contains("ProseMirror")');
    await press({ key: 'End', code: 'End', vk: 35 });
    await ctrl('m');
    await until('노드 안 수식칸 포커스', 'document.activeElement?.tagName === "MATH-FIELD" && !!document.activeElement.closest(".ProseMirror")');
    await typeChars('x+1');
    await enter();
    await until('정적 렌더', `!${inner('math-field')} && !!${inner('.ML__latex, .ML__mathlive')}`);
    await until('글 영역으로 포커스 복귀', 'document.activeElement?.classList.contains("ProseMirror")');
    ok((await cmds()).length === 0, `수식을 닫는 것만으로 IPC 가 감: ${await cmds()}`);
    await clickOn('.ProseMirror .math-inline');
    await until('눌러서 다시 열기', 'document.activeElement?.tagName === "MATH-FIELD"');
    ok(await evaluate('document.activeElement.value') === 'x+1', '다시 열린 칸 값');
    await esc();
    await until('Esc 로 닫기', `!${inner('math-field')} && !!${inner('.ML__latex, .ML__mathlive')}`);
    await clickOn('.ribbon-top');
    await until('set_body', 'window.__calls.some((c) => c.cmd === "doc_apply")');
    await sleep(300);
    const c = (await calls()).filter((k) => !START_CMDS.has(k.cmd));
    ok(c.length === 1 && c[0].args.op.op === 'set_body', `IPC: ${JSON.stringify(c.map((k) => k.cmd))}`);
    const nodes = JSON.parse(c[0].args.op.body).content[0].content;
    ok(nodes.some((n) => n.type === 'math_inline' && n.attrs.latex === 'x+1'), `math_inline 없음: ${JSON.stringify(nodes)}`);
    ok((await evaluate('window.__csp')).length === 0, 'CSP 위반');
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  })],
  ['8 인라인 수식: 빈 채 닫으면 노드가 지워져 글만 남고 확정할 것이 없다', () => withBrowser(async () => {
    await clickOn(sel.text);
    await until('편집기 포커스', 'document.activeElement?.classList.contains("ProseMirror")');
    await ctrl('m');
    await until('노드 안 수식칸', 'document.activeElement?.tagName === "MATH-FIELD"');
    await esc();
    await until('노드 지움', '!document.querySelector(".ProseMirror .math-inline")');
    await clickOn('.ribbon-top');
    await sleep(300);
    ok((await cmds()).length === 0, `지운 뒤 확정이 감: ${await cmds()}`);
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  })],
  ['9 인라인 수식: 칸 안 Ctrl+Z 는 IPC 없이 칸이 받고, 칸이 열린 채 다른 데를 누르면(blur) 반영·확정 set_body 한 번', () => withBrowser(async () => {
    await clickOn(sel.text);
    await until('편집기 포커스', 'document.activeElement?.classList.contains("ProseMirror")');
    await ctrl('m');
    await until('노드 안 수식칸', 'document.activeElement?.tagName === "MATH-FIELD"');
    await typeChars('xy');
    await ctrl('z');
    await sleep(150);
    ok((await cmds()).length === 0, `칸 안 Ctrl+Z 가 IPC 를 불렀음: ${await cmds()}`);
    await typeChars('a');
    await clickOn('.ribbon-top');
    await until('set_body', 'window.__calls.some((c) => c.cmd === "doc_apply")');
    await sleep(300);
    const c = (await calls()).filter((k) => !START_CMDS.has(k.cmd));
    ok(c.length === 1 && c[0].args.op.op === 'set_body', `IPC: ${JSON.stringify(c.map((k) => k.cmd))}`);
    const nodes = JSON.parse(c[0].args.op.body).content[0].content;
    const m = nodes.find((n) => n.type === 'math_inline');
    ok(m && m.attrs.latex.length > 0 && m.attrs.latex.endsWith('a'), `blur 로 닫힌 latex: ${JSON.stringify(nodes)}`);
    ok(await evaluate('!document.querySelector(".ProseMirror math-field")'), 'blur 뒤에도 칸이 열려 있음');
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  })],
  ['10 인라인 수식: 확정된 수식을 열어 고친 채(blur 전) 창 닫기 요청이 오면 칸의 latex 가 set_body 로 확정된다', () => withBrowser(async () => {
    await evaluate('window.__dirty = false'); // 저장 질문이 뜨면 질문 단추가 포커스를 가져가 칸이 blur 로 닫혀 버린다
    await clickOn(sel.text);
    await until('편집기 포커스', 'document.activeElement?.classList.contains("ProseMirror")');
    await ctrl('m');
    await until('노드 안 수식칸', 'document.activeElement?.tagName === "MATH-FIELD"');
    await typeChars('xy');
    await enter();
    await clickOn('.ribbon-top');
    await until('첫 set_body', 'window.__calls.some((c) => c.cmd === "doc_apply")');
    await sleep(300);
    await clickOn('.ProseMirror .math-inline');
    await until('다시 열기', 'document.activeElement?.tagName === "MATH-FIELD"');
    await typeChars('a');
    await quit(); // blur 전에 트레이 끝내기 요청
    await until('칸의 latex 확정', 'window.__calls.filter((c) => c.cmd === "doc_apply").length === 2');
    await sleep(300);
    const applies = (await calls()).filter((k) => k.cmd === 'doc_apply');
    ok(applies.length === 2, `확정이 두 번이 아님: ${applies.length}`);
    const nodes = JSON.parse(applies[1].args.op.body).content[0].content;
    const m = nodes.find((n) => n.type === 'math_inline');
    ok(m && m.attrs.latex.length === 3 && m.attrs.latex.endsWith('a'), `닫기 요청이 칸의 latex 를 못 담음: ${JSON.stringify(nodes)}`);
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  })],
  ['11 셀렉터 영역: 머리띠·표·출처 칩이 CSP 아래 그려지고, 입력을 치면 150 ms 쉰 뒤 set_selector 한 번, 선택기로 영역을 넣는다', () => withBrowser(async () => {
    await sleep(300);
    ok(await evaluate('document.querySelector("#regions .sel-title")?.textContent') === '볼나사', '도구 이름');
    ok(await evaluate('document.querySelector("#regions .chip.c-ok")?.textContent') === '적합', '판정 칩');
    ok(await evaluate('getComputedStyle(document.querySelector("#regions .chip.c-ok")).backgroundColor') !== 'rgba(0, 0, 0, 0)', '칩 색이 CSS 로 입혀지지 않음');
    ok(await evaluate('document.querySelectorAll("#regions .sel-table .sel-item").length') === 1, '표 항목 수');
    ok(await evaluate('document.querySelector("#regions .sel-value")?.textContent') === '12,000 h', '값+단위(R0737 천 단위 쉼표)');
    ok(await evaluate('document.querySelector("#regions .sel-allowed")?.textContent') === '≥10,000 h', '허용값(R0737 천 단위 쉼표)');
    ok(await evaluate('document.querySelector("#regions .ref")?.textContent') === 'A15-43-(35) · p.57(PDF 61)', '출처 칩');
    ok(await evaluate('document.querySelector("#regions .n-caution")?.textContent') === '주의 한 줄', '주의 목록');
    ok(await evaluate('document.querySelectorAll("#pick-tool option").length') === 2 && await evaluate('document.querySelector("#pick-tool").disabled') === false, '영역 넣기 선택기');
    await clickOn('#regions .sel-in');
    await until('입력칸 포커스', 'document.activeElement?.classList.contains("sel-in")');
    await selectAll();
    // 두 글자를 한 틱에 넣는다 — 키 사이를 25 ms 로 치면 부하 때 150 ms 쉼을 넘겨 두 번 간다(11-09 흔들림)
    await evaluate('(() => { const i = document.activeElement; for (const v of ["1", "11"]) { i.value = v; i.dispatchEvent(new Event("input", { bubbles: true })); } })()');
    await until('set_selector', 'window.__calls.some((c) => c.cmd === "doc_apply")');
    await sleep(400); // 150 ms 쉼 뒤 하나만 가야 한다(두 글자를 친 만큼 가면 쉼이 없는 것)
    const c = (await calls()).filter((k) => !START_CMDS.has(k.cmd));
    ok(c.length === 1 && c[0].cmd === 'doc_apply', `IPC: ${JSON.stringify(c.map((k) => k.cmd))}`);
    ok(JSON.stringify(c[0].args.op) === JSON.stringify({ op: 'set_selector', region: 's1', inputs: [{ pin: 'load', text: '11 N' }], selection: null }), `op: ${JSON.stringify(c[0].args.op)}`);
    await until('응답 결과', 'document.querySelector("#regions .chip.c-ok")?.textContent === "반영됨"');
    ok(await evaluate('document.querySelector("#regions .region").className') === 'region sel', '흐림이 걷히지 않음');
    ok(await evaluate('document.querySelector("#regions .sel-in").value') === '11', '입력 글');
    await evaluate('(() => { const s = document.querySelector("#pick-tool"); s.value = "ballscrew"; s.dispatchEvent(new Event("change")); })()');
    await until('영역 넣기', 'document.querySelectorAll("#regions .region.sel").length === 2');
    const last = (await calls()).filter((k) => k.cmd === 'doc_apply').at(-1);
    ok(JSON.stringify(last.args.op) === JSON.stringify({ op: 'insert_region', kind: 'selector', tool_id: 'ballscrew', below: 's1' }), `op: ${JSON.stringify(last.args.op)}`);
    ok((await evaluate('window.__csp')).length === 0, 'CSP 위반');
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  }, { doc: selSummary, count: 1 })],

  ['11b 셀렉터 영역 숫자 칸: 맨 숫자 28000 을 빠르게·천천히 쳐도 "28000 N" 으로 확정되고 치는 중 칸 글이 깨지지 않으며 떠나면 문서 글로 맞춘다', () => withBrowser(async () => {
    await sleep(300);
    const applies = async () => (await calls()).filter((k) => k.cmd === 'doc_apply').map((k) => k.args.op.inputs[0].text);
    const val = () => evaluate('document.querySelector("#regions .sel-in").value');
    const settled = (n) => until('응답 반영', `document.querySelector("#regions .region").className === "region sel" && window.__calls.filter((c) => c.cmd === "doc_apply").length >= ${n}`);
    await clickOn('#regions .sel-in');
    await until('입력칸 포커스', 'document.activeElement?.classList.contains("sel-in")');
    await selectAll();
    await typeChars('28000'); // 빠르게: 25 ms 간격
    await until('빠른 확정', 'window.__calls.some((c) => c.cmd === "doc_apply")');
    await sleep(500);
    let a = await applies();
    ok(a.at(-1) === '28000 N', `빠르게 친 뒤 마지막 확정: ${JSON.stringify(a)}`);
    ok(await val() === '28000', `빠르게 친 뒤 칸 글: ${await val()}`);
    await selectAll();
    await typeChars('28'); // 천천히: 확정·응답이 오도록 쉬었다가 이어 친다
    await sleep(600);
    ok(await val() === '28', `쉬는 사이 응답이 와도 칸 글이 안 깨짐: ${await val()}`);
    ok((await applies()).at(-1) === '28 N', `28 확정: ${JSON.stringify(await applies())}`);
    await typeChars('000');
    await sleep(600);
    ok(await val() === '28000', `이어 친 칸 글: ${await val()}`);
    ok((await applies()).at(-1) === '28000 N', `28000 확정: ${JSON.stringify(await applies())}`);
    ok(await evaluate('document.activeElement?.classList.contains("sel-in")'), '초점이 칸에 남음');
    await evaluate('document.activeElement.blur()');
    await sleep(200);
    ok(await val() === '28000 N', `떠나면 문서 글로 맞춤: ${await val()}`);
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  }, { doc: selSummary, count: 1 })],
  ['12 틀: 폭 1280·480·260 큰 높이에서 가로 넘침 0·위 줄 높이 44·명령 15개 보임·더 보기 숨김', () => withBrowser(async () => {
    const out = {};
    for (const w of [1280, 480, 260]) {
      await cdp('Emulation.setDeviceMetricsOverride', { width: w, height: 1200, deviceScaleFactor: 1, mobile: false });
      await sleep(400);
      out[w] = await evaluate(`(() => {
        const rail = document.querySelector('.ribbon').getBoundingClientRect();
        const btns = [...document.querySelectorAll('.ribbon button:not([hidden])')];
        return { over: document.documentElement.scrollWidth - innerWidth, sw: document.documentElement.scrollWidth, iw: innerWidth, n: btns.length,
          inRail: btns.every((b) => { const r = b.getBoundingClientRect(); return r.left >= rail.left - 0.5 && r.right <= rail.right + 0.5 && r.bottom <= innerHeight + 0.5; }),
          moreHidden: document.getElementById('ribbon-more').hidden && getComputedStyle(document.getElementById('ribbon-more')).display === 'none',
          topH: document.querySelector('.topbar').getBoundingClientRect().height };
      })()`);
      ok(out[w].sw <= out[w].iw, `폭 ${w}: scrollWidth ${out[w].sw} > innerWidth ${out[w].iw}`);
      ok(out[w].n === 15 && out[w].inRail, `폭 ${w}: 띠 단추 ${out[w].n}개·띠 안 ${out[w].inRail}`);
      ok(out[w].moreHidden, `폭 ${w}: 큰 높이에서 더 보기 숨김`);
      ok(out[w].topH === 44, `폭 ${w}: 맨 위 줄 높이 ${out[w].topH}`);
    }
    console.log(`      넘침(scrollWidth-innerWidth) 1280=${out[1280].over} 480=${out[480].over} 260=${out[260].over}`);
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  })],
  ['13 탭·모음: 탭 그림, 모음 만들기·접기, 어두운 색, 저장 상태에 테마 없음', () => withBrowser(async () => {
    await cdp('Emulation.setDeviceMetricsOverride', { width: 1100, height: 700, deviceScaleFactor: 1, mobile: false });
    ok(await evaluate('document.querySelectorAll("#tabs .tab").length') === 1, '탭 수');
    ok(await evaluate('document.querySelector("#tabs .tab").getBoundingClientRect().height') === 34, '탭 높이');
    await clickOn('#new');
    await until('새 탭', 'document.querySelectorAll("#tabs .tab").length === 2');
    await evaluate('(() => { const t = document.querySelector("#tabs .tab"); t.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, clientX: 40, clientY: 20 })); })()');
    await until('탭 메뉴', '!document.querySelector("#ctx").hidden');
    await evaluate('[...document.querySelectorAll("#ctx .mi")].find((e) => e.textContent.includes("새 모음에 넣기")).click()');
    await until('모음 칩', '!!document.querySelector("#tabs .gchip")');
    await clickOn('#tabs .gchip');
    await sleep(100);
    // 어두운 판 하나(딥): 바탕이 어둡고(#0c0d11) 저장 상태에 테마 값이 없다
    ok(await evaluate('getComputedStyle(document.documentElement).getPropertyValue("--bg").trim()') === '#0c0d11', '바탕은 어두운 판');
    // 경로 없는 새 문서만 있으면 저장할 변화가 없어 저장 호출이 없다(저장 모양은 tabs.test.js 가 본다). 저장이 있었다면 테마 값이 없어야 한다.
    ok(await evaluate('!window.__uiSaved || !("theme" in JSON.parse(window.__uiSaved))'), '저장 상태에 테마 없음');
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  })],
  // 옛 검토 1차 4번(명령 막대 경계 폭에서 잘린 단추)의 뒤신: 명령 줄이 없어졌으므로 폭 260~1500 을 훑어 가로 넘침·띠 단추 잘림이 없는지 본다.
  ['14 웹 틀: 폭 260~1500 훑기에서 가로 넘침 0·띠 단추 잘림 0·탭 줄이 창 안', () => withBrowser(async () => {
    ok(await evaluate('!document.querySelector(".wincontrols") && !document.documentElement.dataset.frame'), '웹판 제목 줄 무동작');
    for (let w = 1500; w >= 260; w -= 8) {
      await cdp('Emulation.setDeviceMetricsOverride', { width: w, height: 1200, deviceScaleFactor: 1, mobile: false });
      await evaluate('new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))');
      const bad = await evaluate(`(() => {
        const rail = document.querySelector('.ribbon').getBoundingClientRect(), tr = document.querySelector('.tabrow').getBoundingClientRect();
        const clipped = [...document.querySelectorAll('.ribbon button:not([hidden])')].filter((b) => { const r = b.getBoundingClientRect(); return r.left < rail.left - 0.5 || r.right > rail.right + 0.5; }).map((b) => b.id);
        if (document.documentElement.scrollWidth > innerWidth) clipped.push('가로 넘침 ' + document.documentElement.scrollWidth);
        if (tr.right > innerWidth + 0.5) clipped.push('탭 줄 ' + Math.round(tr.right));
        return clipped;
      })()`);
      ok(bad.length === 0, `폭 ${w}: ${bad}`);
    }
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  }, {nativeFrame: false})],
  // 영역 넣기 메뉴는 왼쪽 띠를 덮지 않고 띠 오른쪽에서 열린다(질문 상자도 띠 오른쪽에 놓인다).
  ['15 틀: 영역 넣기 메뉴·질문 상자가 띠 오른쪽에서 열려 띠를 덮지 않는다(800·480·260)', () => withBrowser(async () => {
    for (const w of [800, 480, 260]) {
      await cdp('Emulation.setDeviceMetricsOverride', { width: w, height: 800, deviceScaleFactor: 1, mobile: false });
      await sleep(100);
      await clickOn('#add-open');
      await until(`폭 ${w} 메뉴 열림`, '!document.querySelector("#add-pop").hidden');
      ok(await evaluate(`(() => { const m = document.querySelector('#add-pop').getBoundingClientRect(), r = document.querySelector('.ribbon').getBoundingClientRect(); return m.left >= r.right - 0.5 && m.right <= innerWidth + 0.5; })()`), `폭 ${w}: 메뉴가 띠 오른쪽·창 안 ${await evaluate('JSON.stringify([document.querySelector("#add-pop").getBoundingClientRect().toJSON(), document.querySelector(".ribbon").getBoundingClientRect().right, innerWidth])')}`);
      await esc();
      await until('메뉴 닫힘', 'document.querySelector("#add-pop").hidden');
      await clickOn('#pack-list');
      await until('질문 열림', '!document.querySelector("#ask").hidden');
      ok(await evaluate(`(() => { const b = document.querySelector('#ask .box').getBoundingClientRect(), r = document.querySelector('.ribbon').getBoundingClientRect(); return b.left >= r.right - 0.5; })()`), `폭 ${w}: 질문 상자가 띠 오른쪽`);
      await esc();
      await until('질문 닫힘', 'document.querySelector("#ask").hidden');
    }
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  })],
  // 한 줄 합치기: 탭을 10개 열어도 줄 높이는 44 그대로, 탭 줄 안에서만 넘치고 창은 넘치지 않는다.
  ['16 한 줄: 탭 10개에서 폭 1280·480·260 ±8px 모두 줄 높이 44·넘침 0·잘림 0·글 꺾임 0, 탭 줄이 안에서 넘침', () => withBrowser(async () => {
    for (let i = 0; i < 9; i++) await clickOn('#new');
    await until('탭 10개', 'document.querySelectorAll("#tabs .tab").length === 10');
    const bad = [];
    for (const base of [1280, 480, 260]) {
      for (let w = base - 8; w <= base + 8; w++) {
        await cdp('Emulation.setDeviceMetricsOverride', { width: w, height: 800, deviceScaleFactor: 1, mobile: false });
        await evaluate('new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))');
        const r = await evaluate(`(() => {
          const rect = (s) => document.querySelector(s).getBoundingClientRect();
          const top = rect('.topbar'), tr = rect('.tabrow');
          const shown = (e) => e.offsetParent && e.getClientRects().length;
          const wrapped = [...document.querySelectorAll('.tab')].filter((e) => shown(e) && [...e.querySelectorAll('.lb, .nm')].some((l) => shown(l) && l.getClientRects().length > 1)).length;
          const tabsEl = document.querySelector('#tabs'), tabH = [...document.querySelectorAll('#tabs .tab')].map((t) => t.getBoundingClientRect().height);
          return { h: top.height, th: tr.height, over: document.documentElement.scrollWidth - innerWidth, wrapped, out: tr.right - top.right, scroll: tabsEl.scrollWidth > tabsEl.clientWidth, tabH: Math.max(...tabH) };
        })()`);
        if (r.h !== 44 || r.th !== 44 || r.over > 0 || r.wrapped || r.out > 0.5 || r.tabH !== 34) bad.push(`${w}:${JSON.stringify(r)}`);
        if (base === 260 && w === 260) ok(r.scroll, '260 에서 탭 10개가 탭 줄 안에서 넘치지 않음');
      }
    }
    ok(bad.length === 0, `어긋난 폭 ${bad.length}: ${bad.slice(0, 3).join(' ')}`);
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  })],
  // 용지 방향(사용자 2026-11-08): 편집 폭이 문서 방향을 따른다 — 세로 960px, 가로 960×267/180 = 1424px, 좁은 창에서는 창 폭에 맞춰 줄고 넘침 0.
  ['17 용지: 가로 문서는 넓은 창에서 영역 폭 1424, 1280 에서는 창 폭에 맞춰 줄고, 좁은 창에서도 넘침 0', () => withBrowser(async () => {
    const out = {};
    for (const w of [1700, 1280, 480, 260]) {
      await cdp('Emulation.setDeviceMetricsOverride', { width: w, height: 800, deviceScaleFactor: 1, mobile: false });
      await sleep(300);
      out[w] = await evaluate(`(() => { const r = document.querySelector('#regions .region').getBoundingClientRect(); return { region: Math.round(r.width), over: document.documentElement.scrollWidth - innerWidth, orient: document.querySelector('#regions').dataset.orient, label: document.querySelector('#page').getAttribute('aria-label') }; })()`);
      ok(out[w].over <= 0, `폭 ${w}: 가로 넘침 ${out[w].over}`);
    }
    ok(out[1700].orient === 'landscape' && out[1700].label === '용지 방향 바꾸기 (지금 가로)', `방향 표시: ${JSON.stringify(out[1700])}`);
    ok(out[1700].region === 1424, `가로 1700: 영역 폭 ${out[1700].region} ≠ 1424`);
    ok(out[1280].region > 960 && out[1280].region === 1280 - 44 - 48 - 24, `가로 1280: 영역 폭 ${out[1280].region} (창 폭 − 띠 44 − 좌우 여백 48 − Loop 칸 여백 24 이어야 함)`);
    ok(out[480].region === 480 - 44 - 16 - 24 && out[260].region === 260 - 44 - 16 - 24, `좁은 창 영역 폭 ${out[480].region} / ${out[260].region}`);
    console.log(`      가로 문서 영역 폭 1700=${out[1700].region} 1280=${out[1280].region} 480=${out[480].region} 260=${out[260].region}, 넘침 ${out[1700].over}/${out[1280].over}/${out[480].over}/${out[260].over}`);
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  }, { doc: landscape })],
  ['17b 용지: 세로 문서 폭 960, 띠 용지 단추 → set_page(landscape) 한 번 → 영역 폭 1424·단추 이름 가로, 다시 누르면 세로', () => withBrowser(async () => {
    await cdp('Emulation.setDeviceMetricsOverride', { width: 1700, height: 800, deviceScaleFactor: 1, mobile: false });
    await sleep(300);
    const width = () => evaluate(`Math.round(document.querySelector('#regions .region').getBoundingClientRect().width)`);
    ok(await width() === 960, `세로 영역 폭 ${await width()}`);
    ok(await evaluate('document.querySelector("#page").getAttribute("aria-label")') === '용지 방향 바꾸기 (지금 세로)', '단추 이름(세로)');
    const toggle = async () => {
      await clickOn('#page');
      await sleep(300);
    };
    await toggle();
    const ops = (await calls()).filter((c) => c.cmd === 'doc_apply').map((c) => c.args.op);
    ok(JSON.stringify(ops) === JSON.stringify([{ op: 'set_page', orientation: 'landscape' }]), `보낸 편집: ${JSON.stringify(ops)}`);
    ok(await width() === 1424, `가로로 바꾼 뒤 영역 폭 ${await width()}`);
    ok(await evaluate('document.querySelector("#page").getAttribute("aria-label")') === '용지 방향 바꾸기 (지금 가로)', '단추 이름(가로)');
    await toggle();
    ok(await width() === 960, `세로로 되돌린 뒤 영역 폭 ${await width()}`);
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  }, { doc: portrait })],
  // Codex 1차(pad-oneline-page): 뒤쪽 탭을 고른 채 창을 줄이면 현재 탭이 탭 줄 밖으로 밀려 가려졌다 — 크기가 바뀔 때도 현재 탭을 보이는 자리로 민다.
  ['18 웹 한 줄: 탭 10개·마지막 탭 선택·1280→480→260 으로 줄여도 현재 탭이 탭 줄 보이는 범위 안', () => withBrowser(async () => {
    ok(await evaluate('!document.querySelector(".wincontrols")'), '웹판에는 창 단추 없음');
    for (let i = 0; i < 9; i++) await clickOn('#new');
    await until('탭 10개', 'document.querySelectorAll("#tabs .tab").length === 10');
    await until('마지막 탭이 현재', 'document.querySelector("#tabs .tab:last-of-type")?.classList.contains("on")');
    const seen = () => evaluate(`(() => {
      const b = document.querySelector('#tabs').getBoundingClientRect(), t = document.querySelector('#tabs .tab.on').getBoundingClientRect();
      return { left: Math.round(t.left - b.left), right: Math.round(b.right - t.right), wider: t.width > b.width, over: document.querySelector('#tabs').scrollWidth > document.querySelector('#tabs').clientWidth };
    })()`);
    for (const w of [1280, 480, 260]) {
      await cdp('Emulation.setDeviceMetricsOverride', { width: w, height: 800, deviceScaleFactor: 1, mobile: false });
      await evaluate('new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))');
      const s = await seen();
      ok(s.right >= -1 && (s.wider || s.left >= -1), `폭 ${w}: 현재 탭이 탭 줄 밖 ${JSON.stringify(s)}`);
      if (w === 260) ok(s.over, '260 에서 탭 줄이 넘치지 않으면 시험이 의미 없음');
    }
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  }, {nativeFrame: false})],
  // 접근성 기초: 메뉴는 role=menu·aria-expanded, ↓ 로 열고 ↑↓Home/End 로 옮기고 Esc 로 닫으면 연 단추로 초점이 돌아온다.
  ['19 접근성: 영역 넣기 메뉴 — ↓ 로 열기·방향키/Home/End 이동·Esc 닫기·초점 복귀·aria-expanded', () => withBrowser(async () => {
    const act = () => evaluate('document.activeElement?.id || document.activeElement?.className');
    await evaluate('document.querySelector("#add-open").focus()');
    ok(await evaluate('document.querySelector("#add-open").getAttribute("aria-expanded")') === 'false', '닫힘 상태 aria-expanded');
    await press({ key: 'ArrowDown', code: 'ArrowDown', vk: 40 });
    await until('메뉴 열림', '!document.querySelector("#add-pop").hidden');
    ok(await evaluate('document.querySelector("#add-open").getAttribute("aria-expanded")') === 'true', '열린 상태 aria-expanded');
    ok(await evaluate('document.querySelector("#add-pop").getAttribute("role")') === 'menu', 'role=menu');
    // 첫·둘째 항목은 DOM 에서 읽는다(R0716 ②-C 뒤 맨 앞은 '부품 넣기'·'설계북 열기'이고 영역 종류가 그 뒤)
    const stops = await evaluate('[...document.querySelectorAll("#add-pop .mi:not(:disabled):not([hidden]), #add-pop select:not(:disabled)")].map((e) => e.id)');
    const [first, second] = stops;
    ok(await act() === first, `열면 첫 항목에 초점(${first}): ${await act()}`);
    await press({ key: 'ArrowDown', code: 'ArrowDown', vk: 40 });
    ok(await act() === second, `↓ 다음 항목(${second}): ${await act()}`);
    await press({ key: 'Home', code: 'Home', vk: 36 });
    ok(await act() === first, `메뉴 항목 위 Home 은 첫 항목: ${await act()}`);
    await press({ key: 'ArrowUp', code: 'ArrowUp', vk: 38 });
    // 마지막 정지점은 등록표 순서가 정한다(영역 종류가 늘 때마다 바뀌므로 DOM 에서 읽음).
    const last = await evaluate('[...document.querySelectorAll("#add-pop .mi:not(:disabled):not([hidden]), #add-pop select:not(:disabled)")].at(-1)?.id');
    ok(await act() === last, `↑ 처음에서 맨 끝(${last})으로 돌아감: ${await act()}`);
    await press({ key: 'ArrowDown', code: 'ArrowDown', vk: 40 });
    ok(await act() === first, '↓ 맨 끝에서 처음으로 돌아감');
    await press({ key: 'End', code: 'End', vk: 35 });
    ok(await act() === last, `메뉴 항목 위 End 는 마지막 정지점(${last}): ${await act()}`);
    await evaluate('document.querySelector("#pick-tool").focus()');
    await press({ key: 'Home', code: 'Home', vk: 36 });
    ok(await act() === 'pick-tool' && !(await evaluate('document.querySelector("#add-pop").hidden')), '선택기(select) 위 Home 은 메뉴가 가로채지 않음');
    await esc();
    await until('메뉴 닫힘', 'document.querySelector("#add-pop").hidden');
    ok(await act() === 'add-open', `Esc 뒤 연 단추로 초점: ${await act()}`);
    ok(await evaluate('document.querySelector("#add-open").getAttribute("aria-expanded")') === 'false', '닫은 뒤 aria-expanded');
    ok(await evaluate('document.querySelector("#add-open").getAttribute("aria-haspopup")') === 'menu', 'aria-haspopup');
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  })],
  // DOM 순서대로 머리 → 띠 → 영역. 기존 머리의 Tab 순서를 유지하고 초점 테두리도 검사한다.
  ['20 접근성: Tab 순서 머리 → 띠 → 영역, 초점 테두리 2px 이상, 영역 이름·역할', () => withBrowser(async () => {
    await evaluate('document.activeElement?.blur()');
    const stops = [];
    for (let i = 0; i < 70; i++) {
      await press({ key: 'Tab', code: 'Tab', vk: 9 });
      const s = await evaluate(`(() => { const e = document.activeElement; if (!e || e === document.body) return null; const c = getComputedStyle(e);
        return { id: e.id, cls: String(e.className), head: !!e.closest('.topbar'), rail: !!e.closest('.ribbon'), region: !!e.closest('#regions'), outline: c.outlineStyle + ' ' + c.outlineWidth, border: c.borderTopColor, label: e.getAttribute('aria-label') || '' }; })()`);
      if (!s) continue; // 정적 수식에 Tab 하면 수식칸이 열리며 초점이 잠깐 비는 일이 있다
      stops.push(s);
      if (s.cls.includes('ProseMirror')) break;
    }
    ok(stops.at(-1).cls.includes('ProseMirror'), `Tab 이 글 편집기까지 닿지 못함: ${JSON.stringify(stops.map((x) => x.id || x.cls))}`);
    const firstRegion = stops.findIndex((s) => s.region);
    ok(firstRegion > 0, `영역에 닿지 못함: ${JSON.stringify(stops.map((s) => s.id || s.cls))}`);
    const firstRail = stops.findIndex((s) => s.rail);
    ok(firstRail > 0 && stops.slice(0, firstRail).every(s => s.head), '머리 뒤에 띠');
    ok(stops.slice(firstRail, firstRegion).every(s => s.rail), '띠 뒤에 영역');
    ok(stops.slice(firstRail, firstRegion).map(s => s.id).join() === (await evaluate(`[...document.querySelectorAll('.ribbon button:not(:disabled):not([hidden])')].map(b => b.id).join()`)), '보이는 활성 띠 단추만 Tab 순서에 포함·위에서 아래');
    ok(await evaluate(`[...document.querySelectorAll('.ribbon button[hidden]')].every(b => getComputedStyle(b).display === 'none' && b.getClientRects().length === 0) && document.querySelector('.ribbon-scroll').lastElementChild.id === 'ribbon-more'`), '숨긴 명령은 렌더링 제외·더 보기는 위 묶음 끝');
    const hiddenIds = await evaluate(`[...document.querySelectorAll('.ribbon button[hidden]')].map(b => b.id)`);
    const { root } = await cdp('DOM.getDocument');
    for (const id of hiddenIds) {
      const { nodeId } = await cdp('DOM.querySelector', { nodeId: root.nodeId, selector: '#' + id });
      const { nodes } = await cdp('Accessibility.getPartialAXTree', { nodeId, fetchRelatives: false });
      ok(nodes.length === 1 && nodes[0].ignored, `${id}: 숨긴 단추는 접근성 트리에서도 제외`);
    }
    ok(stops.slice(firstRegion).every((s) => s.region), '영역 뒤에 머리 정지점이 다시 나오지 않음');
    ok(stops[0].cls.includes('tb') || stops[0].cls.includes('btn'), `첫 정지점은 탭 줄: ${stops[0].cls}`);
    const reg = stops.slice(firstRegion);
    ok(reg[0].label.startsWith('수식 영역 1 '), `영역 머리줄 단추 이름: ${reg[0].label}`);
    // 글 영역(ProseMirror)은 테두리 색이 --primary 로 바뀌는 것이 초점 표시다(app.css .ProseMirror:focus)
    const primary = await evaluate('(() => { const p = document.createElement("i"); p.style.color = "var(--primary)"; document.body.append(p); const c = getComputedStyle(p).color; p.remove(); return c; })()');
    for (const s of stops.filter((x) => x.cls.includes('ProseMirror'))) ok(s.border === primary, `글 편집기 초점 표시 없음: ${s.border} / ${primary}`);
    for (const s of stops.filter((x) => !x.cls.includes('ProseMirror'))) ok(!s.outline.startsWith('none') && parseFloat(s.outline.split(' ')[1]) >= 1, `초점 테두리 없음: ${s.id || s.cls} ${s.outline}`);
    ok(await evaluate('[...document.querySelectorAll("#regions .region")].map((e) => e.getAttribute("role") + ":" + e.getAttribute("aria-label")).join("|")') === 'group:수식 영역 1|group:글 영역 2', '영역 role·이름');
    ok(await evaluate('document.querySelector("#regions .result").getAttribute("aria-live")') === 'polite', '결과 aria-live');
    // Tab 으로 열린 수식칸을 지나 나갈 때 MathLive 안쪽이 내는 예외(stopCoalescingUndo)는 이 시험 이전부터 있던 것으로 따로 보고한다 — 그 한 가지만 뺀다.
    const p = problems().filter((m) => !m.includes('stopCoalescingUndo'));
    ok(p.length === 0, p.join(' | '));
  })],
  // 해석 영역(옛 문서 호환): 걷었다는 한 줄과 저장된 결과만 보이고 실행·취소 단추·입력 칸·편집 명령이 없다. 옛 23(실행·진행·취소)·23b(닫힌 식·유동·회로 틀 선택)·24(보조 미설치 안내)는 해석 기능과 함께 뺐다.
  ['23 해석 영역(호환): 걷었다는 안내와 저장된 결과 요약만 읽기 전용으로 보이고 실행 단추·입력 칸·명령이 없다', () => withBrowser(async () => {
    const text = await evaluate(`document.querySelector('#regions .region')?.textContent ?? ''`);
    ok(text.includes('해석 기능은 뺐습니다(2026-11-25)') && text.includes('보 해석 결과'), `안내 글: ${text}`);
    ok(await evaluate(`document.querySelector('.analysis-result')?.textContent.includes('최대 변위: 1.5212 mm') && document.querySelector('.analysis-result').textContent.includes('최대 von Mises 응력: 120.4 MPa')`), '저장된 결과 요약');
    ok(await evaluate(`![...document.querySelectorAll('#regions .region button')].some((b) => ['해석 실행', '취소'].includes(b.textContent)) && document.querySelectorAll('#regions .region input, #regions .region select, #regions .region textarea').length === 0`), '실행·취소 단추와 입력 칸 없음');
    ok(await evaluate('document.querySelector("#regions .region").getAttribute("role")') === 'group', '영역 role');
    ok((await cmds()).every((c) => c !== 'doc_kind' && c !== 'doc_apply'), '읽기만 하고 명령을 보내지 않는다');
    await writeFile(join(SCRATCH, 'analysis-compat.png'), Buffer.from((await cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  }, { doc: analysisSummary, count: 1 })],
  ['41 낮은 창: 영역 넣기 메뉴 끝 항목이 창 안(높이 360·288)·높이 200 에서 띠 전체를 굴려 위·아래 단추에 닿음', () => withBrowser(async () => {
    for (const h of [360, 288]) {
      await cdp('Emulation.setDeviceMetricsOverride', { width: 480, height: h, deviceScaleFactor: 1, mobile: false });
      // 이전 높이의 더 보기 표시만으로 새 viewport의 배치 완료를 판단하지 않는다.
      await evaluate('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
      await until(`높이 ${h} 더 보기`, '!document.querySelector("#ribbon-more").hidden');
      await evaluate('document.querySelector("#ribbon-more").focus()');
      await press({ key: 'ArrowDown', code: 'ArrowDown', vk: 40 });
      await until(`높이 ${h} 더 보기 열림`, '!document.querySelector("#ribbon-more-pop").hidden');
      await clickOn('#ribbon-more-pop [data-command="add-open"]');
      await until(`높이 ${h} 메뉴 열림`, '!document.querySelector("#add-pop").hidden');
      await press({ key: 'End', code: 'End', vk: 35 });
      ok(await evaluate(`(() => { const m = document.getElementById('add-pop').getBoundingClientRect(), a = document.activeElement.getBoundingClientRect(); return m.top >= 0 && m.bottom <= innerHeight && a.top >= m.top - 0.5 && a.bottom <= m.bottom + 0.5; })()`), `높이 ${h}: 마지막 항목이 메뉴 안·창 안에 보임`);
      await esc();
      await until(`높이 ${h} 메뉴 닫힘`, 'document.querySelector("#add-pop").hidden');
    }
    await cdp('Emulation.setDeviceMetricsOverride', { width: 480, height: 200, deviceScaleFactor: 1, mobile: false });
    const reach = (id) => evaluate(`(() => { const b = document.getElementById('${id}'); b.scrollIntoView({ block: 'nearest' }); const r = b.getBoundingClientRect(), p = document.querySelector('.ribbon').getBoundingClientRect(); return r.top >= p.top - 0.5 && r.bottom <= p.bottom + 0.5 && r.bottom <= innerHeight + 0.5; })()`);
    const ids = await evaluate(`[...document.querySelectorAll('.ribbon .ribbon-btn:not([hidden])')].map((b) => b.id)`);
    ok(await reach(ids[0]), `높이 200: 맨 위 단추(${ids[0]})에 굴려서 닿음`);
    ok(await reach(ids.at(-1)), `높이 200: 맨 아래 단추(${ids.at(-1)})에 굴려서 닿음`);
    ok(await evaluate(`document.documentElement.scrollHeight <= innerHeight`), '높이 200: 창 세로 넘침 0');
  })],
  ['42a 초점: 높이 460 찾기 Esc·넣기 메뉴 Ctrl+K·찾기 중 창 키우기', () => withBrowser(async () => {
    const resize = async (height) => {
      await cdp('Emulation.setDeviceMetricsOverride', { width: 480, height, deviceScaleFactor: 1, mobile: false });
      await evaluate('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
    };
    const fromMore = async (id) => {
      await clickOn('#ribbon-more');
      await clickOn(`#ribbon-more-pop [data-command="${id}"]`);
    };
    await resize(460);
    await fromMore('find-open');
    await until('찾기 입력 초점', 'document.activeElement.id === "find-query"');
    await esc();
    ok(await evaluate('document.activeElement.id === "ribbon-more"'), '찾기 Esc 뒤 초점은 ribbon-more');
    await fromMore('add-open');
    await press({ key: 'k', code: 'KeyK', vk: 75, mods: 2 });
    await until('찾기 열림', '!document.querySelector("#find-bar").hidden');
    await esc();
    ok(await evaluate('document.activeElement.id === "ribbon-more"'), '넣기 메뉴에서 Ctrl+K → Esc 뒤 초점은 ribbon-more');
    await resize(460);
    await fromMore('find-open');
    await until('찾기 입력 초점', 'document.activeElement.id === "find-query"');
    await resize(1000);
    await until('더 보기 숨김', 'document.querySelector("#ribbon-more").hidden');
    await esc();
    ok(await evaluate(`(() => { const b = document.activeElement; return b.matches('.ribbon button') && !b.hidden && !b.disabled && b.getClientRects().length > 0; })()`), '찾기 중 창을 키워도 보이는 활성 띠 단추로 복귀');
  })],
  ['42b 이름: 더 보기 항목은 원래 aria-label과 같고 단축키·팩 가져오기 이름을 보존한다', () => withBrowser(async () => {
    await cdp('Emulation.setDeviceMetricsOverride', { width: 480, height: 600, deviceScaleFactor: 1, mobile: false });
    await evaluate('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
    await clickOn('#ribbon-more');
    ok(await evaluate(`[...document.querySelectorAll('#ribbon-more-pop .mi')].every(b => b.textContent === document.getElementById(b.dataset.command).getAttribute('aria-label'))`), '더 보기 이름은 aria-label 그대로');
    ok(await evaluate(`document.querySelector('#ribbon-more-pop [data-command="pack-import"]').textContent === '팩 가져오기'`), '팩 가져오기 이름');
  })],
  ['42d 저장 때 바깥 변경: 세 단추·기본 취소(Enter)는 force 없이 끝·덮어쓰기는 force 로 저장', () => withBrowser(async () => {
    await evaluate('window.__saveGuard = true');
    await ctrl('s');
    await until('바깥 변경 질문', '!document.querySelector("#ask").hidden');
    ok(await evaluate(`[...document.querySelectorAll('#ask-buttons button')].map((b) => b.textContent).join('|') === '덮어쓰기|다른 이름으로 저장|취소'`), '세 단추');
    ok(await evaluate('document.activeElement.textContent === "취소"'), '초점은 취소');
    await enter();
    await until('취소로 질문 닫힘', 'document.querySelector("#ask").hidden');
    ok((await calls()).filter((c) => c.cmd === 'doc_save').every((c) => !c.args.force), '취소는 force 저장을 부르지 않음');
    await ctrl('s');
    await until('다시 질문', '!document.querySelector("#ask").hidden');
    await clickOn('#ask-buttons button:first-child');
    await until('덮어쓰기 저장', `window.__calls.some((c) => c.cmd === 'doc_save' && c.args.force === true)`);
    ok(problems().length === 0, problems().join(' | '));
  }, {doc:{...summary, path:'C:/a.odpad', dirty:true}})],
  ['42c 눌림: 숨은 패널 단추가 펼쳐지면 더 보기 강조·자기 aria-expanded 유지·닫기 뒤 강조 해제', () => withBrowser(async () => {
    await cdp('Emulation.setDeviceMetricsOverride', { width: 480, height: 460, deviceScaleFactor: 1, mobile: false });
    await evaluate('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
    const before = await evaluate('getComputedStyle(document.getElementById("ribbon-more")).backgroundColor');
    await clickOn('#ribbon-more');
    await clickOn('#ribbon-more-pop [data-command="find-open"]');
    await until('찾기 열림', '!document.getElementById("find-bar").hidden');
    ok(await evaluate(`(() => { const b = document.getElementById('ribbon-more'); return b.dataset.active === 'true' && b.getAttribute('aria-expanded') === 'false' && getComputedStyle(b).backgroundColor !== ${JSON.stringify(before)} && getComputedStyle(b, '::before').content === '\"\"'; })()`), '패널이 열려 있으면 더 보기 눌림 강조·자기 메뉴는 닫힘');
    await esc();
    await until('눌림 해제', 'document.getElementById("ribbon-more").dataset.active === "false"');
  })],
];

// W6-4 한 줄 시나리오: 이름 hover/focus → 정의/사용·Esc → 숫자 끌기/화살표 → op 하나·undo → 4,000영역 p95.
CASES.push(['46 구성 반응·숫자 끌기·4000영역 p95', () => withBrowser(async () => {
  const n = '#regions [data-region-id="m1"] .reaction-number';
  const name = '#regions [data-region-id="m1"] [data-hover-name="x"]';
  await until('식 조작 줄', `!!document.querySelector(${JSON.stringify(n)})`);
  await evaluate(`window.__sourceViews = {m1:{latex:'x',defines:['x'],reads:[]}}`); // 실제 View처럼 이름·조판을 포함해 답한다.
  const baseCalls = (await calls()).filter(c => c.cmd === 'doc_apply').length;
  await evaluate(`document.querySelector(${JSON.stringify(name)}).focus()`);
  ok(await evaluate(`document.querySelector('[data-region-id="m1"]').dataset.relation === 'defines' && document.querySelector('[data-region-id="t1"]').dataset.relation === 'reads'`), '초점 정의·사용');
  for (const theme of ['dark']) {
    ok(await evaluate(`getComputedStyle(document.querySelector('[data-region-id="t1"]')).outlineStyle === 'dashed' && getComputedStyle(document.querySelector('[data-region-id="m1"]'),'::after').content.includes('정의')`), '색 외 테두리·글 표식');
    await writeFile(join(SCRATCH, `hover-${theme}.png`), Buffer.from((await cdp('Page.captureScreenshot', {format:'png'})).data,'base64'));
  }
  await esc();
  ok(await evaluate(`!document.querySelector('#regions').dataset.reacting`), 'Esc 강조 해제');
  const rect = await evaluate(`(() => { const r=document.querySelector(${JSON.stringify(name)}).getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()`);
  await cdp('Input.dispatchMouseEvent',{type:'mouseMoved',...rect});
  ok(await evaluate(`document.querySelector('[data-region-id="m1"]').dataset.relation === 'defines'`), '마우스 같은 강조');
  ok((await calls()).filter(c=>c.cmd === 'doc_apply').length === baseCalls,'밝히기 IPC 없음');
  await evaluate(`document.querySelector(${JSON.stringify(n)}).focus(); window.__beforeDrag = document.querySelector('[data-region-id="m1"]');`);
  const r = await evaluate(`(() => { const r=document.querySelector(${JSON.stringify(n)}).getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()`);
  await cdp('Input.dispatchMouseEvent',{type:'mousePressed',...r,button:'left',clickCount:1});
  await cdp('Input.dispatchMouseEvent',{type:'mouseMoved',x:r.x+24,y:r.y,button:'left',buttons:1});
  ok(await evaluate(`document.querySelector(${JSON.stringify(n)}).textContent === '-12.47'`),'숫자 미리 보기');
  ok((await calls()).filter(c=>c.cmd === 'doc_apply').length === baseCalls,'끄는 동안 op 없음');
  await cdp('Input.dispatchMouseEvent',{type:'mouseReleased',x:r.x+24,y:r.y,button:'left',clickCount:1});
  await until('숫자 확정', `window.__calls.filter(c=>c.cmd === 'doc_apply').length === ${baseCalls+1}`);
  ok((await calls()).filter(c=>c.cmd === 'doc_apply').at(-1).args.op.source === 'x := -12.47 kN','단위·소수 보존');
  await until('행 유지', `document.querySelector(${JSON.stringify(n)}).textContent === '-12.47'`);
  ok(await evaluate(`window.__beforeDrag === document.querySelector('[data-region-id="m1"]') && document.activeElement.matches('.reaction-number')`),'행·초점 유지');
  await evaluate(`window.__undoView = {id:'d1',order:['m1','t1'],changed:[{section:'s',id:'m1',kind:'math',source:'x := -12.50 kN',latex:'x\\\\coloneq-12.50',defines:['x'],reads:[]}],results:{},can_undo:false,can_redo:true,dirty:false,focus:null};`);
  await ctrl('z');
  await until('한 undo 원래 값', `document.querySelector(${JSON.stringify(n)}).textContent === '-12.50'`);
  ok((await calls()).filter(c=>c.cmd === 'doc_undo').length === 1,'undo 한 번');
  await press({key:'ArrowUp',code:'ArrowUp',vk:38});
  await until('화살표 확정', `window.__calls.filter(c=>c.cmd === 'doc_apply').length === ${baseCalls+2}`);
  ok((await calls()).filter(c=>c.cmd === 'doc_apply').at(-1).args.op.source === 'x := -12.49 kN','키보드 대체');
  // 같은 실제 화면에 4,000 View를 다시 연다. 색인 조회·DOM 변경·강제 layout, 다음 paint 대기까지 각각 보고한다.
  await evaluate(`window.__openTo='C:/hover-bench.odpad'; window.__openResult=${JSON.stringify({ ...summary, id:'bench', regions:Array.from({length:4000},(_,i)=>({section:'s',id:'r'+i,kind:'math',source:i?'y := x + 1':'x := 1',latex:'x',defines:[i?'y'+i:'x'],reads:i?['x']:[]})) })};`);
  await clickOn('#open');
  await until('4000영역', `document.querySelectorAll('#regions .region').length === 4000`);
  const bench = await evaluate(`(async () => {
    const token=document.querySelector('[data-hover-name="x"]'); const sync=[], paint=[];
    for(let i=0;i<45;i++) {
      document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));
      await new Promise(r=>requestAnimationFrame(r));
      const start=performance.now(); token.dispatchEvent(new PointerEvent('pointerenter'));
      document.querySelector('#regions').getBoundingClientRect(); sync.push(performance.now()-start);
      await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))); paint.push(performance.now()-start);
    }
    const pct=(v,p)=>v.slice(5).sort((a,b)=>a-b)[Math.ceil((v.length-5)*p)-1];
    return {regions:4000,related:4000,samples:40,domNodes:document.querySelectorAll('#regions *').length,highlight_layout_ms:{p50:pct(sync,.5),p95:pct(sync,.95)},through_paint_ms:{p50:pct(paint,.5),p95:pct(paint,.95)},userAgent:navigator.userAgent};
  })()`);
  console.log('W6-X10 PERF '+JSON.stringify(bench));
  await writeFile(join(SCRATCH,'hover-perf.json'),JSON.stringify(bench,null,2));
  ok(bench.related === await evaluate(`document.querySelectorAll('[data-relation]').length`),'4000 정의·사용 모두 표시');
  ok(await evaluate('document.querySelectorAll(".ribbon .ribbon-btn:not(#ribbon-more)").length === 15'),'띠 명령 15개(넘침용 더 보기 제외, R0737 ErgoBot 단추 걷음·5단계 탐색·섹션·속성 단추 걷음)');
  ok(problems().length === 0,problems().join(' | '));
}, {doc:{...summary,regions:[{...mview('m1','x := -12.50 kN','x\\coloneq-12.50'),defines:['x'],reads:[]},{...mview('t1','y := x + .050e+03 N','y=x'),defines:['y'],reads:['x']}]}})]);

// W6 통합 2단계 ① x12b: 문서 속 include 영역이 읽은 정의로 아래 수식이 계산되고, 풀린 줄(`id#순번`)은 화면에 없다. 읽기 응답의 update 가 결과 줄에 닿는 길(row.call → landed)을 본다.
const includeView = { section: 's', id: 'n1', kind: 'include', source: '', spec: { path: 'defs.odpad', mode: 'defs' } };
const includeUpdate = { id: 'd1', order: ['n1', 'y1'], changed: [], results: { y1: { text: '7' }, n1: { text: '정의 2줄을 가져왔습니다' } }, can_undo: false, can_redo: false, dirty: false, focus: null };
CASES.push(['47 include: 읽은 정의로 아래 수식이 계산되고 풀린 줄은 화면에 없다', () => withBrowser(async () => {
  await until('읽기 요청', `window.__calls.some((c) => c.cmd === 'doc_kind' && c.args.kind === 'include' && c.args.name === 'load' && c.args.args.region === 'n1')`);
  await until('아래 영역 계산', `document.querySelector('#regions [data-region-id="y1"] .result')?.textContent.startsWith('7')`);
  ok(await evaluate(`document.querySelector('#regions [data-region-id="y1"] .result').className === 'result'`), '오류 표시가 풀림');
  ok(await evaluate(`document.querySelectorAll('#regions [data-region-id*="#"]').length === 0 && document.querySelectorAll('#regions .region').length === 2`), '풀린 정의 줄은 영역으로 나오지 않음(응답에 섞여 와도)');
  ok(await evaluate(`!document.body.textContent.includes('n1#')`), '풀린 줄 id 가 화면 어디에도 없음');
  ok(problems().length === 0, problems().join(' | '));
}, { count: 2, doc: { ...summary, regions: [includeView, { ...mview('y1', 'y := z + 1', 'y'), defines: ['y'], reads: ['z'] }],
  results: { y1: { error: '정의되지 않은 이름: z', code: 'undefined_name', origin: 'y1' } },
  // 응답에 풀린 줄(n1#0·n1#1)이 섞여 들어와도 화면은 영역·결과로 받지 않는다(순서에 없고 결과 칸도 없다).
  includeReply: { status: 'ok', mode: 'defs', lines: ['x := 3', 'z := x * 2'], update: { ...includeUpdate, changed: [mview('n1#0', 'x := 3', 'x')], results: { ...includeUpdate.results, 'n1#0': { text: '3' }, 'n1#1': { text: '6' } } } } } })]);


// Codex w6-int 1차 3번: 화면 밖(가상화로 아직 안 그린) include 가 주는 이름도 스크롤 없이 첫 화면의 수식이 쓴다 — 첫 읽기는 그리기에 매이지 않는다.
CASES.push(['49 include: 화면 밖 include 도 문서를 열 때 읽어 첫 화면 수식이 스크롤 없이 계산된다', () => withBrowser(async () => {
  await until('읽기 요청', `window.__calls.some((c) => c.cmd === 'doc_kind' && c.args.kind === 'include' && c.args.name === 'load' && c.args.args.region === 'n1')`);
  await until('첫 화면 계산', `document.querySelector('#regions [data-region-id="y1"] .result')?.textContent.startsWith('6')`);
  ok(await evaluate(`document.querySelector('#regions [data-region-id="n1"] .body')?.childElementCount === 0 || !document.querySelector('#regions [data-region-id="n1"] input')`), 'include 영역은 아직 그려지지 않았다(화면 밖)');
  ok(problems().length === 0, problems().join(' | '));
}, { count: 402, doc: { ...summary, regions: [{ ...mview('y1', 'y := x * 2', 'y'), defines: ['y'], reads: ['x'] },
  ...Array.from({ length: 400 }, (_, i) => mview('f' + i, 'f' + i + ' := ' + i, 'f' + i)), includeView],
  results: { y1: { error: '정의되지 않은 이름: x', code: 'undefined_name', origin: 'y1' } },
  includeReply: { status: 'ok', mode: 'defs', lines: ['x := 3'], update: { ...includeUpdate, order: ['y1', ...Array.from({ length: 400 }, (_, i) => 'f' + i), 'n1'], results: { y1: { text: '6' } } } } } })]);
// W6 통합 2단계 ② x6: 탭 메뉴 '배포용으로 저장…' → 저장 대화상자 경로로 doc_save_protected(원본 탭의 경로·저장 상태는 그대로), 거절 글은 그대로 보이고,

// W4-10 통합 3단계 → R-sel3d: 셀렉터 영역의 3D 도식(메커니즘북과 같은 등각 SVG 카드). 서버는 앱과 같은 CSP 머리말로 답하므로 동적 import·img data: 가 그 아래서 도는지도 본다.
const SCENE = '#regions .sel3d-panel .si';
const sceneReady = `!!document.querySelector('${SCENE} .si-svg .mf-solid')`;
// 카드 읽기 칸의 첫 키 값(W) — 값이 바뀌면 도식이 따라 움직였다는 뜻이다(150 ms 안쪽 부드러운 움직임 뒤 서식 값).
const sceneKey = () => `parseFloat((document.querySelector('${SCENE} [data-corner=readout]')?.textContent.match(/^W\\s+([\\d.]+)/) || [])[1])`;
// 카드 그림: 그린 조각 수·카드 안에 들어오는지·바탕색(어두운 판)
const scenePixels = `(() => { const n = document.querySelector('${SCENE}'); const s = n.querySelector('.si-svg'); const r = n.getBoundingClientRect(), b = s.getBBox(); const vb = s.viewBox.baseVal;
  return { parts: s.querySelectorAll('.si-part').length, inside: b.x >= vb.x - 2 && b.y >= vb.y - 2 && b.x + b.width <= vb.width + 2 && b.y + b.height <= vb.height + 2, bg: getComputedStyle(n.querySelector('.mf-plate')).backgroundColor.match(/\\d+/g).map(Number), w: r.width }; })()`;
const keepScene = `(() => { window.__card = document.querySelector('${SCENE}'); return true; })()`;
// document·window 에 걸린 듣개(종류별 개수). 카드를 뗀 뒤 도식을 펼치기 전보다 늘어 있으면 새는 것이다.
async function pageListeners() {
  const count = {};
  for (const target of ['document', 'window']) {
    const { result } = await cdp('Runtime.evaluate', { expression: target, returnByValue: false });
    const { listeners } = await cdp('DOMDebugger.getEventListeners', { objectId: result.objectId });
    for (const l of listeners) count[`${target}:${l.type}`] = (count[`${target}:${l.type}`] ?? 0) + 1;
  }
  return count;
}
// 카드를 뗀 뒤: 카드가 문서에서 떨어졌고, document·window 듣개가 펼치기 전보다 늘지 않았다.
async function sceneReleased(what, baseline) {
  ok(await evaluate('!window.__card.isConnected'), `${what}: 카드가 아직 문서에 있음`);
  const now = await pageListeners();
  const extra = Object.entries(now).filter(([k, n]) => n > (baseline[k] ?? 0)).map(([k, n]) => `${k} ${n}>${baseline[k] ?? 0}`);
  ok(extra.length === 0, `${what}: 새는 듣개 ${extra}`);
}
const toggle = '#regions .sel3d-toggle';
const toggle3d = async () => { await evaluate(`document.querySelector('${toggle}').focus()`); await enter(); }; // 펼친 도식 때문에 단추가 화면 밖일 수 있어 키보드로(Enter 는 단추 클릭)
CASES.push(['50 3D 도식: 처음부터 펼친 live·그린 조각·카드 안 맞춤·핀 값 반영(읽기 칸)·접으면 듣개를 놓는다(CSP 아래)', () => withBrowser(async () => {
  await until('도식 단추', `!!document.querySelector('${toggle}') && !document.querySelector('${toggle}').hidden`);
  ok(await evaluate(`document.querySelector('${toggle}').textContent === '도식' && document.querySelector('${toggle}').tagName === 'BUTTON'`), '도식 단추: 이름·실제 단추');
  await until('live', sceneReady, 20000); // 도식은 처음부터 펼친 채다 [사용자 2026-12-18]
  ok(await evaluate(`document.querySelector('${toggle}').getAttribute('aria-expanded')`) === 'true', '기본 펼침 표지');
  await evaluate(`document.querySelector('${toggle}').focus()`);
  ok(await evaluate(`document.activeElement === document.querySelector('${toggle}')`), '단추가 키보드 초점을 받는다');
  const read = await evaluate('window.__sceneCalls');
  ok(read.length === 1 && read[0].tool === 'demo_slide' && read[0].path === 'scene/demo_slide.json', `selector_scene 호출: ${JSON.stringify(read)}`);
  await until('핀 1 kgf', `${sceneKey()} === 1`);
  ok(await evaluate(`!document.querySelector('${SCENE} input, ${SCENE} textarea')`), '보기 전용(입력칸 없음)');
  await sleep(300);
  const px = await evaluate(scenePixels);
  ok(px.parts >= 3 && px.inside, `카드 그림이 비었거나 넘침: 조각 ${px.parts}, 안 ${px.inside}`);
  ok(px.bg[0] < 90, `바탕색 ${px.bg} (어두운 판)`);
  const colors = await evaluate(`(() => { const t = getComputedStyle(document.querySelector('${toggle}')), p = getComputedStyle(document.querySelector('.sel3d-panel')); return [t.color, t.backgroundColor, p.backgroundColor, p.color]; })()`);
  ok(colors[0] !== colors[1] && colors[2] !== colors[3], `단추·그릇 글자와 바탕이 같은 색: ${colors}`);
  // 도식 옆 입력칸(감사 2612 지적 8, [사용자 2026-12-20] '옆에 붙임'): 넓으면 입력칸이 도식 오른쪽 위에서 시작하고 결과는 도식 바로 밑,
  // 좁으면 도식 → 입력칸 → 결과로 위에서 아래(12-18 차례).
  const sideBy = `(() => { const r = (s) => document.querySelector('#regions ' + s).getBoundingClientRect(); const s = r('.sel-3d'), f = r('.sel-form'), o = r('.sel-out');
    return { formRight: f.left >= s.right - 1, formTop: Math.abs(f.top - s.top) <= 2, outBelowScene: o.top >= s.bottom - 1 && o.left < s.right, stacked: f.top >= s.bottom - 1 && o.top >= f.bottom - 1 }; })()`;
  for (const width of [1200, 360]) {
    await setWidth(width);
    await sleep(400);
    const lay = await evaluate(sideBy);
    if (width === 1200) ok(lay.formRight && lay.formTop && lay.outBelowScene, `넓은 영역: 입력칸이 도식 옆·결과는 도식 밑 ${JSON.stringify(lay)}`);
    else ok(lay.stacked, `좁은 영역: 도식 → 입력칸 → 결과 ${JSON.stringify(lay)}`);
  }
  await cdp('Emulation.clearDeviceMetricsOverride');
  await sleep(300);
  // 핀 값을 바꾸면(150 ms 뒤 set_selector → 결과의 selector.inputs) 장면 키 값이 바뀐다 — 장면 파일은 다시 읽지 않는다.
  await evaluate('document.querySelector("#regions .sel-in").focus()'); // 도식이 펼쳐지면 칸이 화면 밖으로 밀려 클릭 대신 초점
  await until('입력칸 포커스', 'document.activeElement?.classList.contains("sel-in")');
  await evaluate('(() => { const i = document.activeElement; i.value = "2 kgf"; i.dispatchEvent(new Event("input", { bubbles: true })); })()');
  await until('도식 값 2', `${sceneKey()} === 2`);
  ok((await evaluate('window.__sceneCalls.length')) === 1, '같은 장면이라 다시 읽지 않음');
  ok(await evaluate(keepScene));
  await toggle3d();
  await until('접힘', `document.querySelector('${toggle}').getAttribute('aria-expanded') === 'false' && !document.querySelector('${SCENE}')`);
  const baseline = await pageListeners(); // 접힌 상태가 기준 — 다시 펼쳤다 접어도 듣개가 늘지 않는다
  await toggle3d();
  await until('다시 live', sceneReady, 20000);
  await toggle3d();
  await until('다시 접힘', `document.querySelector('${toggle}').getAttribute('aria-expanded') === 'false' && !document.querySelector('${SCENE}')`);
  await sceneReleased('접기', baseline);
  ok((await evaluate('window.__csp')).length === 0, `CSP 위반: ${await evaluate('window.__csp')}`);
  const p = problems();
  ok(p.length === 0, p.join(' | '));
}, { doc: sceneSummary, count: 2 })]);

CASES.push(['51 3D 도식: PDF 에는 펼친 도식만 정지 그림으로, 영역 줄이 옮겨지면 새로 펼치고, 영역을 지우면 듣개를 놓는다', () => withBrowser(async () => {
  await until('도식 단추', `!!document.querySelector('${toggle}') && !document.querySelector('${toggle}').hidden`);
  const baseline = await pageListeners();
  const pdf = async () => {
    const before = (await calls()).filter((c) => c.cmd === 'doc_print_pdf').length;
    await evaluate(`window.__pdfTo = 'C:/o.pdf'`);
    await clickOn('#pdf');
    await until('PDF 요청', `window.__calls.filter((c) => c.cmd === 'doc_print_pdf').length === ${before + 1}`);
    return (await calls()).filter((c) => c.cmd === 'doc_print_pdf').at(-1).args;
  };
  await until('live', sceneReady, 20000); // 도식은 처음부터 펼친 채라 처음 인쇄에 정지 그림이 간다 [사용자 2026-12-18]
  await sleep(300);
  const open = await pdf();
  ok(open.sceneImages && Object.keys(open.sceneImages).join() === 's1' && open.sceneImages.s1.startsWith('data:image/png;base64,') && open.sceneImages.s1.length > 1000, `펼친 도식의 정지 그림: ${Object.keys(open)}`);
  await toggle3d();
  await until('접힘', `document.querySelector('${toggle}').getAttribute('aria-expanded') === 'false' && !document.querySelector('${SCENE}')`);
  const closed = await pdf();
  ok(!('sceneImages' in closed), `접힌 도식은 인쇄에 넣지 않음: ${Object.keys(closed)}`);
  await toggle3d();
  await until('다시 live', sceneReady, 20000);
  await sleep(300);
  // 영역 줄이 옮겨지면(떼었다 붙임) md-scene 은 그림을 다시 만들지 못하므로 접는다.
  await evaluate(`(() => { const el = document.querySelector('#regions [data-region-id="s1"]'); el.parentElement.append(el); })()`);
  // 떼었다 붙이면 접었다가(문맥을 놓고 요소를 뗀다) 처음부터 펼치는 도식이라 새로 만들어 다시 펼친다
  await until('옮김 뒤 다시 펼침', sceneReady, 20000);
  ok(await evaluate(`document.querySelector('${toggle}').getAttribute('aria-expanded')`) === 'true', '옮긴 뒤 새로 펼침');
  // 손으로 옮긴 줄은 모델 순서와 달라졌다 — 5단계에서 섹션 목록(옛 sections.js sync)이 순서를 되돌리던 길이 걷혔으므로 시험이 직접 제자리에 놓고(떼었다 붙임이 접기만 다시 부른다) 가라앉은 뒤 다시 펼친다.
  await evaluate(`(() => { const el = document.querySelector('#regions [data-region-id="s1"]'); el.parentElement.prepend(el); })()`);
  await until('줄 순서 복원', `[...document.querySelectorAll('#regions .region')].map((e) => e.dataset.regionId).join() === 's1,m1'`);
  await sleep(300);
  await until('다시 live', sceneReady, 20000);
  ok(await evaluate(keepScene));
  await evaluate("document.querySelector('#regions [data-region-id=\"s1\"] .tools .del').click()");
  await until('영역 지움', 'document.querySelectorAll("#regions .region").length === 1');
  ok(await evaluate(`!document.querySelector('${SCENE}')`), '지운 영역의 장면 요소가 남지 않음');
  await sceneReleased('영역 지우기', baseline);
  ok((await evaluate('window.__csp')).length === 0, 'CSP 위반');
  const p = problems();
  ok(p.length === 0, p.join(' | '));
}, { doc: sceneSummary, count: 2 })]);

CASES.push(['52 3D 도식: 장면 없는 도구의 셀렉터 영역은 지금과 같다(단추·장면 읽기·오류 없음)', () => withBrowser(async () => {
  await sleep(300);
  ok(await evaluate('document.querySelector("#regions .sel-title")?.textContent') === '볼나사', '도구 이름');
  ok(await evaluate(`!document.querySelector('${toggle}') && !document.querySelector('#regions .sel3d-panel')`), '도식 단추·그릇 없음');
  ok(await evaluate('window.__sceneCalls.length') === 0, '장면 읽기 없음');
  ok((await evaluate('window.__csp')).length === 0, 'CSP 위반');
  const p = problems();
  ok(p.length === 0, p.join(' | '));
}, { doc: selSummary, count: 1 })]);

CASES.push(['52b 3D 도식: 메커니즘북 도구는 장면 파일을 읽지 않고 기구 영역의 등각 입체 카드(입력 각 막대·재생)가 뜨고, PDF 에 정지 그림이 가고, 접으면 카드를 뗀다', () => withBrowser(async () => {
  await until('도식 단추', `!!document.querySelector('${toggle}') && !document.querySelector('${toggle}').hidden`);
  const card = '#regions .sel3d-panel figure.mf[data-kind="ball_screw"]';
  await until('처음부터 펼침(메커니즘북)', `document.querySelector('${toggle}').getAttribute('aria-expanded') === 'true'`);
  await until('기구 카드', `!!document.querySelector('${card} .mf-svg .mf-solid')`, 20000);
  ok(await evaluate(`!document.querySelector('#regions .sel3d-panel .si') && !!document.querySelector('${card} input.mf-range') && !!document.querySelector('${card} .mf-play')`), '선 묶음(.si) 아님 · 입력 각 막대·재생 단추');
  ok((await evaluate('window.__sceneCalls.length')) === 0, '장면 파일 읽기 없음');
  const w = await evaluate(`(() => { const c = document.querySelector('${card}').getBoundingClientRect(), p = document.querySelector('#regions .sel3d-panel').getBoundingClientRect(); return c.right <= p.right + 1 && c.left >= p.left - 1; })()`);
  ok(w, '카드가 도식 그릇 폭 안');
  await evaluate(`window.__card = document.querySelector('${card}'); window.__pdfTo = 'C:/o.pdf'`);
  await clickOn('#pdf');
  await until('PDF 요청', `window.__calls.some((c) => c.cmd === 'doc_print_pdf')`);
  const sent = (await calls()).find((c) => c.cmd === 'doc_print_pdf').args;
  ok(sent.sceneImages && sent.sceneImages.s1.startsWith('data:image/png;base64,') && sent.sceneImages.s1.length > 1000, `PDF 정지 그림: ${Object.keys(sent)}`);
  await toggle3d();
  await until('접힘', `!document.querySelector('#regions .sel3d-panel figure.mf')`);
  ok(await evaluate('!window.__card.isConnected'), '접은 뒤 카드가 문서에서 떨어짐');
  ok((await evaluate('window.__csp')).length === 0, 'CSP 위반');
  const p = problems();
  ok(p.length === 0, p.join(' | '));
}, { doc: mechSummary, count: 2 })]);

// 메커니즘북 두 종류(2026-11-17): 펼쳐보기 = 기구 영역이 figure "gallery" — 13장이 닫히지 않고 계속 구경, 카드를 누르면 큰 도식(입력 각 막대·재생), 폭 안에 든다.
CASES.push(['52c 메커니즘북 펼쳐보기: 13장 격자·카드를 눌러도 닫히지 않고 큰 도식(막대·재생)이 서며 두 번째 큰 도식은 한 장뿐, 가로 넘침 없음', () => withBrowser(async () => {
  await until('격자 13장', `document.querySelectorAll('#regions .mg-keep .mg-card').length === 13`, 20000);
  ok(await evaluate(`document.querySelectorAll('#regions .mg-keep .mg-card .mg-pic .mf-svg').length >= 2`), '화면에 든 카드는 입체 도식(나머지는 들어올 때 그림)');
  ok(await evaluate(`!document.querySelector('#regions .mechanism-result') && !document.querySelector('#regions .mg-toggle')`), '기구 고르기·펼쳐 보기 단추 없음');
  await evaluate(`document.querySelector('#regions .mg-card[data-kind="worm"]').scrollIntoView({ block: 'center' })`);
  await clickOn('#regions .mg-card[data-kind="worm"]');
  await until('큰 도식', `!!document.querySelector('#regions .mg-detail figure.mf[data-kind="worm"] input.mf-range') && !!document.querySelector('#regions .mg-detail .mf-play')`);
  await evaluate(`document.querySelector('#regions .mg-card[data-kind="geneva"]').scrollIntoView({ block: 'center' })`);
  await clickOn('#regions .mg-card[data-kind="geneva"]');
  await until('큰 도식 교체', `document.querySelectorAll('#regions .mg-detail').length === 1 && !!document.querySelector('#regions .mg-detail figure.mf[data-kind="geneva"]')`);
  ok(await evaluate(`document.querySelectorAll('#regions .mg-keep .mg-card').length === 13`), '눌러도 격자는 그대로(닫히지 않음)');
  ok(await evaluate(`document.documentElement.scrollWidth <= innerWidth`), '가로 넘침 없음');
  const p = problems();
  ok(p.length === 0, p.join(' | '));
}, { doc: { ...summary, regions: [{ section: 's', id: 'g1', kind: 'mechanism', spec: { figure: 'gallery' } }] }, count: 1 })]);

// 선정 메커니즘북(2026-11-18): 찾기 결과에 맞는 기구가 둘 이상이면 이전·다음 대신 격자로 한 번에, 카드를 누르면 큰 도식이 그 기구로.
const fitResult = (() => { const r = selResultIn('적합', { mech: 'ball_screw' }); return { ...r, selector: { ...r.selector, report: { items: ['ball_screw', 'rack_pinion', 'belt', 'slider_crank', 'four_bar', 'scotch_yoke', 'plate_cam', 'cylindrical_cam', 'geneva', 'ratchet', 'toggle', 'worm'].map((k) => ({ key: `match_${k}` })) } } }; })();
CASES.push(['52e 메커니즘북 선정: 맞는 기구 열둘이 격자로 한 번에 서고(이전·다음 없음) 카드를 누르면 큰 도식이 바뀌며 가로 넘침 없음', () => withBrowser(async () => {
  await until('도식 단추', `!!document.querySelector('${toggle}') && !document.querySelector('${toggle}').hidden`);
  await until('처음부터 펼침(메커니즘북)', `document.querySelector('${toggle}').getAttribute('aria-expanded') === 'true'`);
  const grid = '#regions .sel3d-panel .mg';
  await until('격자 열두 장', `document.querySelectorAll('${grid} .mg-card').length === 12 && !!document.querySelector('#regions .sel3d-panel figure.mf[data-kind="ball_screw"] .mf-svg')`, 20000);
  ok(await evaluate(`!document.querySelector('#regions .sel3d-nav') && !document.querySelector('${grid} .mg-filter') && document.querySelector('${grid} .mg-card[aria-current]').dataset.kind === 'ball_screw'`), '이전·다음·분류 칩 없음 · 지금 기구 표시');
  await evaluate(`document.querySelector('${grid} .mg-card[data-kind="geneva"]').scrollIntoView({ block: 'center' })`);
  await clickOn(`${grid} .mg-card[data-kind="geneva"]`);
  await until('큰 도식 교체', `!!document.querySelector('#regions .sel3d-panel > figure.mf[data-kind="geneva"], #regions .sel3d-panel figure.mf[data-kind="geneva"] input.mf-range') && !document.querySelector('#regions .sel3d-panel figure.mf[data-kind="ball_screw"] input.mf-range')`);
  ok(await evaluate(`document.querySelectorAll('${grid} .mg-card').length === 12 && document.querySelector('${grid} .mg-card[aria-current]').dataset.kind === 'geneva'`), '격자는 그대로 · 표시가 옮겨 감');
  ok(await evaluate(`document.documentElement.scrollWidth <= innerWidth`), '가로 넘침 없음');
  if (process.env.SMOKE_SHOT) {
    await evaluate(`document.querySelector('${grid}').scrollIntoView({ block: 'start' })`);
    await sleep(300);
    await writeFile(process.env.SMOKE_SHOT, Buffer.from((await cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  }
  await toggle3d();
  await until('접힘', `!document.querySelector('#regions .sel3d-panel .mg') && !document.querySelector('#regions .sel3d-panel figure.mf')`);
  ok((await evaluate('window.__csp')).length === 0, 'CSP 위반');
  const p = problems();
  ok(p.length === 0, p.join(' | '));
}, { doc: { ...mechSummary, results: { s1: fitResult } }, count: 2 })]);

// 선택지가 있는 입력은 글 칸이 아니라 고르는 칸(select): 라벨을 보이고 이름표와 연결, 고르면 저장 글이 "값" 그대로 간다.
const COMBO_TOOL = { id: 'mechbook', title: '메커니즘북', maker: '교재', status: '검증 완료', inputs: [
  { key: 'in', kind: 'chips', label: '입력 움직임', value: 'any', options: [{ value: 'any', label: '전체' }, { value: 'rotary', label: '회전' }, { value: 'linear', label: '직선' }] },
  { key: 'theta', kind: 'number', label: '입력 위치 θ', unit: 'deg', value: 60 }] };
CASES.push(['52d 선택지 입력: select 로 그려 라벨을 보이고 고르면 "값" 글이 저장되며 숫자 입력은 글 칸', () => withBrowser(async () => {
  await until('입력 칸', `document.querySelectorAll('#regions .sel-field').length === 2`);
  ok(await evaluate(`(() => { const s = document.querySelector('#regions select.sel-in'); return !!s && s.getAttribute('aria-label') === '입력 움직임' && [...s.options].map((o) => o.textContent).join('|') === '전체|전체|회전|직선' && s.parentElement.querySelector('.sel-def')?.checkVisibility() === true; })()`), '콤보박스와 라벨 — 기본은 칸 밖 표지(감사 2612 지적 16)');
  ok(await evaluate(`document.querySelectorAll('#regions input.sel-in').length === 1`), '숫자 입력은 글 칸');
  await evaluate(`(() => { const s = document.querySelector('#regions select.sel-in'); s.value = '"rotary"'; s.dispatchEvent(new Event('input', { bubbles: true })); s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  await until('set_selector', `window.__calls.some((c) => c.cmd === 'doc_apply' && c.args.op.op === 'set_selector')`);
  const sent = (await calls()).find((c) => c.cmd === 'doc_apply' && c.args.op.op === 'set_selector').args.op.inputs;
  ok(JSON.stringify(sent) === JSON.stringify([{ pin: 'in', text: '"rotary"' }]), `저장 글 ${JSON.stringify(sent)}`);
  ok(await evaluate(`document.documentElement.scrollWidth <= innerWidth`), '가로 넘침 없음');
}, { doc: { id: 'd1', path: null, title: '', regions: [sview('s1', [], 'mechbook')], results: {}, warnings: [], sceneTool: COMBO_TOOL, scenes: {} }, count: 1 })]);

// W7-12 L5b 내 선정기 탭: 영역 넣기 메뉴 → 같은 창의 탭 → 목록(읽지 못한 정의 줄 포함) → 정의 열기 → 계산 결과 글 → 키로 목록 이동 → 탭 닫기(저장 질문 없음, 문서로 돌아옴).
// 응답은 시험용 대역이다(실제 엔진·Rust 는 pad-app tests/mysel_l5.rs 가 본다). 동작은 DOM 값으로 단언한다.
const myselSetup = `(() => {
  window.__myselList = { items: [{ id: 'a.one', name: '첫째 정의', pdfs: [{ id: 'P1', pdf: 'x.pdf', present: true }] }, { id: 'b.two', name: '둘째 정의', pdfs: [] }], errors: [{ file: 'bad.mdsel', error: 'JSON 이 아닙니다' }] };
  window.__myselOpen = { ok: true, problems: [], definition: { id: 'a.one', name: '첫째 정의', inputs: [{ key: 'x', label: '하중', unit: 'N', kind: 'number' }], calc: [{ key: 'y', label: '처짐', unit: 'mm', scope: 'row' }] }, initial: { x: 2 } };
  window.__myselRun = { ok: true, counts: { 적합: 1, 보류: 0, 제외: 0 }, errors: [], warnings: [], rows: [{ model: '부품1', status: '적합', values: { y: 4.5 }, reasons: [], checks: [{ key: 'c', label: '강도', status: '통과', value: 4, op: '<=', limit: 5 }] }] };
})()`;
const openMysel = async () => { await evaluate(myselSetup); await clickOn('#add-open'); await clickOn('#mysel-open'); };
CASES.push(['52f 편람 카드: 카드 보기(제목·수치·표·어긋난 값 둘 다·근거)·그림은 나쁜 요소·속성이 걸러지고 스크립트가 돌지 않으며·넓은 표는 영역 안에서 가로로 밀고·고르기 목록에서 누르면 card 편집이 나간다', () => withBrowser(async () => {
  await until('카드 보기', `!!document.querySelector('#regions .hb-card .hb-title')`);
  ok((await evaluate(`document.querySelector('#regions .hb-title').textContent`)) === HB.report.card.title, '제목');
  ok(await evaluate(`!document.querySelector('#regions .sel-table')`), '항목 표가 없다');
  const body = await evaluate(`document.querySelector('#regions .hb-card').textContent`);
  for (const t of [HB.report.card.summary, HB.report.card.facts[0].name, '사용자 편람 표', '확인 전', '편람: 830 MPa 이상', '출처: 780 MPa 이상', HB.report.card.refs[0].book]) ok(body.includes(t), `카드 글 ${t}`);
  // 그림: 허용된 것만 남고 아무것도 실행되지 않는다
  const fig = await evaluate(`(() => { const f = document.querySelector('#regions .hb-fig svg'); if (!f) return null;
    const els = [f, ...f.querySelectorAll('*')];
    return { tags: [...new Set(els.map((e) => e.localName))].sort(), bad: els.flatMap((e) => [...e.attributes].map((a) => a.name + '=' + a.value)).filter((a) => /^(on|style|href|xlink)/i.test(a) || /url\\(\\s*[^#\\s'"]|javascript:/i.test(a)),
      classes: els.map((e) => e.getAttribute('class')).filter(Boolean), evil: window.__evil ?? null, text: f.querySelector('text')?.textContent }; })()`);
  ok(fig !== null, '그림이 그려졌다');
  ok(JSON.stringify(fig.tags) === JSON.stringify(['g', 'path', 'rect', 'svg', 'text']), `남은 요소 ${fig.tags}`);
  ok(fig.bad.length === 0, `남은 나쁜 속성 ${fig.bad}`);
  ok(fig.classes.every((c) => c.split(' ').every((x) => /^(mf|hb)-/.test(x))), `남은 class ${fig.classes}`);
  ok(fig.evil === null && fig.text === '단면 5 mm', `스크립트 실행 ${fig.evil} / 글 ${fig.text}`);
  { const v = await evaluate('window.__csp'); ok(v.every((x) => /^(script-src-attr|style-src-elem) inline$/.test(x)), 'CSP 위반 중 그림 표본의 on*·style 요소 밖: ' + v.join(' | ')); } // 그림 표본의 onload·onclick·style 요소는 파서 단계에서 CSP 가 막았다는 기록(실행 안 됨은 __evil 로 확인)
  // 넓은 표: 영역 안 가로 스크롤, 창은 안 넓어진다
  const wide = await evaluate(`(() => { const s = document.querySelector('#regions .hb-scroll'); return { inner: s.scrollWidth > s.clientWidth + 1, page: s.clientWidth <= window.innerWidth }; })()`);
  ok(wide.inner && wide.page, `넓은 표 ${JSON.stringify(wide)}`);
  // 고르기: 묶음 제목을 눌러 펼치고 카드를 누르면 card 편집 하나
  ok(await evaluate(`!document.querySelector('#regions .hb-pick-item[data-card="s45c"]').closest('.hb-grp').open && document.querySelector('#regions .hb-pick-item[data-card="scm415"]').closest('.hb-grp').open`), '지금 카드가 없는 묶음은 접히고 지금 카드의 묶음은 펼쳐져 있다');
  await clickOn('#regions .hb-nav-toggle'); // 간추린 기본: 목록은 접혀 있다
  await evaluate(`document.querySelector('#regions .hb-grp-sum').scrollIntoView({ block: 'center' })`); // 카드가 목록 위라 목록은 화면 아래일 수 있다
  await clickOn('#regions .hb-grp-sum');
  await until('묶음 펼침', `document.querySelector('#regions .hb-grp').open && !!document.querySelector('#regions .hb-pick-item[data-card="s45c"]').offsetParent`);
  await clickOn('#regions .hb-pick-item[data-card="s45c"]');
  await until('편집', `window.__calls.some((c) => c.cmd === 'doc_apply')`);
  const edits = (await calls()).filter((c) => c.cmd === 'doc_apply').map((c) => c.args.op);
  ok(edits.length === 1 && edits[0].op === 'set_selector' && JSON.stringify(edits[0].inputs) === JSON.stringify([{ pin: 'card', text: '"s45c"' }]), JSON.stringify(edits));
  const p = problems().filter((x) => !/violates the following Content Security Policy/.test(x)); // 그림 표본의 onload·onclick·style 요소를 브라우저가 막았다는 기록만 뺀다
  ok(p.length === 0, p.join(' | '));
}, { doc: hbSummary, count: 2 })]);

// 58a(R0685): 편람 카드의 큰 표 — 열 많은 표는 '열 N개 중 M개 보임'·가장자리 흐림, 줄 많은 표는 5줄만 보이고 펼치기, 머리 빈 표는 머리 줄 없음, 표 칸은 안에서 굴러 영역이 표만큼 늘지 않고, 좁은 폭(360)은 목록이 접힌 채 시작해 카드를 고르면 카드로 굴러간다. 증빙(근거·확인 전·어긋난 값)은 굴림 밖에 늘 보인다.
// HB_SHOTS=<폴더> 를 주면 어둡게·밝게 × 폭 360·800·1280 으로 찍어 둔다.
const hbBig = (n, cols, rows, extra = {}) => {
  const card = { ...HB.report.card, figure_svg: '', tables: [{ title: n, columns: Array.from({ length: cols }, (_, i) => extra.blank ? '' : `열${i + 1}`), rows: Array.from({ length: rows }, (_, r) => Array.from({ length: cols }, (_, c) => `값${r + 1}-${c + 1}`)), from_user: true, ref: 0, note: '표 아래 설명 한 줄' }],
    title: n.toUpperCase(), group: '공차·거칠기', summary: '이 표는 무엇을 찾는 표인가 한 줄', refs: [{ book: 'DESIGN_HANDBOOK.mdb', where: `표 ${n}`, checked: false }] };
  const report = { ...HB.report, card, items: HB.report.items.map((i) => (i.key === 'attrs' ? { ...i, value_text: '분류 공차·거칠기' } : i)) };
  const result = { text: report.headline, selector: { validity: 'complete', verdict: 'info', verdict_label: '참고', verdict_color: 'info', complete: true, report } };
  return { id: 'd1', path: null, title: '', regions: [sview('s1', [{ pin: 'card', text: '"scm415"' }], 'matbook'), mview('m1', 'a', 'a')], results: { s1: result }, warnings: [], cardTool: HB_TOOL };
};
async function hbShots(name) {
  const dir = process.env.HB_SHOTS;
  if (!dir) return;
  await mkdir(dir, { recursive: true });
  for (const theme of ['dark', 'light']) for (const width of [360, 800, 1280]) {
    await evaluate(`document.documentElement.setAttribute('data-theme', '${theme}')`);
    await cdp('Emulation.setDeviceMetricsOverride', { width, height: 1400, deviceScaleFactor: 1, mobile: false });
    await sleep(1200);
    await evaluate('window.scrollTo(0, 0)');
    await sleep(300);
    const r = await evaluate(`(() => ({ x: 0, y: 0, width: innerWidth, height: Math.min(4000, Math.ceil(document.querySelector('#regions .region').getBoundingClientRect().bottom) + 24) }))()`);
    const shot = await cdp('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { ...r, scale: 1 } });
    await writeFile(join(dir, `${name}-${theme}-${width}.png`), Buffer.from(shot.data, 'base64'));
  }
  await evaluate(`document.documentElement.setAttribute('data-theme', 'dark')`);
  await cdp('Emulation.clearDeviceMetricsOverride');
}
CASES.push(['58a 편람 카드 큰 표: 열 70개는 안내·흐림·굴림 칸 안, 줄 많은 표는 5줄+펼치기, 머리 빈 표는 머리 줄 없음, 영역 높이 상한, 좁은 폭은 목록 접힘·고르면 카드로, 근거·확인 전은 굴림 밖', () => withBrowser(async () => {
  await until('카드 보기', `!!document.querySelector('#regions .hb-card .hb-title')`);
  await cdp('Emulation.setDeviceMetricsOverride', { width: 800, height: 1800, deviceScaleFactor: 1, mobile: false });
  await sleep(500);
  const q = (e) => evaluate(e);
  await until('안내 켜짐', `!document.querySelector('#regions .hb-hint').hidden`);
  const hint = await q(`document.querySelector('#regions .hb-hint').textContent`);
  ok(/^열 70개 중 \d+개 보임 — 옆으로 밀어 보세요$/.test(hint), `안내 ${hint}`);
  ok(await q(`document.querySelector('#regions .hb-scroll').getAttribute('data-edge') === 'r' && document.querySelector('#regions .hb-scroll').tabIndex === 0`), '오른쪽 가장자리 흐림·초점');
  ok(await q(`getComputedStyle(document.querySelector('#regions .hb-scroll')).maskImage !== 'none'`), '흐림 마스크가 걸림');
  await clickOn('#regions .hb-nav-toggle'); // 목록을 펼쳐 두 칸 배치로
  await until('목록 펼침', `document.querySelector('#regions .hb-nav').offsetParent !== null`);
  // 안내의 수 = 칸 안에 온전히 보이는 열 수(두 칸 배치에서도 — offsetLeft 는 목록 칸 폭만큼 밀려 틀렸었다), 굴려도 맞는다
  const visibleCols = `(() => { const s = document.querySelector('#regions .hb-scroll'); const b = s.getBoundingClientRect(); const n = [...s.querySelectorAll('.hb-grid tr:first-child > :not(.hb-pick-h)')].filter((c) => { const r = c.getBoundingClientRect(); return r.left >= b.left - 1 && r.right <= b.right + 1; }).length; return [n, +document.querySelector('#regions .hb-hint').textContent.match(/중 (\\d+)개/)[1], document.querySelector('#regions .hb-twoprobe') === null && !!document.querySelector('#regions .hb-two') && getComputedStyle(document.querySelector('#regions .hb-two')).gridTemplateColumns.split(' ').length]; })()`;
  for (const w of [800, 1280]) {
    await cdp('Emulation.setDeviceMetricsOverride', { width: w, height: 1800, deviceScaleFactor: 1, mobile: false });
    await sleep(500);
    const [n, said, cols] = await q(visibleCols);
    ok(cols === 2 && n >= 3 && n === said, `${w}: 두 칸 배치에서 안내(${said})가 온전히 보이는 열 수(${n})와 같다`);
    await q(`document.querySelector('#regions .hb-scroll').scrollLeft = 300`);
    await sleep(200);
    const [n2, said2] = await q(visibleCols);
    ok(n2 === said2, `${w}: 굴린 뒤 안내(${said2}) = 보이는 열(${n2})`);
    await q(`document.querySelector('#regions .hb-scroll').scrollLeft = 0`);
  }
  // 목록 항목 요약은 온전한 두 줄에서 끊긴다(셋째 줄 윗부분이 비치지 않는다)
  const sum = await q(`(() => { const e = document.querySelector('#regions .hb-pick-sum2'); const cs = getComputedStyle(e); const lh = parseFloat(cs.lineHeight) || parseFloat(cs.fontSize) * 1.2; return { clamp: cs.webkitLineClamp, lines: Math.round(e.clientHeight / lh), clipped: e.scrollHeight > e.clientHeight + 1 }; })()`);
  ok(sum.clamp === '2' && sum.lines <= 2, `목록 요약 두 줄 말줄임 ${JSON.stringify(sum)}`);
  await hbShots('wide70-list');
  await clickOn('#regions .hb-nav-toggle'); // 간추린 모습: 목록 접힘
  await until('목록 접힘', `document.querySelector('#regions .hb-nav').offsetParent === null`);
  await hbShots('wide70');
  await cdp('Emulation.setDeviceMetricsOverride', { width: 800, height: 1800, deviceScaleFactor: 1, mobile: false });
  // 간추린 카드: 수치 4줄·표 5줄·자세히·근거 한 줄 접힘, 자세히에 설명·장점/단점·어긋난 값 상세·표 설명
  const brief = await q(`(() => { const c = document.querySelector('#regions .hb-card'); const m = c.querySelector('.hb-more-box'); const r = c.querySelector('.hb-refs'); const vis = (e) => !!e && e.checkVisibility(); // 접힌 details 안쪽은 offsetParent 가 남아 checkVisibility 로 본다
    return { moreClosed: !m.open, refsClosed: !r.open, facts: [...c.querySelectorAll('.hb-fact')].filter(vis).length, inMore: ['.hb-body', '.hb-lists', '.hb-conflicts', '.hb-note'].every((k) => m.querySelector(k)) && [...m.querySelectorAll('.hb-body, .hb-lists, .hb-conflicts')].every((e) => !vis(e)),
      noteIn: m.contains(c.querySelector('.hb-note')), chip: c.querySelector('.hb-head .hb-conflict-chip')?.textContent, refsSum: r.querySelector('summary').textContent, refList: vis(r.querySelector('.hb-ol')), summaryShown: vis(c.querySelector('.hb-summary')) }; })()`);
  ok(brief.moreClosed && brief.refsClosed && brief.facts === 4 && brief.inMore && brief.noteIn && brief.chip === '어긋난 값 1' && brief.refsSum === '근거 1건 · 확인 전 1' && !brief.refList && brief.summaryShown, `간추린 카드 ${JSON.stringify(brief)}`);
  ok(await q(`document.querySelectorAll('#regions .hb-more-box').length === 1`), '자세히 단추는 카드에 하나');
  // 어긋난 값 칩을 누르면 자세히가 열려 상세가 보인다
  await clickOn('#regions .hb-conflict-chip');
  await until('자세히 열림', `document.querySelector('#regions .hb-more-box').open && document.querySelector('#regions .hb-conflicts').offsetParent !== null`);
  await clickOn('#regions .hb-refs > summary');
  await until('근거 열림', `document.querySelector('#regions .hb-refs').open && document.querySelector('#regions .hb-refs .hb-ol').offsetParent !== null`);
  await hbShots('wide70-detail');
  await cdp('Emulation.setDeviceMetricsOverride', { width: 800, height: 1800, deviceScaleFactor: 1, mobile: false });
  await clickOn('#regions .hb-more-box > summary');
  await clickOn('#regions .hb-refs > summary');
  await until('다시 접힘', `!document.querySelector('#regions .hb-more-box').open && !document.querySelector('#regions .hb-refs').open`);
  // 줄: 5줄만 보이고 펼치면 전부, 칸은 세로 상한 안에서 굴림
  ok(await q(`[...document.querySelectorAll('#regions .hb-grid tr')].filter((r) => r.offsetParent).length === 1 + 5`), '머리 + 5줄만 보임');
  const h0 = await q(`Math.ceil(document.querySelector('#regions .region').getBoundingClientRect().height)`);
  await clickOn('#regions .hb-fold');
  await until('펼침', `[...document.querySelectorAll('#regions .hb-grid tr')].filter((r) => r.offsetParent).length === 1 + 40`);
  const sc = await q(`(() => { const s = document.querySelector('#regions .hb-scroll'); const e = parseFloat(getComputedStyle(s).fontSize); return { h: s.clientHeight, cap: 30 * e, region: Math.ceil(document.querySelector('#regions .region').getBoundingClientRect().height), inner: s.scrollHeight > s.clientHeight + 1 }; })()`);
  ok(sc.inner && sc.h <= sc.cap + 1, `표 칸 세로 상한 ${JSON.stringify(sc)}`);
  ok(sc.region < h0 + 700, `펼쳐도 영역이 표 높이만큼 늘지 않음 ${h0} → ${sc.region}`);
  await hbShots('wide70-open');
  await cdp('Emulation.setDeviceMetricsOverride', { width: 800, height: 1800, deviceScaleFactor: 1, mobile: false });
  // 머리 줄은 굴려도 붙어 있다(sticky)
  ok(await q(`getComputedStyle(document.querySelector('#regions .hb-grid th')).position === 'sticky'`), '머리 줄 붙박이');
  // 증빙: 근거·확인 전은 표 칸 밖에서 늘 보인다
  ok(await q(`(() => { const c = document.querySelector('#regions .hb-card'); const s = c.querySelector('.hb-scroll'); const refs = c.querySelector('.hb-refs'); const chips = [...c.querySelectorAll('.hb-head .chip')].map((x) => x.textContent); return !!refs && !s.contains(refs) && refs.offsetParent !== null && chips.includes('확인 전') && chips.includes('사용자 편람 표') && c.querySelectorAll('.hb-table .chip').length === 0 && !c.querySelector('.hb-attrs'); })()`), '근거·확인 전 칩은 머리·근거에 보이고 표마다 칩 없음·분류 줄 한 번');
  // [hidden]: 안 넘치는 표의 안내는 정말 안 보인다 — 넓은 폭에서 열 70개는 넘치므로 칸 폭을 늘려 확인하지 않고 hidden 규칙만 본다
  ok(await q(`(() => { const p = document.createElement('p'); p.className = 'hb-hint'; p.hidden = true; document.body.append(p); const d = getComputedStyle(p).display; p.remove(); return d === 'none'; })()`), 'hidden 안내는 display none');
  await cdp('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
  await sleep(500);
  ok(await q(`(() => { const t = document.querySelector('#regions .hb-nav-toggle'); const n = document.querySelector('#regions .hb-nav'); return t.offsetParent !== null && n.offsetParent === null && getComputedStyle(document.querySelector('#regions .hb-two')).gridTemplateColumns.split(' ').length === 1; })()`), '1280: 간추린 기본 — 단추만 보이고 목록은 접혀 카드가 한 칸 전체');
  await clickOn('#regions .hb-nav-toggle');
  await until('목록 펼침', `document.querySelector('#regions .hb-nav').offsetParent !== null`);
  ok(await q(`getComputedStyle(document.querySelector('#regions .hb-two')).gridTemplateColumns.split(' ').length === 2`), '1280: 펼치면 목록|카드 두 칸');
  ok(await q(`(() => { const c = document.querySelector('#regions .hb-nav-col'); const e = parseFloat(getComputedStyle(c).fontSize); return c.getBoundingClientRect().height <= 56 * e + 1; })()`), '1280: 목록 칸 높이 상한 56em');
  await clickOn('#regions .hb-nav-toggle');
  await until('목록 접힘', `document.querySelector('#regions .hb-nav').offsetParent === null`);
  // 좁은 폭: 목록 접힘·단추, 넓은 폭: 단추 숨김·목록 보임
  await cdp('Emulation.setDeviceMetricsOverride', { width: 360, height: 800, deviceScaleFactor: 1, mobile: false });
  await sleep(500);
  ok(await q(`(() => { const t = document.querySelector('#regions .hb-nav-toggle'); const n = document.querySelector('#regions .hb-nav'); return t.offsetParent !== null && n.offsetParent === null && t.getAttribute('aria-expanded') === 'false'; })()`), '360: 단추만 보이고 목록은 접힘');
  ok(await q(`document.documentElement.scrollWidth <= innerWidth`), '360: 가로 넘침 없음');
  await clickOn('#regions .hb-nav-toggle');
  await until('목록 펼침', `document.querySelector('#regions .hb-nav').offsetParent !== null`);
  await evaluate(`document.querySelector('#regions .hb-grp-sum').scrollIntoView({ block: 'center' })`); // 카드가 목록 위라 목록은 화면 아래일 수 있다
  await clickOn('#regions .hb-grp-sum');
  await until('묶음 펼침', `!!document.querySelector('#regions .hb-pick-item[data-card="s45c"]')?.offsetParent`);
  await clickOn('#regions .hb-pick-item[data-card="s45c"]');
  await until('편집', `window.__calls.some((c) => c.cmd === 'doc_apply')`);
  const p = problems().filter((x) => !/violates the following Content Security Policy/.test(x));
  ok(p.length === 0, p.join(' | '));
}, { doc: hbBig('shaft_hole_tolerance', 70, 40), count: 2 })]);
CASES.push(['58b 편람 카드 사례 캡처(머리 빈 표·384줄 표·작은 matbook 카드): 머리 줄 없음·접힘 안내·가로 넘침 없음', () => withBrowser(async () => {
  await until('카드 보기', `!!document.querySelector('#regions .hb-card .hb-title')`);
  ok(await evaluate(`!document.querySelector('#regions .hb-grid th') && document.querySelector('#regions .hb-grid').rows.length === 8`), '머리 빈 표: 머리 줄 없음, 본문 8줄');
  ok(await evaluate(`document.documentElement.scrollWidth <= innerWidth`), '가로 넘침 없음');
  await hbShots('blank-head');
}, { doc: hbBig('bolt_strength_cal', 13, 8, { blank: true }), count: 2 })]);
CASES.push(['58c 편람 카드 사례 캡처(384줄 표): 5줄 + 펼치기·영역 높이 상한', () => withBrowser(async () => {
  await until('카드 보기', `!!document.querySelector('#regions .hb-card .hb-title')`);
  const h = await evaluate(`Math.ceil(document.querySelector('#regions .region').getBoundingClientRect().height)`);
  ok(h < 2500, `384줄 표여도 영역 높이 ${h} < 2500`);
  ok(/나머지 379줄 펼치기/.test(await evaluate(`document.querySelector('#regions .hb-fold').textContent`)), '펼치기 단추 글');
  await hbShots('long384');
}, { doc: hbBig('hazardous', 13, 384), count: 2 })]);
CASES.push(['58d 편람 카드 사례 캡처(작은 matbook 카드): 지금과 같은 모습', () => withBrowser(async () => {
  await until('카드 보기', `!!document.querySelector('#regions .hb-card .hb-title')`);
  await hbShots('matbook');
}, { doc: hbSummary, count: 2 })]);

// 58e~58g(R0685): 좁은 폭(360)에서 목록을 열어 카드를 고르면 목록이 접히고 새 카드 머리가 보이는 곳으로 굴러가 초점이 거기 있다.
// 가짜 엔진이 고른 카드 id 에 따라 그 카드의 응답을 준다. 실제 엔진 응답 표본(designbook)은 HB_RESP=<폴더>(저장소 밖)를 줄 때만 본다.
async function pickFlow(target, newTitle, shotName) {
  await until('카드 보기', `!!document.querySelector('#regions .hb-card .hb-title')`);
  await cdp('Emulation.setDeviceMetricsOverride', { width: 360, height: 640, deviceScaleFactor: 1, mobile: false });
  await sleep(500);
  const first = await evaluate(`document.querySelector('#regions .hb-title').textContent`);
  ok(first !== newTitle, '처음 카드는 고를 카드와 다르다');
  await clickOn('#regions .hb-nav-toggle');
  await until('목록 펼침', `document.querySelector('#regions .hb-nav').offsetParent !== null`);
  await evaluate(`document.querySelector('#regions .hb-pick-item[data-card="${target}"]').closest('.hb-grp').querySelector('summary').click()`);
  await until('묶음 펼침', `!!document.querySelector('#regions .hb-pick-item[data-card="${target}"]')?.offsetParent`);
  await evaluate(`document.querySelector('#regions .hb-pick-item[data-card="${target}"]').click()`);
  await until('새 카드', `document.querySelector('#regions .hb-title')?.textContent === ${JSON.stringify(newTitle)}`);
  await sleep(300);
  const after = await evaluate(`(() => { const t = document.querySelector('#regions .hb-title'); const r = t.getBoundingClientRect(); const n = document.querySelector('#regions .hb-nav');
    return { top: r.top, bottom: r.bottom, vh: innerHeight, focus: document.activeElement === t, navShown: n.offsetParent !== null, expanded: document.querySelector('#regions .hb-nav-toggle').getAttribute('aria-expanded') }; })()`);
  ok(after.top >= 0 && after.bottom <= after.vh, `새 카드 제목이 보이는 영역 안: ${JSON.stringify(after)}`);
  ok(after.focus, `초점이 새 카드 제목에: ${JSON.stringify(after)}`);
  ok(!after.navShown && after.expanded === 'false', `목록은 접힘: ${JSON.stringify(after)}`);
  ok(await evaluate(`document.documentElement.scrollWidth <= innerWidth`), '가로 넘침 없음');
  await hbShots(shotName);
}
const hbRespDir = process.env.HB_RESP ?? '';
if (hbRespDir && existsSync(join(hbRespDir, 'tool-designbook.json'))) {
  const tool = JSON.parse(await readFile(join(hbRespDir, 'tool-designbook.json'), 'utf8'));
  const resp = async (name) => JSON.parse(await readFile(join(hbRespDir, `designbook-${name}.json`), 'utf8'));
  const mk = (R) => ({ text: R.report.headline, selector: { validity: 'complete', verdict: 'info', verdict_label: '참고', verdict_color: 'info', complete: true, report: R.report } });
  const A = await resp('as568a_oring'), B = await resp('bolt_strength_cal');
  const cardTool = { id: tool.id, title: tool.title, maker: tool.maker, status: tool.status, inputs: tool.inputs.map((i) => (i.key === 'card' ? { ...i, value: A.card_id } : i)) };
  const doc = { id: 'd1', path: null, title: '', regions: [sview('s1', [{ pin: 'card', text: JSON.stringify(A.card_id) }], A.tool_id), mview('m1', 'a', 'a')], results: { s1: mk(A) }, warnings: [], cardTool,
    cardReplies: { [A.card_id]: mk(A), [B.card_id]: mk(B) } };
  CASES.push(['58e 좁은 폭에서 카드 고르기(실제 엔진 응답 designbook): 목록이 접히고 새 카드 제목이 보이는 영역 안에 있고 초점이 거기 있다', () => withBrowser(() => pickFlow(B.card_id, B.report.card.title, 'picked-designbook'), { doc, count: 2 })]);
}
{
  const other = (res, id, title) => ({ ...res, selector: { ...res.selector, report: { ...res.selector.report, card: { ...res.selector.report.card, id, title } } } });
  for (const [tag, d] of [['matbook', hbSummary], ['wide70', hbBig('shaft_hole_tolerance', 70, 40)]]) {
    const res = d.results.s1;
    d.cardReplies = { scm415: res, s45c: other(res, 's45c', 'S45C 탄소강') };
    CASES.push([`58f 좁은 폭에서 카드 고르기(${tag}): 목록이 접히고 새 카드 제목이 보이는 영역 안에 있고 초점이 거기 있다`, () => withBrowser(() => pickFlow('s45c', 'S45C 탄소강', `picked-${tag}`), { doc: d, count: 2 })]);
  }
}

// 58h~58j(R0685 3차): 카드 표의 줄을 눌러 '쓴 줄'로 표시·해제 → set_selector_evidence → 응답 반영 → 다시 그림, '쓴 값'(카드 머리 아래)·값 다름 경고·선정 이유 한 줄·표 접힘.
// 가짜 엔진은 used·reason 을 저장해 뷰로 돌려주고 카드가 바뀌면 used 를 비운다(Rust 규칙 흉내). EV_SHOTS=<폴더> 면 열 많은 표·줄 많은 표·matbook × 쓴 줄 0·2·값 다름 × 어둡게·밝게 × 폭 360·800·1280 으로 찍는다.
const evCardOf = (kind) => {
  const base = { ...HB.report.card, figure_svg: '' };
  if (kind === 'mat') return base;
  const wide = kind === 'wide';
  const cols = wide ? 40 : 4, rows = wide ? 8 : 60;
  return { ...base, tables: [{ title: wide ? 'wide_columns' : 'long_rows', columns: Array.from({ length: cols }, (_, c) => `열${c + 1}`), rows: Array.from({ length: rows }, (_, r) => Array.from({ length: cols }, (_, c) => `r${r + 1}c${c + 1}`)) }] };
};
const evEntry = (card, row, change = false) => { const t = card.tables[0]; const cells = [...t.rows[row]]; if (change) cells[cells.length - 1] = '옛 값'; return { table: t.title, table_index: 0, row, columns: t.columns, cells }; };
const evDoc = (kind, used = [], reason = '') => {
  const card = evCardOf(kind);
  const report = { ...HB.report, card, items: HB.report.items.map((i) => (i.key === 'attrs' ? { ...i, value_text: '분류 ' + card.group } : i)) };
  const result = { text: report.headline, selector: { validity: 'complete', verdict: 'info', verdict_label: '참고', verdict_color: 'info', complete: true, report } };
  const v = sview('s1', [{ pin: 'card', text: '"scm415"' }], 'matbook');
  const other = { ...result, selector: { ...result.selector, report: { ...report, card: { ...card, id: 's45c', title: 'S45C 탄소강' } } } };
  return { id: 'd1', path: null, title: '', regions: [{ ...v, selector: { ...v.selector, used, reason } }, mview('m1', 'a', 'a')], results: { s1: result }, warnings: [], cardTool: HB_TOOL, cardReplies: { scm415: result, s45c: other } };
};
const evWidths = async (name, expect) => {
  const dir = process.env.EV_SHOTS;
  if (dir) await mkdir(dir, { recursive: true });
  for (const theme of ['dark', 'light']) for (const width of [360, 800, 1280]) {
    await evaluate(`document.documentElement.setAttribute('data-theme', '${theme}')`);
    await cdp('Emulation.setDeviceMetricsOverride', { width, height: 1400, deviceScaleFactor: 1, mobile: false });
    await sleep(900);
    // 겹침·잘림: 문서가 가로로 넘치지 않고, 쓴 값·선정 이유 칸이 영역 안에 있으며, 이유 줄의 이름표와 입력이 겹치지 않는다.
    const lay = await evaluate(`(() => { const reg = document.querySelector('#regions .region').getBoundingClientRect(); const inside = (e) => { const r = e.getBoundingClientRect(); return r.left >= reg.left - 1 && r.right <= reg.right + 1; };
      const l = document.querySelector('.hb-reason-l'), i = document.querySelector('.hb-reason-in');
      return { over: document.documentElement.scrollWidth - innerWidth, used: [...document.querySelectorAll('.hb-used, .hb-reason-field, .hb-gate, .hb-rest-btn, .hb-markhint, .hb-stale-line')].filter((e) => e.checkVisibility() && !inside(e)).map((e) => e.className),
        reason: l && i ? { gap: i.getBoundingClientRect().left - l.getBoundingClientRect().right, w: i.getBoundingClientRect().width } : null,
        cut: [...document.querySelectorAll('.hb-gate, .hb-rest-btn, .hb-x, .hb-mark')].filter((e) => e.checkVisibility() && e.scrollWidth > e.clientWidth + 1 && e.tagName !== 'INPUT').map((e) => e.className) }; })()`);
    ok(lay.over <= 0, `${name} ${theme} ${width}: 가로 넘침 ${lay.over}`);
    ok(lay.used.length === 0, `${name} ${theme} ${width}: 영역 밖으로 나간 칸 ${lay.used}`);
    ok(!lay.reason || (lay.reason.gap >= 0 && lay.reason.w >= 80), `${name} ${theme} ${width}: 이유 줄 겹침·너무 좁음 ${JSON.stringify(lay.reason)}`);
    ok(lay.cut.length === 0, `${name} ${theme} ${width}: 잘린 글 ${lay.cut}`);
    if (expect) await expect(width);
    if (dir) {
      const r = await evaluate(`(() => ({ x: 0, y: 0, width: innerWidth, height: Math.min(4000, Math.ceil(document.querySelector('#regions .region').getBoundingClientRect().bottom) + 24) }))()`);
      const shot = await cdp('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { ...r, scale: 1 } });
      await writeFile(join(dir, `${name}-${theme}-${width}.png`), Buffer.from(shot.data, 'base64'));
    }
  }
  await evaluate(`document.documentElement.setAttribute('data-theme', 'dark')`);
  await cdp('Emulation.clearDeviceMetricsOverride');
};
const evClick = async (sel) => { await evaluate(`document.querySelector(${JSON.stringify(sel)}).scrollIntoView({ block: 'center' })`); await sleep(150); await clickOn(sel); };
const evOps = async () => (await calls()).filter((c) => c.cmd === 'doc_apply' && c.args.op.op === 'set_selector_evidence').map((c) => c.args.op);
for (const kind of ['wide', 'long', 'mat']) {
  const card = evCardOf(kind);
  const two = kind === 'long' ? [2, 40] : kind === 'mat' ? [0, 2] : [1, 3];
  const REASON = '하중·수명 조건에서 이 표의 값이 카탈로그 허용 범위 안이라 골랐다';
  CASES.push([`58h ${kind}: 쓴 줄 0개 — 안내 한 줄·줄마다 체크 상자·표는 접히지 않고, 쓴 값·선정 이유 값은 비어 있다`, () => withBrowser(async () => {
    await until('카드 보기', `!!document.querySelector('#regions .hb-card .hb-title')`);
    await evWidths(`${kind}-none`, async () => {
      ok(await evaluate(`document.querySelector('.hb-markhint')?.textContent === '쓴 줄을 누르면 근거로 남습니다' && !document.querySelector('.hb-used') && !document.querySelector('.hb-table.gated')`), '안내만 있고 쓴 값·접힘 없음');
      ok(await evaluate(`document.querySelectorAll('.hb-mark').length === ${card.tables[0].rows.length} && document.querySelector('.hb-reason-in').placeholder === '왜 이 값을 골랐는지 한 줄'`), '체크 상자 수·이유 칸 자리표시');
    });
  }, { doc: evDoc(kind), count: 2 })]);
  CASES.push([`58i ${kind}: 쓴 줄 2개 + 선정 이유 — 쓴 값이 머리 아래, 표는 한 줄로 접힘(펼치면 강조·쓴 줄은 5줄 밖에서도 보임), 안내는 없다`, () => withBrowser(async () => {
    await until('카드 보기', `!!document.querySelector('#regions .hb-card .hb-title')`);
    const pos = async () => evaluate(`(() => { const k = [...document.querySelector('.hb-card').children].map((c) => c.className.split(' ')[0]); return [k.indexOf('hb-head'), k.indexOf('hb-used'), k.indexOf('hb-reason-field')]; })()`);
    const [h, u, r] = await pos();
    ok(u === h + 1 && r === u + 1, `머리 → 쓴 값 → 선정 이유 순서 ${[h, u, r]}`);
    ok(await evaluate(`document.querySelector('.hb-reason-in').value === ${JSON.stringify(REASON)} && !document.querySelector('.hb-markhint') && document.querySelectorAll('.hb-used tbody tr, .hb-used tr:not(.sel-head)').length === 2`), '이유 값·안내 없음·쓴 줄 2');
    // 고른 것만 보기: 쓴 줄이 있는 카드는 접힌 채 — 표·요약은 안 보이고 쓴 값·이유·단추는 보인다. 눌러 펴면 표가 나오고 단추 글이 바뀐다.
    ok(await evaluate(`(() => { const b = document.querySelector('.hb-rest-btn'); return /^나머지 내용 보기 · 표 \\d+개$/.test(b.textContent) && b.getAttribute('aria-expanded') === 'false' && b.checkVisibility() && document.querySelector('.hb-used').checkVisibility() && document.querySelector('.hb-reason-in').checkVisibility() && [...document.querySelectorAll('.hb-rest .hb-table, .hb-rest .hb-gate')].every((e) => !e.checkVisibility()) && !document.querySelector('.hb-rest .hb-summary')?.checkVisibility(); })()`), '접힌 채: 표·요약 숨김, 쓴 값·이유·단추 보임');
    await evWidths(`${kind}-two-collapsed`);
    await evClick('.hb-rest-btn');
    await until('나머지 펼침', `document.querySelector('.hb-rest-btn').getAttribute('aria-expanded') === 'true' && document.querySelector('.hb-gate').checkVisibility()`);
    ok(await evaluate(`document.querySelector('.hb-rest-btn').textContent === '고른 것만 보기'`), '펼친 단추 글');
    ok(await evaluate(`/^전체 ${card.tables[0].rows.length}줄 · 쓴 줄 2 — 표 펼치기$/.test(document.querySelector('.hb-gate').textContent) && !document.querySelector('.hb-table .hb-scroll').checkVisibility()`), '접힘 한 줄');
    await evWidths(`${kind}-two`);
    await evClick('.hb-gate');
    await until('표 펼침', `document.querySelector('.hb-table .hb-scroll').checkVisibility()`);
    ok(await evaluate(`(() => { const rows = [...document.querySelectorAll('.hb-table .hb-grid tr.hb-marked')]; return rows.length === 2 && rows.every((r) => r.checkVisibility()) && rows.every((r) => getComputedStyle(r.children[1]).backgroundColor !== 'rgba(0, 0, 0, 0)'); })()`), '쓴 줄 둘이 보이고 강조 바탕이 있다(5줄 밖 포함)');
    await evWidths(`${kind}-two-open`);
    await evClick('.hb-rest-btn');
    await until('다시 접힘', `document.querySelector('.hb-rest-btn').getAttribute('aria-expanded') === 'false' && !document.querySelector('.hb-table').checkVisibility()`);
    ok(await evaluate(`document.querySelector('.hb-rest-btn').textContent.startsWith('나머지 내용 보기') && document.querySelector('.hb-used').checkVisibility()`), '다시 접기');
  }, { doc: evDoc(kind, two.map((r) => evEntry(card, r)), REASON), count: 2 })]);
  CASES.push([`58j ${kind}: 값 다름 — 쓴 줄 하나가 팩의 지금 값과 달라 '확인 필요' 줄이 뜨고 값은 저장된 그대로, 바꾸기 단추는 없다`, () => withBrowser(async () => {
    await until('카드 보기', `!!document.querySelector('#regions .hb-card .hb-title')`);
    ok(await evaluate(`document.querySelectorAll('.hb-stale-line').length === 1 && document.querySelector('.hb-stale-line .chip').textContent === '확인 필요 — 팩의 지금 값과 다릅니다' && document.querySelectorAll('.hb-used tr.hb-stale').length === 1`), '확인 필요 한 줄');
    ok(await evaluate(`[...document.querySelectorAll('.hb-used tr.hb-stale td')].some((t) => t.textContent === '옛 값') && ![...document.querySelectorAll('.hb-card button')].some((b) => /바꾸기/.test(b.textContent))`), '저장된 값 그대로·바꾸기 없음');
    await evWidths(`${kind}-stale`);
  }, { doc: evDoc(kind, [evEntry(card, two[0]), evEntry(card, two[1], true)], '이 줄 값은 팩이 고쳐진 뒤 다시 확인해야 한다'), count: 2 })]);
}
CASES.push(['58k 쓴 줄 표시 흐름: 줄 누름·키보드(Space) → set_selector_evidence(스냅숏) → 다시 그려도 강조·초점 유지, 5줄 밖 줄도 접힌 표에서 보임, 빼기, 선정 이유 Enter 한 번, 카드를 바꾸면 쓴 값만 사라지고 이유는 남음', () => withBrowser(async () => {
  await until('카드 보기', `!!document.querySelector('#regions .hb-card .hb-title')`);
  await cdp('Emulation.setDeviceMetricsOverride', { width: 800, height: 1600, deviceScaleFactor: 1, mobile: false });
  await sleep(400);
  const card = evCardOf('long');
  // 줄 누름(마우스)
  await evaluate(`document.querySelectorAll('.hb-mark')[1].click()`);
  await until('첫 op', `window.__calls.some((c) => c.cmd === 'doc_apply' && c.args.op.op === 'set_selector_evidence')`);
  let ops = await evOps();
  ok(JSON.stringify(ops[0]) === JSON.stringify({ op: 'set_selector_evidence', region: 's1', used: [evEntry(card, 1)] }), `op ${JSON.stringify(ops[0])}`);
  await until('쓴 값', `!!document.querySelector('.hb-used') && !document.querySelector('.hb-markhint') && document.querySelector('.hb-table.gated')`);
  // 접힌 표 펼침 → 키보드로 두 번째 줄(줄 번호 40, 5줄 밖은 펼치기 뒤)
  await evClick('.hb-gate');
  await until('표 펼침', `document.querySelector('.hb-table .hb-scroll').checkVisibility()`);
  await evClick('.hb-fold');
  await until('나머지 줄', `document.querySelectorAll('.hb-grid tr').length > 50 && [...document.querySelectorAll('.hb-grid tr.hb-more')].every((r) => r.checkVisibility())`);
  await evaluate(`document.querySelectorAll('.hb-mark')[40].focus()`);
  await press({ key: ' ', code: 'Space', vk: 32, text: ' ' });
  await until('둘째 op', `window.__calls.filter((c) => c.cmd === 'doc_apply' && c.args.op.op === 'set_selector_evidence').length === 2`);
  ops = await evOps();
  ok(JSON.stringify(ops[1].used) === JSON.stringify([evEntry(card, 1), evEntry(card, 40)]), `둘째 ${JSON.stringify(ops[1])}`);
  await until('다시 그림', `document.querySelectorAll('.hb-used tr:not(.sel-head)').length === 2`);
  ok(await evaluate(`document.activeElement?.className === 'hb-mark' && document.activeElement.dataset.mark.endsWith(':40') && document.activeElement.checked`), '다시 그려도 초점이 그 체크 상자에');
  ok(await evaluate(`document.querySelectorAll('.hb-grid tr.hb-marked').length === 2`), '강조 유지');
  // 다시 접어도(5줄만) 쓴 줄은 늘 보인다
  await evClick('.hb-fold');
  await until('5줄만', `[...document.querySelectorAll('.hb-grid tr.hb-more')].every((r) => !r.checkVisibility())`);
  ok(await evaluate(`[...document.querySelectorAll('.hb-grid tr.hb-marked')].length === 2 && [...document.querySelectorAll('.hb-grid tr.hb-marked')].every((r) => r.checkVisibility()) && [...document.querySelectorAll('.hb-table .hb-grid tr')].filter((r) => r.checkVisibility()).length === 1 + 5 + 1`), '머리 + 5줄 + 5줄 밖 쓴 줄 하나');
  // 선정 이유: 치고 Enter → used 키 없는 op 하나, 다시 그려도 글이 그대로
  await evClick('.hb-reason-in');
  await commitText('내구 수명 때문');
  await enter();
  await until('이유 op', `window.__calls.some((c) => c.cmd === 'doc_apply' && c.args.op.op === 'set_selector_evidence' && 'reason' in c.args.op)`);
  await sleep(300);
  ops = await evOps();
  const reasonOps = ops.filter((o) => 'reason' in o);
  ok(reasonOps.length === 1 && JSON.stringify(reasonOps[0]) === JSON.stringify({ op: 'set_selector_evidence', region: 's1', reason: '내구 수명 때문' }), `이유 op ${JSON.stringify(reasonOps)}`);
  ok(await evaluate(`document.querySelector('.hb-reason-in').value === '내구 수명 때문'`), '이유 글 유지');
  // 빼기
  await evClick('.hb-x');
  await until('빼기', `document.querySelectorAll('.hb-used tr:not(.sel-head)').length === 1`);
  ops = await evOps();
  ok(ops.at(-1).used.length === 1 && ops.at(-1).used[0].row === 40, `빼기 op ${JSON.stringify(ops.at(-1))}`);
  // 카드를 바꾸면 쓴 값은 사라지고 선정 이유는 남는다
  await cdp('Emulation.setDeviceMetricsOverride', { width: 360, height: 900, deviceScaleFactor: 1, mobile: false });
  await sleep(400);
  await evClick('.hb-nav-toggle');
  await until('목록 펼침', `document.querySelector('.hb-nav').offsetParent !== null`);
  await evaluate(`document.querySelector('.hb-pick-item[data-card="s45c"]').closest('.hb-grp').querySelector('summary').click()`);
  await until('묶음 펼침', `!!document.querySelector('.hb-pick-item[data-card="s45c"]')?.offsetParent`);
  await evaluate(`document.querySelector('.hb-pick-item[data-card="s45c"]').click()`);
  await until('새 카드', `document.querySelector('.hb-title')?.textContent === 'S45C 탄소강' && !document.querySelector('.hb-used')`);
  ok(await evaluate(`document.querySelector('.hb-reason-in').value === '내구 수명 때문'`), '이유는 남는다');
  const p = problems();
  ok(p.length === 0, p.join(' | '));
}, { doc: evDoc('long'), count: 2 })]);

// 58l(R0685): 열 하나뿐인 글 줄 표는 360 에서 줄바꿈해 끝까지 읽히고(가로 넘침 0·옆 굴림 안내 없음), '원본 값 확인 필요' 로 시작하는 표 note 는 쓴 줄로 표가 접혀도 표 아래에 보인다.
CASES.push(['58l 열 하나 표(360): 가로 넘침 0·안내 숨김·글이 줄바꿈 / 확인 필요 note 는 접힌 표에서도 보이고 보통 note 는 자세히 안', () => withBrowser(async () => {
  await until('카드 보기', `!!document.querySelector('#regions .hb-card .hb-title')`);
  await cdp('Emulation.setDeviceMetricsOverride', { width: 360, height: 1400, deviceScaleFactor: 1, mobile: false });
  await sleep(700);
  const got = await evaluate(`(() => { const t = document.querySelector('.hb-table'); const s = t.querySelector('.hb-scroll'); const tds = [...s.querySelectorAll('td:not(.hb-pick)')];
    return { over: document.documentElement.scrollWidth - innerWidth, scroll: [s.scrollWidth, s.clientWidth], hint: t.querySelector('.hb-hint').hidden, one: s.classList.contains('hb-one'), edge: s.getAttribute('data-edge'),
      wrapped: tds.every((d) => d.getBoundingClientRect().right <= s.getBoundingClientRect().right + 1) && tds[0].getBoundingClientRect().height > 40 }; })()`);
  ok(got.over <= 0 && got.scroll[0] <= got.scroll[1] + 1 && got.hint && got.one && !got.edge && got.wrapped, `한 칸 표 ${JSON.stringify(got)}`);
  const shot = process.env.EV_SHOTS;
  if (shot) { await mkdir(shot, { recursive: true }); const r = await evaluate(`(() => ({ x: 0, y: 0, width: innerWidth, height: Math.ceil(document.querySelector('#regions .region').getBoundingClientRect().bottom) + 24 }))()`); await writeFile(join(shot, 'one-col-360.png'), Buffer.from((await cdp('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { ...r, scale: 1 } })).data, 'base64')); }
  // 쓴 줄 표시 → 표가 접힌 한 줄이 되어도 경고 글은 보인다
  await evaluate(`document.querySelector('.hb-mark').click()`);
  await until('접힘', `!!document.querySelector('.hb-table.gated')`);
  ok(await evaluate(`(() => { const u = document.querySelector('.hb-used .hb-scroll'); return u.classList.contains('hb-one') && u.scrollWidth <= u.clientWidth + 1 && !document.querySelector('.hb-used .hb-hint'); })()`), '쓴 값의 한 칸 표도 굴림·안내 없음');
  const note = await evaluate(`(() => { const n = document.querySelector('.hb-table .hb-note-warn'); const more = document.querySelector('.hb-more-box'); return { shown: !!n && n.checkVisibility() && n.textContent, inMore: !!more && !!more.querySelector('.hb-note-warn'), plain: !!more && more.textContent.includes('그냥 설명') }; })()`);
  ok(note.shown === '원본 값 확인 필요 — 쪽 번호가 어긋남' && !note.inMore && note.plain, `경고 note ${JSON.stringify(note)}`);
  if (shot) { const r = await evaluate(`(() => ({ x: 0, y: 0, width: innerWidth, height: Math.ceil(document.querySelector('#regions .region').getBoundingClientRect().bottom) + 24 }))()`); await writeFile(join(shot, 'warn-note-360.png'), Buffer.from((await cdp('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { ...r, scale: 1 } })).data, 'base64')); }
  const p = problems();
  ok(p.length === 0, p.join(' | '));
}, { doc: (() => { const d = evDoc('mat'); const card = { ...d.results.s1.selector.report.card, tables: [{ title: '절 본문', columns: ['내용'], rows: [['용접 전에 이음부를 닦고 건조한 뒤 예열 온도를 확인한다. '.repeat(6)], ['두 번째 문장도 아주 길어서 좁은 폭에서는 반드시 줄바꿈이 되어야 한다. '.repeat(4)]], note: '원본 값 확인 필요 — 쪽 번호가 어긋남' }, { title: '보통 표', columns: ['A'], rows: [['x']], note: '그냥 설명' }] };
    d.results.s1 = { ...d.results.s1, selector: { ...d.results.s1.selector, report: { ...d.results.s1.selector.report, card } } }; d.cardReplies = { scm415: d.results.s1 }; return d; })(), count: 2 })]);

// 52g: 엔진 응답 모양의 지어낸 견본(partbook·procbook — 그림 포함)이 진짜 브라우저 파서로 카드·그림이 되는지. CARD_SHOTS=<폴더> 를 주면 어두운 판 × 폭 800·360 으로 찍어 둔다.
for (const file of ['made_partbook.json', 'made_procbook.json']) {
  const R = JSON.parse(await readFile(new URL(`./fixtures/${file}`, import.meta.url), 'utf8'));
  const realTool = { id: R.tool_id, title: R.tool_id === 'partbook' ? '구매품북' : '가공북', maker: '교재', status: '검증 완료', inputs: [
    { key: 'card', kind: 'chips', label: '카드', unit: '', value: R.card_id, options: R.report.items.filter((i) => i.key.startsWith('match_')).map((i) => ({ value: i.key.slice(6), label: i.name })) }] };
  const realResult = { text: R.report.headline, selector: { validity: 'complete', verdict: 'info', verdict_label: '참고', verdict_color: 'info', complete: true, report: R.report } };
  const realSummary = { id: 'd1', path: null, title: '', regions: [sview('s1', [{ pin: 'card', text: JSON.stringify(R.card_id) }], R.tool_id), mview('m1', 'a', 'a')], results: { s1: realResult }, warnings: [], cardTool: realTool };
  CASES.push([`52g 견본 응답(${R.tool_id} ${R.card_id}): 그림이 진짜 파서로 옮겨져 테마 색을 따르고(글·선 색이 비지 않고) 가로로 넘치지 않는다`, () => withBrowser(async () => {
    await until('카드 그림', `!!document.querySelector('#regions .hb-fig svg')`);
    const fig = await evaluate(`(() => { const f = document.querySelector('#regions .hb-fig svg'); const els = [f, ...f.querySelectorAll('*')];
      const cs = (e) => getComputedStyle(e);
      return { n: els.length, texts: els.filter((e) => e.localName === 'text').map((e) => [e.getAttribute('class'), e.textContent.length > 0, cs(e).fill]),
        bad: els.flatMap((e) => [...e.attributes].map((a) => a.name + '=' + a.value)).filter((a) => /^(on|style|href|xlink)/i.test(a) || /url\\(\\s*[^#\\s'"]|javascript:|\\\\/i.test(a)),
        marks: els.filter((e) => /(^| )(mf-fill|hb-mark)( |$)/.test(e.getAttribute('class') || '')).slice(0, 3).map((e) => cs(e).fill),
        axis: els.filter((e) => /(^| )hb-axis( |$)/.test(e.getAttribute('class') || '')).map((e) => [cs(e).stroke, cs(e).strokeDasharray, e.getAttribute('stroke-dasharray')]),
        dashed: els.filter((e) => e.hasAttribute('data-dashed')).length, edge: els.filter((e) => e.hasAttribute('data-edge')).length }; })()`);
    ok(fig.n > 20, `그림 요소 ${fig.n}`);
    ok(fig.bad.length === 0, `남은 나쁜 속성 ${fig.bad}`);
    ok(fig.texts.every(([, hasText, fill]) => hasText && fill !== 'none' && fill !== 'rgba(0, 0, 0, 0)'), `글 요소 색·글 ${JSON.stringify(fig.texts)}`);
    ok(fig.marks.every((f) => f !== 'none'), `면 색 ${fig.marks}`);
    ok(fig.axis.every(([stroke, dash, attr]) => stroke !== 'none' && (attr ? dash !== 'none' : dash === 'none')), `축 선 ${JSON.stringify(fig.axis)}`);
    ok(await evaluate(`document.documentElement.scrollWidth <= innerWidth`), '가로 넘침 없음');
    const p = problems();
    ok(p.length === 0, p.join(' | '));
    ok((await evaluate('window.__csp')).length === 0, '그림이 CSP 위반을 냄');
    const dir = process.env.CARD_SHOTS;
    if (dir) {
      await mkdir(dir, { recursive: true });
      for (const theme of ['dark']) for (const width of [800, 360]) {
        await cdp('Emulation.setDeviceMetricsOverride', { width, height: 3200, deviceScaleFactor: 1, mobile: false });
        await sleep(700);
        const r = await evaluate(`(() => ({ x: 0, y: 0, width: innerWidth, height: Math.ceil(document.querySelector('#regions .region').getBoundingClientRect().bottom) + 24 }))()`);
        const shot = await cdp('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { ...r, scale: 1 } });
        await writeFile(join(dir, `${R.tool_id}-${R.card_id}-${theme}-${width}.png`), Buffer.from(shot.data, 'base64'));
      }
      await cdp('Emulation.clearDeviceMetricsOverride');
    }
  }, { doc: realSummary, count: 2 })]);
}

// 52g-sym(R0737 1a): 구매품북 견본 응답(지어낸 값) — 표 바로 아래 '기호' 줄이 진짜 브라우저에서 보이고(표 아래·[AI 제안] 표지가 따로 보이는 색·가로 넘침 없음) 360px 어둡게·밝게에서 잘리지 않는다. CARD_SHOTS=<폴더> 면 같은 장면을 찍는다.
{
  const R = JSON.parse(await readFile(new URL('./fixtures/made_partbook.json', import.meta.url), 'utf8'));
  const realTool = { id: R.tool_id, title: '구매품북', maker: '교재', status: '검증 완료', inputs: [
    { key: 'card', kind: 'chips', label: '카드', unit: '', value: R.card_id, options: R.report.items.filter((i) => i.key.startsWith('match_')).map((i) => ({ value: i.key.slice(6), label: i.name })) }] };
  const realResult = { text: R.report.headline, selector: { validity: 'complete', verdict: 'info', verdict_label: '참고', verdict_color: 'info', complete: true, report: R.report } };
  const realSummary = { id: 'd1', path: null, title: '', regions: [sview('s1', [{ pin: 'card', text: JSON.stringify(R.card_id) }], R.tool_id), mview('m1', 'a', 'a')], results: { s1: realResult }, warnings: [], cardTool: realTool };
  const symText = R.report.items.find((i) => i.key === 'symbols_1').value_text;
  CASES.push(['52g-sym 견본 응답(partbook): 표 아래 기호 줄이 표 다음에 한 번 보이고 [AI 제안] 표지·가로 넘침 없음(360px 어둡게·밝게)', () => withBrowser(async () => {
    await until('기호 줄', `!!document.querySelector('#regions .hb-table .hb-sym')`);
    await cdp('Emulation.setDeviceMetricsOverride', { width: 360, height: 3200, deviceScaleFactor: 1, mobile: false });
    await sleep(500);
    const dir = process.env.CARD_SHOTS;
    if (dir) await mkdir(dir, { recursive: true });
    for (const theme of ['dark', 'light']) {
      await evaluate(`document.documentElement.setAttribute('data-theme', '${theme}')`);
      await sleep(400);
      const m = await evaluate(`(() => { const s = document.querySelector('#regions .hb-table .hb-sym'); const t = s.parentElement; const sc = t.querySelector('.hb-scroll');
        const sr = s.getBoundingClientRect(), tr = sc.getBoundingClientRect(); const ai = [...s.querySelectorAll('.hb-ai')];
        const bg = (e) => { for (let n = e; n; n = n.parentElement) { const c = getComputedStyle(n).backgroundColor; if (c && c !== 'rgba(0, 0, 0, 0)' && c !== 'transparent') return c; } return 'rgb(255,255,255)'; };
        return { n: document.querySelectorAll('#regions .hb-sym').length, text: s.textContent, below: sr.top >= tr.bottom - 1, inside: sr.left >= 0 && sr.right <= innerWidth + 1, shown: sr.height > 0,
          ai: ai.length, aiColor: ai[0] && getComputedStyle(ai[0]).color, textColor: getComputedStyle(s).color, bg: bg(s), over: document.documentElement.scrollWidth > innerWidth }; })()`);
      ok(m.n === 1 && m.shown, `기호 줄 수 ${m.n}`);
      ok(m.text === `기호 ${symText}`, `기호 줄 글 ${m.text}`);
      ok(m.below && m.inside, `표 아래·폭 안 ${JSON.stringify(m)}`);
      ok(m.ai >= 1 && m.aiColor !== m.textColor, `[AI 제안] 표지가 글과 다른 색 ${m.aiColor} / ${m.textColor}`);
      ok(!m.over, '가로 넘침 없음');
      if (dir) {
        const r = await evaluate(`(() => ({ x: 0, y: 0, width: innerWidth, height: Math.ceil(document.querySelector('#regions .region').getBoundingClientRect().bottom) + 24 }))()`);
        const shot = await cdp('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { ...r, scale: 1 } });
        await writeFile(join(dir, `${R.tool_id}-${R.card_id}-${theme}-360.png`), Buffer.from(shot.data, 'base64'));
      }
    }
    await evaluate(`document.documentElement.setAttribute('data-theme', 'dark')`);
    await cdp('Emulation.clearDeviceMetricsOverride');
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  }, { doc: realSummary, count: 2 })]);
}

// 52g-dims(R0737 1a): 같은 구매품북 견본의 2D 치수 그림(figure_dims_svg) — 3D 그림 옆(넓을 때)·아래(360px)에 보이고, hb-* 선·글자가 두 테마에서 배경과 구분되며 가로 넘침이 없다.
// CARD_SHOTS=<폴더> 면 같은 장면을 360px·900px × 어둡게·밝게로 찍는다.
{
  const R = JSON.parse(await readFile(new URL('./fixtures/made_partbook.json', import.meta.url), 'utf8'));
  const realTool = { id: R.tool_id, title: '구매품북', maker: '교재', status: '검증 완료', inputs: [
    { key: 'card', kind: 'chips', label: '카드', unit: '', value: R.card_id, options: R.report.items.filter((i) => i.key.startsWith('match_')).map((i) => ({ value: i.key.slice(6), label: i.name })) }] };
  const realResult = { text: R.report.headline, selector: { validity: 'complete', verdict: 'info', verdict_label: '참고', verdict_color: 'info', complete: true, report: R.report } };
  const realSummary = { id: 'd1', path: null, title: '', regions: [sview('s1', [{ pin: 'card', text: JSON.stringify(R.card_id) }], R.tool_id), mview('m1', 'a', 'a')], results: { s1: realResult }, warnings: [], cardTool: realTool };
  CASES.push(['52g-dims 견본 응답(partbook): 치수 그림이 3D 그림 옆·아래에 보이고 선·글자 색이 두 테마에서 배경과 다르며 가로 넘침 없음(360·900px)', () => withBrowser(async () => {
    await until('치수 그림', `!!document.querySelector('#regions .hb-figs .hb-fig svg[aria-label$="치수"]')`);
    const dir = process.env.CARD_SHOTS;
    if (dir) await mkdir(dir, { recursive: true });
    for (const width of [360, 900]) {
      await cdp('Emulation.setDeviceMetricsOverride', { width, height: 3200, deviceScaleFactor: 1, mobile: false });
      await sleep(500);
      for (const theme of ['dark', 'light']) {
        await evaluate(`document.documentElement.setAttribute('data-theme', '${theme}')`);
        await sleep(400);
        const m = await evaluate(`(() => { const row = document.querySelector('#regions .hb-figs'); const [a, b] = [...row.children].map((f) => f.getBoundingClientRect());
          const svg = row.querySelector('svg[aria-label$="치수"]'); const bg = (e) => { for (let n = e; n; n = n.parentElement) { const c = getComputedStyle(n).backgroundColor; if (c && c !== 'rgba(0, 0, 0, 0)' && c !== 'transparent') return c; } return 'rgb(255,255,255)'; };
          const t = svg.querySelector('text.hb-label'), d = svg.querySelector('.hb-dim:not(text)'), s = svg.getBoundingClientRect();
          return { n: document.querySelectorAll('#regions .hb-figs').length, caps: [...row.querySelectorAll('.hb-fig-cap')].map((c) => c.textContent), side: Math.abs(a.top - b.top) < 4 && b.left >= a.right - 1, stacked: b.top >= a.bottom - 1,
            inside: b.left >= -1 && b.right <= innerWidth + 1, w: Math.round(s.width), h: Math.round(s.height), bg: bg(row), text: t && getComputedStyle(t).fill, line: d && getComputedStyle(d).stroke, over: document.documentElement.scrollWidth > innerWidth }; })()`);
        ok(m.n === 1 && m.caps.join() === '형상,치수', `그림 상자·이름 ${JSON.stringify(m)}`);
        ok(width === 360 ? m.stacked : m.side, `${width}px 배치(${width === 360 ? '아래' : '옆'}) ${JSON.stringify(m)}`);
        ok(m.inside && m.w > 150 && m.h > 100 && !m.over, `폭 안·크기·가로 넘침 ${JSON.stringify(m)}`);
        ok(m.text && m.line && m.text !== 'none' && m.line !== 'none' && m.text !== m.bg && m.line !== m.bg, `${theme} 선·글자 색이 배경과 다름 ${JSON.stringify(m)}`);
        if (dir) {
          const r = await evaluate(`(() => ({ x: 0, y: 0, width: innerWidth, height: Math.ceil(document.querySelector('#regions .hb-figs').getBoundingClientRect().bottom) + 24 }))()`);
          const shot = await cdp('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { ...r, scale: 1 } });
          await writeFile(join(dir, `${R.tool_id}-${R.card_id}-dims-${theme}-${width}.png`), Buffer.from(shot.data, 'base64'));
        }
      }
    }
    await evaluate(`document.documentElement.setAttribute('data-theme', 'dark')`);
    await cdp('Emulation.clearDeviceMetricsOverride');
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  }, { doc: realSummary, count: 2 })]);
}

// 52h(R-sel-layout): 시안 A 두 칸 — 영역 폭이 넓으면 목록|카드·입력|결과, 좁으면(창이 아니라 영역 폭) 한 칸, 조건·자세히는 접혀 있다가 눌러서 펼친다, 찾기는 목록만 거른다. CARD_SHOTS=<폴더> 면 어두운 판 × 폭 800·360 으로 찍는다.
const LAYOUT_REAL = JSON.parse(await readFile(new URL('./fixtures/made_procbook.json', import.meta.url), 'utf8'));
const layoutCardTool = { id: 'procbook', title: '가공북', maker: '교재', status: '검증 완료', inputs: [
  { key: 'category', kind: 'chips', label: '분류', unit: '', value: 'any', options: [{ value: 'any', label: '전체' }, { value: 'cut', label: '절삭' }, { value: 'sheet', label: '판금' }] },
  { key: 'shape', kind: 'chips', label: '형상', unit: '', value: 'any', options: [{ value: 'any', label: '전체' }, { value: 'round', label: '원통' }] },
  { key: 'card', kind: 'chips', label: '카드', unit: '', value: LAYOUT_REAL.card_id, options: LAYOUT_REAL.report.items.filter((i) => i.key.startsWith('match_')).map((i) => ({ value: i.key.slice(6), label: i.name })) }] };
const layoutCardResult = { text: LAYOUT_REAL.report.headline, selector: { validity: 'complete', verdict: 'info', verdict_label: '참고', verdict_color: 'info', complete: true, report: LAYOUT_REAL.report } };
const layoutCardSummary = { id: 'd1', path: null, title: '', regions: [sview('s1', [{ pin: 'category', text: '"cut"' }, { pin: 'card', text: JSON.stringify(LAYOUT_REAL.card_id) }], 'procbook')], results: { s1: layoutCardResult }, warnings: [], cardTool: layoutCardTool };
const layoutCalcResult = { text: '이 조건에서 사용할 수 있습니다', selector: { validity: 'complete', verdict: 'pass', complete: true, verdict_label: '적합', verdict_color: 'ok',
  report: { big_number: { label: '수명', text: '12000 h', limit_text: '≥10000 h', ratio: 0.83, color: 'ok' },
    items: [{ key: 'life', name: '수명', status: 'pass', status_label: '통과', unit: 'h', value_state: 'finite', value_text: '12000', comparison: 'ge', allowed_text: '10000', source_refs: [{ formula_id: 'A15-43-(35)', page_pdf: 61, page_printed: '57' }] },
      { key: 'safety', name: '정적 안전계수', status: 'pass', status_label: '통과', value_state: 'finite', value_text: '6.4', comparison: 'ge', allowed_text: '3' }], cautions: ['주의 한 줄'] } } };
const layoutCalcTool = { ...TOOL, inputs: [{ key: 'load', kind: 'number', label: '축방향 하중', unit: 'N', value: 1000 }, { key: 'speed', kind: 'number', label: '회전 속도', unit: 'rpm', value: 300 }, { key: 'stroke', kind: 'number', label: '스트로크', unit: 'mm', value: 500 }] };
const layoutCalcSummary = { id: 'd1', path: null, title: '', regions: [sview('s1', [{ pin: 'load', text: '2000 N' }])], results: { s1: layoutCalcResult }, warnings: [], sceneTool: layoutCalcTool, scenes: {} };
const geom = (sel) => `(() => { const r = document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect(); return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, w: r.width, h: r.height }; })()`;
const setWidth = (width) => cdp('Emulation.setDeviceMetricsOverride', { width, height: 3200, deviceScaleFactor: 1, mobile: false });
const shootRegion = async (dir, name, theme, width) => {
  await setWidth(width);
  await sleep(700);
  const r = await evaluate(`(() => ({ x: 0, y: 0, width: innerWidth, height: Math.ceil(document.querySelector('#regions .region').getBoundingClientRect().bottom) + 24 }))()`);
  const shot = await cdp('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { ...r, scale: 1 } });
  await writeFile(join(dir, `${name}-${theme}-${width}.png`), Buffer.from(shot.data, 'base64'));
};
// 58m~58p(R0685 뒤이음 2): 같은 note 되풀이 줄이기·그림 줄어들기·출처 줄 나누기·좁은 폭 선택칸. FIX2_SHOTS=<폴더> 면 폭 800·360 으로 찍는다(어두운 판).
const fix2Shot = async (name, width) => {
  const dir = process.env.FIX2_SHOTS;
  if (!dir) return;
  await mkdir(dir, { recursive: true });
  await shootRegion(dir, name, 'dark', width);
};
const fix2CardDoc = (card) => {
  const report = { ...HB.report, card };
  const result = { text: report.headline, selector: { validity: 'complete', verdict: 'info', verdict_label: '참고', verdict_color: 'info', complete: true, report } };
  return { id: 'd1', path: null, title: '', regions: [sview('s1', [{ pin: 'card', text: '"scm415"' }], 'matbook'), mview('m1', 'a', 'a')], results: { s1: result }, warnings: [], cardTool: HB_TOOL };
};
const F2_W1 = "원본 값 확인 필요 — Size_mm = '255 ~ 250' 처럼 원본 값이 범위로 적혀 있어 읽은 값이 맞는지 원본에서 확인해야 한다", F2_W2 = '원본 값 확인 필요 — 이 표는 쪽 번호가 어긋난다', F2_P = '그냥 설명 — 이 표의 값은 20 ℃ 기준';
const f2Table = (title, note) => ({ title, columns: ['A', 'B'], rows: [['1', '2'], ['3', '4']], note });
const F2_CARD = { ...HB.report.card, figure_svg: '', tables: [f2Table('표 1', F2_W1), f2Table('표 2', F2_W1), f2Table('표 3', F2_W2), f2Table('표 4', F2_W1), f2Table('표 5', F2_P), f2Table('표 6', F2_P)] };
CASES.push(['58m 같은 note 되풀이: 첫 표만 온전하고 뒤 표는 한 줄 표시(경고 색 유지), 다른 글은 그대로, 보통 note 는 자세히 안, 가로 넘침 없음', () => withBrowser(async () => {
  await until('카드 보기', `document.querySelectorAll('#regions .hb-table').length === 6`);
  await evaluate(`document.querySelector('#regions .hb-more-box > summary').click(); 0`);
  for (const width of [800, 360]) {
    await setWidth(width);
    await sleep(500);
    const got = await evaluate(`(() => { const reg = document.querySelector('#regions .region').getBoundingClientRect();
      const warn = [...document.querySelectorAll('#regions .hb-table .hb-note-warn')];
      const more = [...document.querySelectorAll('#regions .hb-more-body > .hb-note')];
      return { warn: warn.map((n) => n.textContent), same: warn.map((n) => n.classList.contains('hb-note-same')), color: warn.map((n) => getComputedStyle(n).color), vis: warn.every((n) => n.checkVisibility()),
        oneLine: warn.filter((n) => n.classList.contains('hb-note-same')).map((n) => Math.round(n.getBoundingClientRect().height)), firstH: Math.round(warn[0].getBoundingClientRect().height),
        more: more.map((n) => n.textContent), inReg: [...warn, ...more].every((n) => n.getBoundingClientRect().right <= reg.right + 1), over: document.documentElement.scrollWidth - innerWidth }; })()`);
    ok(JSON.stringify(got.warn) === JSON.stringify([F2_W1, '위 표와 같은 주의', F2_W2, '위 표와 같은 주의']), `${width}: 경고 note ${JSON.stringify(got.warn)}`);
    ok(JSON.stringify(got.same) === '[false,true,false,true]' && got.vis, `${width}: 짧은 표시 표지 ${JSON.stringify(got.same)}`);
    ok(got.color[1] === got.color[0] && got.color[3] === got.color[0] && got.color[2] === got.color[0], `${width}: 경고 색 유지 ${JSON.stringify(got.color)}`);
    ok(got.oneLine.every((h) => h <= 22) && got.firstH > got.oneLine[0], `${width}: 짧은 표시는 한 줄 ${JSON.stringify([got.oneLine, got.firstH])}`);
    ok(JSON.stringify(got.more) === JSON.stringify([F2_P, '위 표와 같은 설명']), `${width}: 자세히 안 보통 note ${JSON.stringify(got.more)}`);
    ok(got.inReg && got.over <= 0, `${width}: 영역 안·가로 넘침 없음 ${JSON.stringify([got.inReg, got.over])}`);
    await fix2Shot('same-notes', width);
  }
  await cdp('Emulation.clearDeviceMetricsOverride');
  const p = problems();
  ok(p.length === 0, p.join(' | '));
}, { doc: fix2CardDoc(F2_CARD), count: 2 })]);
const F2_FIG_BOX = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 480 320" class="mf-svg"><rect class="mf-fill" x="10" y="10" width="460" height="300"/><text class="hb-label" x="20" y="40">단면 5 mm</text></svg>';
const F2_FIG_FIXED = '<svg xmlns="http://www.w3.org/2000/svg" width="480" height="320" class="mf-svg"><rect class="mf-fill" x="10" y="10" width="460" height="300"/><text class="hb-label" x="20" y="40">단면 5 mm</text></svg>';
for (const [tag, fig] of [['viewBox 있음', F2_FIG_BOX], ['viewBox 없음', F2_FIG_FIXED]]) {
  CASES.push([`58n 카드 그림(${tag}): 폭 360 에서 ${tag === 'viewBox 있음' ? '비율을 지키며 줄어 그림 오른쪽이 영역을 넘지 않는다' : '그림 칸 안에서만 옆으로 밀리고 칸은 영역을 넘지 않는다'}`, () => withBrowser(async () => {
    await until('카드 그림', `!!document.querySelector('#regions .hb-fig svg')`);
    for (const width of [800, 360]) {
      await setWidth(width);
      await sleep(500);
      const m = await evaluate(`(() => { const card = document.querySelector('#regions .hb-card').getBoundingClientRect(), fig = document.querySelector('#regions .hb-fig'), f = fig.getBoundingClientRect(), s = document.querySelector('#regions .hb-fig svg').getBoundingClientRect();
        return { cardRight: card.right, figRight: f.right, svgRight: s.right, svgW: s.width, svgH: s.height, scrolls: fig.scrollWidth > fig.clientWidth + 1, fixed: document.querySelector('#regions .hb-fig svg').classList.contains('hb-svg-fixed'), over: document.documentElement.scrollWidth - innerWidth }; })()`);
      ok(m.figRight <= m.cardRight + 1 && m.over <= 0, `${width}: 그림 칸이 영역 안 ${JSON.stringify(m)}`);
      if (tag === 'viewBox 있음') ok(m.svgRight <= m.cardRight + 1 && !m.fixed && Math.abs(m.svgH / m.svgW - 320 / 480) < 0.02 && (width !== 360 || m.svgW < 400), `${width}: 그림이 비율대로 줄었다 ${JSON.stringify(m)}`);
      else ok(m.fixed && m.svgW >= 399 && (width !== 360 || m.scrolls), `${width}: 못 줄이는 그림은 칸 안 굴림 ${JSON.stringify(m)}`);
      await fix2Shot(`figure-${tag === 'viewBox 있음' ? 'box' : 'fixed'}`, width);
    }
    await cdp('Emulation.clearDeviceMetricsOverride');
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  }, { doc: fix2CardDoc({ ...HB.report.card, figure_svg: fig, tables: [] }), count: 2 })]);
}
const f2CalcTool = { ...TOOL, inputs: [{ key: 'load', kind: 'number', label: '축방향 하중', unit: 'N', value: 1000 },
  { key: 'mount', kind: 'chips', label: '설치 방식', unit: '', value: 'df', options: [{ value: 'df', label: '테이퍼 롤러 베어링 정면 조합 설치(DF)' }, { value: 'db', label: '테이퍼 롤러 베어링 배면 조합 설치(DB)' }] },
  { key: 'cushion', kind: 'chips', label: '쿠션', unit: '', value: 'u', options: [{ value: 'u', label: '기본 — 우레탄 스토퍼(표준)' }, { value: 'r', label: '고무' }] }] };
const f2CalcResult = { text: '이 조건에서 사용할 수 없습니다', selector: { validity: 'complete', verdict: 'fail', complete: true, verdict_label: '부적합', verdict_color: 'error',
  report: { items: [{ key: 'dmn', name: 'DmN 판정', status: 'pass', status_label: '통과', value_state: 'finite', value_text: '47400', comparison: 'le', allowed_text: '70000',
    source_refs: [{ formula_id: '1569-④', page_pdf: 1 }, { formula_id: '1569-T3', page_pdf: 1 }, { formula_id: '916-theta1', page_printed: '916', page_pdf: 917 }] },
  { key: 'e', name: '운동에너지', status: 'fail', status_label: '부적합', value_state: 'finite', value_text: '0.45', comparison: 'le', allowed_text: '0.13', source_refs: [{ formula_id: '916-check_E', page_printed: '916', page_pdf: 917 }] }], cautions: [] } } };
const f2CalcDoc = { id: 'd1', path: null, title: '', regions: [sview('s1', [{ pin: 'load', text: '2000 N' }])], results: { s1: f2CalcResult }, warnings: [], sceneTool: f2CalcTool, scenes: {} };
CASES.push(['58o 계산 도구: 출처가 둘 이상이면 한 줄에 하나씩 쌓이고, 폭 360 에서 선택칸은 이름 아래 폭 전체(넓은 폭은 한 줄 그대로), 입력칸은 영역 안', () => withBrowser(async () => {
  await until('결과', `!!document.querySelector('#regions .sel-kpis') && document.querySelectorAll('#regions .sel-field').length === 3`);
  await setWidth(900);
  await sleep(400);
  await clickOn('#regions .sel-more-sum');
  await until('자세히 펼침', `document.querySelector('#regions .sel-more').open`);
  await evaluate(`document.querySelectorAll('#regions .sel-ref-fold').forEach((d) => { d.open = true; }); 0`);
  const rows = `(() => { const form = document.querySelector('#regions .sel-form').getBoundingClientRect();
    const fields = [...document.querySelectorAll('#regions .sel-field')].map((f) => { const l = f.querySelector('.sel-label').getBoundingClientRect(), i = f.querySelector('.sel-in').getBoundingClientRect(), r = f.getBoundingClientRect(); return { sel: f.querySelector('select') !== null, sameRow: Math.abs(l.top - i.top) < 12, stacked: i.top >= l.bottom - 1, inW: i.width, right: r.right }; });
    const refs = [...document.querySelectorAll('#regions .sel-ref-fold')].map((d) => { const c = [...d.querySelectorAll('.ref')].map((x) => x.getBoundingClientRect()); return { n: c.length, stacked: c.every((r, k) => k === 0 || r.top >= c[k - 1].bottom - 1), sameLeft: c.every((r) => Math.abs(r.left - c[0].left) < 1) }; });
    return { fields, refs, formRight: form.right, formW: form.width, over: document.documentElement.scrollWidth - innerWidth }; })()`;
  const wide = await evaluate(rows);
  ok(wide.fields.filter((f) => f.sel).every((f) => f.sameRow && !f.stacked), `폭 900: 선택칸은 한 줄 그대로 ${JSON.stringify(wide.fields)}`);
  ok(wide.refs.length === 2 && wide.refs[0].n === 3 && wide.refs.every((r) => r.stacked && r.sameLeft), `폭 900: 출처가 한 줄에 하나 ${JSON.stringify(wide.refs)}`);
  await fix2Shot('calc-refs-selects', 900);
  await setWidth(360);
  await sleep(500);
  const narrow = await evaluate(rows);
  ok(narrow.fields.filter((f) => f.sel).length === 2 && narrow.fields.filter((f) => f.sel).every((f) => f.stacked && f.inW >= narrow.formW * 0.9), `폭 360: 선택칸은 이름 아래 폭 전체 ${JSON.stringify(narrow.fields)} 폼 ${narrow.formW}`);
  ok(narrow.fields.filter((f) => !f.sel).every((f) => f.sameRow), `폭 360: 숫자 입력칸은 한 줄 그대로 ${JSON.stringify(narrow.fields)}`);
  ok(narrow.fields.every((f) => f.right <= narrow.formRight + 1) && narrow.over <= 0, `폭 360: 입력줄이 영역 안 ${JSON.stringify([narrow.formRight, narrow.fields.map((f) => f.right), narrow.over])}`);
  ok(narrow.refs.every((r) => r.stacked && r.sameLeft), `폭 360: 출처 한 줄에 하나 ${JSON.stringify(narrow.refs)}`);
  await fix2Shot('calc-refs-selects', 360);
  await cdp('Emulation.clearDeviceMetricsOverride');
  const p = problems();
  ok(p.length === 0, p.join(' | '));
}, { doc: f2CalcDoc, count: 1 })]);
CASES.push(['58p 편람 카드 조건 칸(분류·형상·카드 선택칸): 폭 360 에서 영역 오른쪽 경계를 넘지 않고 이름 아래 폭 전체', () => withBrowser(async () => {
  await until('카드 보기', `!!document.querySelector('#regions .hb-card .hb-title') && !!document.querySelector('#regions .sel-cond')`);
  await setWidth(360);
  await sleep(400);
  await clickOn('#regions .sel-cond');
  await until('조건 펼침', `getComputedStyle(document.querySelector('#regions .sel-form')).display !== 'none'`);
  await sleep(300);
  const m = await evaluate(`(() => { const reg = document.querySelector('#regions .region').getBoundingClientRect(), form = document.querySelector('#regions .sel-form').getBoundingClientRect();
    const f = [...document.querySelectorAll('#regions .sel-field')].filter((x) => x.checkVisibility()).map((x) => { const r = x.getBoundingClientRect(), u = x.querySelector('.sel-unit').getBoundingClientRect(), i = x.querySelector('.sel-in').getBoundingClientRect(), l = x.querySelector('.sel-label').getBoundingClientRect(); return { right: r.right, unitRight: u.right, inRight: i.right, stacked: i.top >= l.bottom - 1, w: i.width }; });
    return { regRight: reg.right, formRight: form.right, formW: form.width, f, over: document.documentElement.scrollWidth - innerWidth }; })()`);
  ok(m.f.length >= 2 && m.f.every((x) => x.right <= m.formRight + 1 && x.unitRight <= m.formRight + 1 && x.inRight <= m.formRight + 1) && m.formRight <= m.regRight + 1 && m.over <= 0, `폭 360: 칸이 경계 안 ${JSON.stringify(m)}`);
  ok(m.f.every((x) => x.stacked && x.w >= m.formW * 0.9), `폭 360: 선택칸 폭 전체 ${JSON.stringify(m)}`);
  await fix2Shot('card-category', 360);
  await setWidth(300); // 영역이 18em 보다 좁아도(확대·아주 좁은 창) 칸이 경계를 넘지 않는다
  await sleep(400);
  const nar = await evaluate(`(() => { const form = document.querySelector('#regions .sel-form').getBoundingClientRect(); return { formRight: form.right, regionRight: document.querySelector('#regions .region').getBoundingClientRect().right, over: [...document.querySelectorAll('#regions .sel-field')].filter((x) => x.checkVisibility() && x.getBoundingClientRect().right > form.right + 1).length, doc: document.documentElement.scrollWidth - innerWidth }; })()`);
  ok(nar.over === 0 && nar.formRight <= nar.regionRight + 1 && nar.doc <= 0, `폭 300: 칸이 경계 안 ${JSON.stringify(nar)}`);
  await cdp('Emulation.clearDeviceMetricsOverride');
  const p = problems();
  ok(p.length === 0, p.join(' | '));
}, { doc: layoutCardSummary, count: 1 })]);
CASES.push(['52h 편람 카드 두 칸: 넓으면 목록|카드·좁으면(창이 아니라 영역 폭) 한 칸, 조건은 접혀 있다 누르면 펼침, 찾기는 목록만 거른다(저장 없음), 가로 넘침 없음', () => withBrowser(async () => {
  await until('카드 보기', `!!document.querySelector('#regions .hb-card .hb-title') && !!document.querySelector('#regions .hb-nav')`);
  await setWidth(900);
  await sleep(300);
  await clickOn('#regions .hb-nav-toggle'); // 목록을 펼쳐야 두 칸
  await until('목록 펼침', `document.querySelector('#regions .hb-nav').offsetParent !== null`);
  let nav = await evaluate(geom('#regions .hb-nav-col')), main = await evaluate(geom('#regions .hb-main'));
  ok(nav.right <= main.left + 1 && Math.abs(nav.top - main.top) < 40, `넓은 영역은 목록 왼쪽·카드 오른쪽 ${JSON.stringify([nav, main])}`);
  ok(nav.h > 200, `목록 칸 높이 ${nav.h} — 작은 굴림 상자가 아니다`);
  // 영역 폭이 기준: 창은 넓은데 영역만 좁히면 한 칸
  await evaluate(`document.getElementById('regions').style.width = '420px'; 0`);
  await sleep(300);
  nav = await evaluate(geom('#regions .hb-nav-toggle')); main = await evaluate(geom('#regions .hb-main')); // 한 칸일 때 목록 칸은 자리를 만들지 않고(contents) 단추와 목록이 카드 앞·뒤로 흩어진다 — 단추로 잰다
  ok(main.top >= nav.bottom - 1 && Math.abs(main.left - nav.left) < 4, `좁은 영역은 한 칸 ${JSON.stringify([nav, main])}`);
  const list = await evaluate(geom('#regions .hb-nav'));
  ok(list.top >= main.bottom - 1, `regression_: 좁은 한 칸에서 목록이 열려 있어도 카드(그림·계산)가 목록 위 ${JSON.stringify([main, list])}`);
  await evaluate(`document.getElementById('regions').style.width = ''; 0`);
  await setWidth(360);
  await sleep(300);
  ok(await evaluate(`document.documentElement.scrollWidth <= innerWidth`), '좁은 창 가로 넘침 없음');
  await setWidth(900);
  await sleep(300);
  // 조건: 접힘 → 누르면 펼침(hidden 이 정말 안 보인다) → 다시 누르면 접힘
  ok(await evaluate(`document.querySelector('#regions .sel-cond').textContent === '조건 1 ▾' && getComputedStyle(document.querySelector('#regions .sel-form')).display === 'none'`), '조건 1 · 접힌 조건 칸이 안 보인다');
  ok(await evaluate(`getComputedStyle(document.querySelector('#regions select[aria-label="카드"]').closest('label')).display === 'none'`), 'card 칸은 목록이 대신해 숨김');
  // 입력·그림 칸이 둘 다 숨으면 빈 .sel-side 도 숨어 결과 칸이 격자 맨 위에 선다(176dbde 때와 같은 자리 — 8px 빈 줄 없음)
  const folded = await evaluate(`(() => ({ side: getComputedStyle(document.querySelector('#regions .sel-side')).display, gap: document.querySelector('#regions .sel-out').getBoundingClientRect().top - document.querySelector('#regions .sel-main').getBoundingClientRect().top }))()`);
  ok(folded.side === 'none' && Math.abs(folded.gap) < 0.5, `편람 조건이 접히면 결과 칸이 격자 맨 위(빈 줄 ${folded.gap}px, 입력 묶음 ${folded.side})`);
  await clickOn('#regions .sel-cond');
  await until('조건 펼침', `getComputedStyle(document.querySelector('#regions .sel-form')).display !== 'none'`);
  ok(await evaluate(`document.querySelector('#regions .sel-cond').getAttribute('aria-expanded') === 'true'`), 'aria-expanded');
  await clickOn('#regions .sel-cond');
  await until('조건 접힘', `getComputedStyle(document.querySelector('#regions .sel-form')).display === 'none'`);
  // 찾기: 목록만 거르고 저장 호출이 없다
  const before = (await calls()).filter((c) => c.cmd === 'doc_apply').length;
  const total = await evaluate(`document.querySelectorAll('#regions .hb-pick-item').length`);
  await evaluate(`(() => { const f = document.querySelector('#regions .sel-find'); f.value = '피막'; f.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  const shown = await evaluate(`[...document.querySelectorAll('#regions .hb-pick-item')].filter((b) => !b.hidden).length`);
  ok(shown >= 1 && shown < total, `찾기로 ${total} → ${shown}`);
  ok(await evaluate(`[...document.querySelectorAll('#regions .hb-grp')].filter((g) => !g.hidden).every((g) => g.open)`), '남은 묶음은 펼침');
  await evaluate(`(() => { const f = document.querySelector('#regions .sel-find'); f.value = 'zzzz없는글'; f.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  ok(await evaluate(`getComputedStyle(document.querySelector('#regions .hb-nav-empty')).display !== 'none' && [...document.querySelectorAll('#regions .hb-pick-item')].every((b) => b.offsetParent === null)`), '없으면 안내 글');
  ok((await calls()).filter((c) => c.cmd === 'doc_apply').length === before, '찾기는 저장하지 않는다');
  await evaluate(`(() => { const f = document.querySelector('#regions .sel-find'); f.value = ''; f.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  // 키보드: 첫 묶음 제목에서 ↓ 로 다음 정지점
  await evaluate(`document.querySelector('#regions .hb-grp-sum').focus()`);
  await press({ key: 'ArrowDown', code: 'ArrowDown', vk: 40 });
  ok(await evaluate(`document.activeElement !== document.querySelector('#regions .hb-grp-sum') && !!document.activeElement.closest('.hb-nav')`), '↓ 로 목록 안 다음 칸에 초점');
  const p = problems();
  ok(p.length === 0, p.join(' | '));
  const dir = process.env.CARD_SHOTS;
  if (dir) {
    await mkdir(dir, { recursive: true });
    await evaluate(`document.querySelector('#regions .sel-cond').click(); 0`);
    for (const theme of ['dark']) for (const width of [800, 360]) await shootRegion(dir, 'layout-card', theme, width);
    await cdp('Emulation.clearDeviceMetricsOverride');
  }
}, { doc: layoutCardSummary, count: 1 })]);
CASES.push(['52i 계산 도구 두 칸: 넓으면 입력|결과·좁으면 한 칸, 입력은 굴림 상자 없이 세로, 결론 다음 자세한 항목 표는 접혀 있다 누르면 펼침, 가로 넘침 없음', () => withBrowser(async () => {
  await until('결과', `!!document.querySelector('#regions .sel-kpis') && document.querySelectorAll('#regions .sel-field').length === 3`);
  await setWidth(900);
  await sleep(300);
  const form = await evaluate(geom('#regions .sel-form')), res = await evaluate(geom('#regions .sel-res'));
  ok(form.right <= res.left + 1 && Math.abs(form.top - res.top) < 40, `넓은 영역은 입력 왼쪽·결과 오른쪽 ${JSON.stringify([form, res])}`);
  ok(await evaluate(`(() => { const f = document.querySelector('#regions .sel-form'); return f.scrollHeight <= f.clientHeight + 1 && getComputedStyle(f).overflowY === 'visible'; })()`), '입력 칸은 굴림 상자가 아니다');
  const rows = await evaluate(`[...document.querySelectorAll('#regions .sel-field')].map((l) => l.getBoundingClientRect().top)`);
  ok(rows.every((t, i) => i === 0 || t > rows[i - 1]), `입력은 세로로 ${rows}`);
  ok(await evaluate(`document.querySelector('#regions .sel-kpis').textContent.includes('12000 h') && document.querySelector('#regions .sel-kpi-bar') !== null`), '결론: 대표 값·사용률 막대');
  ok(await evaluate(`!document.querySelector('#regions .sel-more').open`), '항목 표는 접혀 있다');
  ok(await evaluate(`(() => { const n = document.querySelector('#regions .sel-notes'); return !!n && !!n.offsetParent && !n.closest('.sel-more') && n.textContent.includes('주의 한 줄'); })()`), '주의 목록은 접지 않는다 — 자세히 밖에서 펼치지 않아도 보인다');
  await clickOn('#regions .sel-more-sum');
  await until('자세히 펼침', `document.querySelector('#regions .sel-more').open && !!document.querySelector('#regions .sel-more .sel-table').offsetParent`);
  // 항목 표는 오른쪽 칸 안에서 다 읽힌다: 가로 굴림 없음·상태 칩 한 줄·출처 칩이 칸 안에 보인다
  const fit = `(() => { const body = document.querySelector('#regions .sel-more-body'), b = body.getBoundingClientRect(), chip = document.querySelector('#regions .sel-status .chip').getBoundingClientRect(), ref = document.querySelector('#regions .sel-refs .sel-ref-sum').getBoundingClientRect(); return { scroll: body.scrollWidth - body.clientWidth, chipH: Math.round(chip.height), refIn: ref.left >= b.left - 1 && ref.right <= b.right + 1 && ref.height > 0, bodyW: Math.round(b.width) }; })()`;
  const f800 = await evaluate(fit);
  ok(f800.scroll <= 1 && f800.chipH <= 24 && f800.refIn, `오른쪽 칸 안에서 표가 다 보인다 ${JSON.stringify(f800)}`);
  ok(await evaluate(`!document.querySelector('#regions .sel-ref-fold').open && !document.querySelector('#regions .sel-ref-fold .ref').checkVisibility()`), '출처 칩은 접혀 있어 안 보인다');
  await clickOn('#regions .sel-ref-sum');
  await until('출처 펼침', `document.querySelector('#regions .sel-ref-fold').open && document.querySelector('#regions .sel-ref-fold .ref').checkVisibility()`);
  const fOpen = await evaluate(`(() => { const b = document.querySelector('#regions .sel-more-body').getBoundingClientRect(), r = document.querySelector('#regions .sel-ref-fold .ref').getBoundingClientRect(); return r.left >= b.left - 1 && r.right <= b.right + 1 && r.height > 0; })()`);
  ok(fOpen, '펼친 출처 칩이 칸 안에 보인다');
  await clickOn('#regions .sel-ref-sum');
  await evaluate(`document.getElementById('regions').style.width = '420px'; 0`);
  await sleep(300);
  const f2 = await evaluate(geom('#regions .sel-form')), r2 = await evaluate(geom('#regions .sel-res'));
  ok(r2.top >= f2.bottom - 1, `좁은 영역은 입력 → 결과 한 칸 ${JSON.stringify([f2, r2])}`);
  await evaluate(`document.getElementById('regions').style.width = ''; 0`);
  await setWidth(360);
  await sleep(300);
  ok(await evaluate(`document.documentElement.scrollWidth <= innerWidth`), '좁은 창 가로 넘침 없음');
  const f360 = await evaluate(fit);
  ok(f360.scroll <= 1 && f360.chipH <= 24 && f360.refIn, `폭 360 에서도 상태·출처에 닿는다 ${JSON.stringify(f360)}`);
  const p = problems();
  ok(p.length === 0, p.join(' | '));
  const dir = process.env.CARD_SHOTS;
  if (dir) {
    await mkdir(dir, { recursive: true });
    for (const theme of ['dark']) for (const width of [800, 360]) await shootRegion(dir, 'layout-calc', theme, width); // 자세히 펼침
    await evaluate(`document.querySelector('#regions .sel-more-sum').click(); 0`);
    for (const theme of ['dark']) for (const width of [800, 360]) await shootRegion(dir, 'layout-calc-closed', theme, width); // 자세히 접음
    await cdp('Emulation.clearDeviceMetricsOverride');
  }
}, { doc: layoutCalcSummary, count: 1 })]);
// 52j: 묵은 값(stale) 응답의 경고와 미완료 대기 줄은 자세히를 펼치지 않아도 보인다. CARD_SHOTS=<폴더> 면 같은 장면을 찍는다.
const layoutStaleResult = { ...layoutCalcResult, selector: { ...layoutCalcResult.selector, validity: 'stale', report: { ...layoutCalcResult.selector.report, pending: ['안전계수는 입력이 비어 이 결과에서 빠졌습니다'] } } };
CASES.push(['52j 계산 도구 묵은 값: 묵은 값 경고와 대기 줄이 접힌 자세히 밖에 보인다(값은 흐림)', () => withBrowser(async () => {
  await until('결과', `!!document.querySelector('#regions .sel-kpis') && !!document.querySelector('#regions .sel-notes')`);
  await setWidth(900);
  await sleep(300);
  ok(await evaluate(`!document.querySelector('#regions .sel-more').open`), '자세히는 접혀 있다');
  const shown = await evaluate(`(() => { const n = document.querySelector('#regions .sel-notes'); return { vis: !!n.offsetParent && !n.closest('.sel-more'), text: n.textContent }; })()`);
  ok(shown.vis && shown.text.includes('카탈로그가 바뀌어 결과가 달라질 수 있음') && shown.text.includes('안전계수는 입력이 비어'), `주의 줄이 펼치지 않아도 보인다 ${JSON.stringify(shown)}`);
  const p = problems();
  ok(p.length === 0, p.join(' | '));
  const dir = process.env.CARD_SHOTS;
  if (dir) {
    await mkdir(dir, { recursive: true });
    for (const theme of ['dark']) for (const width of [800, 360]) await shootRegion(dir, 'layout-calc-stale', theme, width);
    await cdp('Emulation.clearDeviceMetricsOverride');
  }
}, { doc: { ...layoutCalcSummary, results: { s1: layoutStaleResult } }, count: 1 })]);

// 52k: 엔진 응답 모양의 지어낸 견본(긴 값·식·출처·해석 메모가 든 한 건)으로 자세한 항목 표가 어느 폭에서도 글이 옆 칸 위에 겹치거나 칸을 넘치거나 칩이 잘리거나 가로로 굴러가지 않고, 해석 메모는 자세히 안에 있어 '자세히'가 결과 가까이 있다.
// SEL_REAL_JSON=<{도구: 응답}> SEL_REAL_TOOLS=a,b 를 주면 그 응답들로 같은 재기를 하고 한 줄씩 찍는다(SEL_REAL_SHOTS=<폴더> 면 펼친 채 어두운 판 × 폭 800·360 으로 찍는다).
const REAL_CALC = process.env.SEL_REAL_JSON ? JSON.parse(await readFile(process.env.SEL_REAL_JSON, 'utf8')) : { ballscrew: JSON.parse(await readFile(new URL('./fixtures/made_calc.json', import.meta.url), 'utf8')) };
function selFit() {
  const q = (s) => document.querySelector('#regions ' + s);
  const body = q('.sel-more-body'), res = q('.sel-res'), sum = q('.sel-more-sum'), br = body.getBoundingClientRect();
  const overlap = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1;
  let overlapRows = 0, overflowCells = 0, cutChips = 0, splitChips = 0, rows = 0;
  for (const tr of body.querySelectorAll('.sel-table tr:not(.sel-head)')) {
    rows += 1;
    const cells = [...tr.children].map((c) => { const range = document.createRange(); range.selectNodeContents(c); return { c, cr: c.getBoundingClientRect(), rects: [...range.getClientRects()].filter((r) => r.width > 0) }; });
    let bad = false;
    for (const a of cells) {
      if (a.rects.some((r) => r.right > a.cr.right + 1 || r.left < a.cr.left - 1 || r.right > br.right + 1) || a.c.scrollWidth > a.c.clientWidth + 1) overflowCells += 1;
      for (const b of cells) if (a !== b && a.rects.some((r) => b.rects.some((s) => overlap(r, s)))) bad = true;
    }
    if (bad) overlapRows += 1;
    for (const chip of tr.querySelectorAll('.chip, .ref')) if (chip.scrollWidth > chip.clientWidth + 1 || chip.getBoundingClientRect().right > br.right + 1 || (chip.classList.contains('chip') && chip.getBoundingClientRect().height > 24)) cutChips += 1;
  }
  // 펼친 칩이 한가운데서 줄을 바꾸면(조각 둘 이상) 센다 — 칸보다 긴 칩은 칩 안에서 바뀌어도 되므로 뺀다
  for (const chip of body.querySelectorAll('.sel-ref-fold[open] .ref')) if (chip.getClientRects().length > 1 && chip.getBoundingClientRect().width < br.width - 24) splitChips += 1;
  return { rows, overlapRows, overflowCells, cutChips, splitChips, scroll: body.scrollWidth - body.clientWidth, doc: document.documentElement.scrollWidth - innerWidth, sumTop: Math.round(sum.getBoundingClientRect().top - res.getBoundingClientRect().top), sumTableH: Math.round(res.querySelector('.sel-sum')?.getBoundingClientRect().height ?? 0), tableH: Math.round(body.getBoundingClientRect().height) };
}
for (const name of (process.env.SEL_REAL_TOOLS || 'ballscrew').split(',').filter(Boolean)) {
  const rep = REAL_CALC[name];
  const realCalcResult = { text: rep.headline || '', selector: { validity: 'complete', verdict: rep.verdict || 'pass', complete: true, verdict_label: rep.verdict_label || '적합', verdict_color: rep.verdict_color || 'ok', report: rep } };
  const realCalcTool = { ...TOOL, id: name, inputs: [{ key: 'load', kind: 'number', label: '축방향 하중', unit: 'N', value: 1000 }] };
  const realCalcDoc = { id: 'd1', path: null, title: '', regions: [sview('s1', [{ pin: 'load', text: '2000 N' }], name)], results: { s1: realCalcResult }, warnings: [], sceneTool: realCalcTool, scenes: {} };
  CASES.push([`52k 계산 도구 견본 응답(${name}): 폭 800·360·영역 520 에서 겹친 글 0·넘친 글 0·잘린 칩 0·가로 굴림 0, 자세히가 결과 가까이`, () => withBrowser(async () => {
    await until('결과', `!!document.querySelector('#regions .sel-more')`);
    await evaluate(`document.querySelector('#regions .sel-more').open = true; 0`);
    const nNotes = rep.notes ? rep.notes.length : 0;
    for (const [width, rw] of [[800, ''], [360, ''], [900, '520px']]) {
      await setWidth(width);
      await evaluate(`document.getElementById('regions').style.width = '${rw}'; 0`);
      await sleep(400);
      const m = await evaluate(`(${selFit})()`);
      if (process.env.SEL_REAL_JSON) console.log('FIT', name, width, rw, JSON.stringify(m));
      ok(m.overlapRows === 0 && m.overflowCells === 0 && m.cutChips === 0 && m.scroll <= 1 && m.doc <= 0, `폭 ${width}${rw ? ' 영역 ' + rw : ''}: ${JSON.stringify(m)}`);
      // 판정 요약 표(감사 2612 지적 9)는 결론 아래 늘 보이는 몫이라 거리에서 뺀다 — 해석 메모가 접힘 밖에 나오면 여전히 걸린다
      ok(m.sumTop - m.sumTableH <= 420, `자세히가 결과 위에서 ${m.sumTop}px(요약 표 ${m.sumTableH}px 제외) — 해석 메모가 접힘 밖에 나왔다`);
      await evaluate(`document.querySelectorAll('#regions .sel-ref-fold').forEach((d) => { d.open = true; }); 0`);
      await sleep(150);
      const mo = await evaluate(`(${selFit})()`);
      if (process.env.SEL_REAL_JSON) console.log('FIT펼침', name, width, rw, JSON.stringify(mo));
      ok(mo.overlapRows === 0 && mo.overflowCells === 0 && mo.cutChips === 0 && mo.splitChips === 0 && mo.scroll <= 1 && mo.doc <= 0, `폭 ${width}${rw ? ' 영역 ' + rw : ''} 출처 모두 펼침: ${JSON.stringify(mo)}`);
      ok(mo.tableH > m.tableH, `접힘 ${m.tableH}px < 펼침 ${mo.tableH}px`);
      console.log('HEIGHT', name, width, rw, '접힘', m.tableH, '펼침', mo.tableH);
      await evaluate(`document.querySelectorAll('#regions .sel-ref-fold').forEach((d) => { d.open = false; }); 0`);
    }
    ok(await evaluate(`(() => { const d = document.querySelector('#regions .sel-more'); return [...d.querySelectorAll('.n-note')].length === ${nNotes} && ![...document.querySelectorAll('#regions .n-note')].some((n) => !n.closest('.sel-more')); })()`), `해석 메모 ${nNotes}줄은 모두 자세히 안`);
    ok(await evaluate(`document.querySelector('#regions .sel-more-sum').textContent.includes('해석 메모 ${nNotes}줄') || ${nNotes} === 0`), '요약 글이 메모 줄 수를 센다');
    const p = problems();
    ok(p.length === 0, p.join(' | '));
    const dir = process.env.SEL_REAL_SHOTS;
    if (dir) {
      await mkdir(dir, { recursive: true });
      await evaluate(`document.getElementById('regions').style.width = ''; 0`);
      for (const theme of ['dark']) for (const width of [800, 360]) { await shootRegion(dir, `real-${name}`, theme, width); }
      // 출처 접기: 모두 접힌 것과 모두 펼친 것. 파일 이름 refs2-<접힘|펼침>-<판>-<폭>.png (SEL_REAL_SHOTS 를 주면)
      for (const [state, open] of [['접힘', false], ['펼침', true]]) {
        await evaluate(`document.querySelectorAll('#regions .sel-ref-fold').forEach((d) => { d.open = ${open}; }); 0`);
        for (const theme of ['dark']) for (const width of [800, 360]) await shootRegion(dir, `refs2-${state}`, theme, width);
      }
      await cdp('Emulation.clearDeviceMetricsOverride');
    }
  }, { doc: realCalcDoc, count: 1 })]);
}

// 52l(R-toolfigs): 계산 도구 구조 그림 — 팩의 정적 자료(selector_figure)가 입력 칸 아래 '구조 그림' 접힘 칸에 보인다. 선정기 볼나사 구조 그림(우리가 그린 그림)과 52k 의 실제 응답으로,
// 넓으면 왼쪽 칸 입력 아래·좁으면 입력 아래 결과 위, 어느 폭·판에서도 겹침·넘침·잘림·가로 굴림 없이 색 클래스(mf-*·hb-*)가 이 자리에서 먹는다. FIG_SHOTS=<폴더> 면 어두운 판 × 폭 800·360 으로 찍는다(fig-<판>-<폭>.png).
const FIG_TEXT = await readFile(new URL('./fixtures/toolfig/ballscrew_figure.json', import.meta.url), 'utf8');
function figFit() {
  const q = (s) => document.querySelector('#regions ' + s);
  const fig = q('.sel-fig'), body = q('.sel-fig-body'), form = q('.sel-form'), res = q('.sel-res'), svg = fig.querySelector('svg'), cap = q('.sel-fig-cap');
  const r = (e) => e.getBoundingClientRect();
  const overlap = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1;
  const labels = [...svg.querySelectorAll('.hb-label')].map((l) => r(l)).filter((l) => l.width > 0);
  let labelOverlap = 0;
  labels.forEach((a, i) => labels.forEach((b, j) => { if (i < j && overlap(a, b)) labelOverlap += 1; }));
  const b = r(body), s = r(svg), f = r(fig), fo = r(form), re = r(res);
  return {
    shown: fig.checkVisibility(), open: fig.open, svgW: Math.round(s.width), svgH: Math.round(s.height), labels: labels.length, labelPx: +(13 * s.width / 480).toFixed(1),
    scroll: body.scrollWidth - body.clientWidth, doc: document.documentElement.scrollWidth - innerWidth,
    overlapForm: overlap(f, fo), overlapRes: overlap(f, re), aboveForm: f.bottom <= fo.top + 1, sameColumn: Math.abs(f.left - fo.left) < 2, resRight: re.left >= f.right - 1, resBelow: re.top >= f.bottom - 1,
    svgIn: s.left >= b.left - 1 && s.right <= b.right + 1, capIn: r(cap).left >= b.left - 1 && r(cap).right <= b.right + 1,
    labelsIn: labels.every((l) => l.left >= b.left - 1 && l.right <= b.right + 1), labelOverlap,
    labelFill: getComputedStyle(svg.querySelector('.hb-label')).fill, bodyFill: getComputedStyle(svg.querySelector('.mf-fill')).fill, lineStroke: getComputedStyle(svg.querySelector('.mf-line')).stroke,
  };
}
const figDoc = (figures) => ({ ...realCalcDocOf('ballscrew'), figures });
function realCalcDocOf(name) {
  const rep = REAL_CALC[name];
  const res = { text: rep.headline || '', selector: { validity: 'complete', verdict: rep.verdict || 'pass', complete: true, verdict_label: rep.verdict_label || '적합', verdict_color: rep.verdict_color || 'ok', report: rep } };
  return { id: 'd1', path: null, title: '', regions: [sview('s1', [{ pin: 'load', text: '2000 N' }], name), mview('m1', 'a', 'a')], results: { s1: res }, warnings: [], sceneTool: { ...TOOL, id: name, inputs: [{ key: 'load', kind: 'number', label: '축방향 하중', unit: 'N', value: 1000 }] }, scenes: {} };
}
CASES.push(['52l 계산 도구 구조 그림: 입력 위(왼쪽 칸)·넓으면 결과는 오른쪽·좁으면 그림 아래 결과 위, 접으면 가려지고, 겹침·넘침·잘림·가로 굴림 0, 색 클래스가 먹고 판에 따라 바뀐다', () => withBrowser(async () => {
  await until('그림 칸', `!!document.querySelector('#regions .sel-fig svg') && document.querySelector('#regions .sel-fig').checkVisibility()`);
  ok((await calls()).filter((c) => c.cmd === 'selector_figure').length === 1, '도구마다 한 번 부른다');
  const fills = {};
  for (const theme of ['dark']) {
    for (const [width, rw] of [[800, ''], [360, ''], [900, '520px']]) {
      await setWidth(width);
      await evaluate(`document.getElementById('regions').style.width = '${rw}'; 0`);
      await sleep(400);
      const m = await evaluate(`(${figFit})()`);
      const where = `${theme} 폭 ${width}${rw ? ' 영역 ' + rw : ''}: ${JSON.stringify(m)}`;
      console.log('FIG', where);
      ok(m.shown && m.open && m.svgW > 100 && m.svgH > 60 && m.labels >= 7, `그림이 보인다 ${where}`);
      ok(m.scroll <= 1 && m.doc <= 0 && m.svgIn && m.capIn && m.labelsIn, `넘침·가로 굴림·잘림 0 ${where}`);
      ok(!m.overlapForm && !m.overlapRes && m.aboveForm && m.sameColumn, `regression_: 그림이 입력 칸 위(같은 칸) ${where}`);
      ok(m.labelOverlap === 0, `글끼리 겹침 0 ${where}`);
      ok(width === 800 ? m.resRight : m.resBelow, `${width === 800 ? '넓으면 결과는 오른쪽 칸' : '좁으면 그림 아래·결과 위'} ${where}`);
      ok(m.labelFill !== 'rgb(0, 0, 0)' && m.labelFill !== 'none' && m.bodyFill !== 'none' && m.bodyFill !== 'rgb(0, 0, 0)' && m.lineStroke !== 'none', `색 클래스가 먹는다 ${where}`);
      fills[`${theme}${width}${rw}`] = [m.labelFill, m.bodyFill];
    }
  }
  await evaluate(`document.getElementById('regions').style.width = ''; 0`);
  const dir = process.env.FIG_SHOTS;
  if (dir) {
    await mkdir(dir, { recursive: true });
    for (const theme of ['dark']) for (const width of [800, 360]) await shootRegion(dir, 'fig', theme, width);
    await cdp('Emulation.clearDeviceMetricsOverride');
  }
  // 접으면 그림이 가려지고, 입력을 고쳐 다시 그려도 접힌 채·같은 노드, 펼치면 돌아온다
  await clickOn('#regions .sel-fig-sum');
  await until('접힘', `!document.querySelector('#regions .sel-fig').open && !document.querySelector('#regions .sel-fig svg').checkVisibility()`);
  await evaluate(`window.__figSvg = document.querySelector('#regions .sel-fig svg'); (() => { const i = document.querySelector('#regions .sel-in'); i.value = '2500 N'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await until('다시 그림', `(window.__calls || []).some((c) => c.cmd === 'doc_apply')`);
  await sleep(500);
  ok(await evaluate(`!document.querySelector('#regions .sel-fig').open && document.querySelector('#regions .sel-fig svg') === window.__figSvg`), '다시 그려도 접힌 채·그림 노드는 그대로(새로 붙지 않는다)');
  await clickOn('#regions .sel-fig-sum');
  await until('펼침', `document.querySelector('#regions .sel-fig svg').checkVisibility()`);
  ok((await calls()).filter((c) => c.cmd === 'selector_figure').length === 1, '다시 그려도 그림은 다시 받지 않는다');
  ok(await evaluate(`document.querySelectorAll('#regions .sel-fig').length === 1`), '그림 칸은 하나');
  const p = problems();
  ok(p.length === 0, p.join(' | '));
}, { doc: figDoc({ ballscrew: FIG_TEXT }), count: 2 })]);
CASES.push(['52m 계산 도구 구조 그림: 그림 없는 도구·명령 실패·모양이 틀린 글은 칸이 없고 영역은 그대로(결과 표·가로 넘침 없음)', async () => {
  for (const [what, figures] of [['그림 없음', {}], ['모양이 틀린 글', { ballscrew: '{"title":"t"}' }]]) {
    await withBrowser(async () => {
      await until('결과', `!!document.querySelector('#regions .sel-more')`);
      await sleep(300);
      ok(await evaluate(`(() => { const f = document.querySelector('#regions .sel-fig'); return !!f && f.hidden && f.offsetParent === null && !f.querySelector('svg') && f.querySelector('.sel-fig-body').children.length === 0; })()`), `${what}: 칸이 없다`);
      ok((await calls()).filter((c) => c.cmd === 'selector_figure').length === 1, `${what}: 그래도 한 번만 물어본다`);
      for (const width of [800, 360]) {
        await setWidth(width);
        await sleep(300);
        ok(await evaluate(`document.documentElement.scrollWidth <= innerWidth && !!document.querySelector('#regions .sel-kpis').offsetParent`), `${what}: 폭 ${width} 결과 그대로·가로 넘침 없음`);
      }
      const p = problems();
      ok(p.length === 0, p.join(' | '));
    }, { doc: figDoc(figures), count: 2 });
  }
}]);

CASES.push(['53 내 선정기 탭: 메뉴로 열면 같은 창의 탭·목록·오류 줄·열기·계산 결과·키 이동·닫으면 문서로 돌아옴', () => withBrowser(async () => {
  await openMysel();
  await until('내 선정기 탭', `document.body.dataset.view === 'mysel' && document.querySelector('#tabs [role=tab][aria-selected=true]')?.textContent.includes('내 선정기')`);
  await until('목록', `document.querySelectorAll('#mysel-view .msel-item').length === 2`);
  ok(await evaluate(`[...document.querySelectorAll('#mysel-view .msel-errors li')].map((e) => e.textContent).join() === 'bad.mdsel: JSON 이 아닙니다'`), '읽지 못한 정의 줄');
  ok(await evaluate(`document.querySelector('#mysel-view .msel-item').textContent.includes('PDF 1개')`), 'PDF 유무');
  ok((await calls()).some((c) => c.cmd === 'mysel_list'), 'mysel_list 호출');
  await clickOn('#mysel-view .msel-item');
  await until('계산 결과', `document.querySelector('#mysel-view .msel-table')?.textContent.includes('부품1') && document.querySelector('#mysel-view .msel-table').textContent.includes('4.5') && document.querySelector('#mysel-view .msel-table').textContent.includes('강도 통과')`);
  const run = (await calls()).filter((c) => c.cmd === 'mysel_run').at(-1);
  ok(JSON.stringify(run.args) === JSON.stringify({ id: 'a.one', values: '{"x":2}' }), `계산 인자 ${JSON.stringify(run.args)}`);
  ok(await evaluate(`document.querySelector('#mysel-view input').value === '2' && document.querySelector('#mysel-view .msel-counts').textContent === '적합 1 · 보류 0 · 제외 0'`), '입력 칸·개수 글');
  await evaluate(`document.querySelector('#mysel-view .msel-item').focus()`);
  await press({ key: 'ArrowDown', code: 'ArrowDown', vk: 40 });
  ok(await evaluate(`document.activeElement === document.querySelectorAll('#mysel-view .msel-item')[1]`), '↓ 로 다음 정의에 초점');
  ok(await evaluate(`document.documentElement.scrollWidth <= innerWidth`), '가로 넘침 없음');
  await evaluate(`window.__summaryReply = ${JSON.stringify(summary)}`); // 닫은 뒤 원래 문서 d1 의 요약
  const runsBefore = (await calls()).filter((c) => c.cmd === 'mysel_run').length;
  await evaluate(`(() => { const i = document.querySelector('#mysel-view input'); i.value = '9'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`); // 예약 계산(250ms)
  await clickOn('#close');
  await until('문서로 돌아옴', `document.body.dataset.view !== 'mysel'`);
  ok(await evaluate(`![...document.querySelectorAll('#tabs .tt')].some((e) => e.textContent === '내 선정기')`), '탭이 없어짐');
  await until('원래 문서 탭이 선택되고 본문이 그려짐', `document.querySelector('#tabs [role=tab][aria-selected=true]') && !document.querySelector('#tabs [role=tab][aria-selected=true]').textContent.includes('내 선정기') && document.querySelectorAll('#regions > *').length > 0`);
  await new Promise((r) => setTimeout(r, 500));
  ok((await calls()).filter((c) => c.cmd === 'mysel_run').length === runsBefore, '닫은 뒤에는 예약한 계산이 불리지 않는다');
  ok(!(await cmds()).some((c) => c === 'doc_close' || c === 'project_close'), '내 선정기 탭을 닫아도 문서·프로젝트 닫기 명령은 없다');
  const p = problems();
  ok(p.length === 0, p.join(' | '));
})]);
CASES.push(['54 내 선정기 가져오기: 충돌이면 확인(기본 취소)·취소하면 바꾸지 않고·바꾸기면 같은 경로로 replace', () => withBrowser(async () => {
  await openMysel();
  await until('목록', `document.querySelectorAll('#mysel-view .msel-item').length === 2`);
  await evaluate(`window.__pickTo = 'C:/in.mdsel'; window.__myselImport = { status: 'conflict', id: 'a.one', name: '첫째 정의', pdf_count: 0, warnings: [], problems: [] }; window.__myselDone = { status: 'imported', id: 'a.one', name: '첫째 정의', pdf_count: 0, warnings: [], problems: [] };`);
  const importCalls = async () => (await calls()).filter((c) => c.cmd === 'mysel_import').map((c) => c.args.replace);
  await clickOn('#mysel-view .msel-bar button:nth-of-type(1)');
  await until('충돌 확인', `!document.getElementById('ask').hidden && document.querySelector('#ask-text').textContent.includes('내용이 다릅니다')`);
  ok(await evaluate(`document.activeElement?.textContent === '취소'`), '기본 초점은 취소');
  await enter();
  await until('취소 글', `Array.from(document.querySelectorAll('.otoast-text'), (e) => e.textContent).join(' ').includes('바꾸지 않았습니다')`);
  ok(JSON.stringify(await importCalls()) === '[false]', `취소하면 replace 호출 없음: ${JSON.stringify(await importCalls())}`);
  await clickOn('#mysel-view .msel-bar button:nth-of-type(1)');
  await until('충돌 확인 둘째', `!document.getElementById('ask').hidden`);
  await clickOn('#ask-buttons button:first-child');
  await until('가져옴 글', `Array.from(document.querySelectorAll('.otoast-text'), (e) => e.textContent).join(' ').includes('가져왔습니다')`);
  ok(JSON.stringify(await importCalls()) === '[false,false,true]', `바꾸기는 같은 경로로 replace=true: ${JSON.stringify(await importCalls())}`);
  const p = problems();
  ok(p.length === 0, p.join(' | '));
})]);

// W8-10 L6 정의 편집: 편집 → 칸 고침 → 저장 → 계산 화면 복귀와 새 값(55), 새로 만들기 → 같은 id 충돌 안내·덮지 않음(56). 응답은 대역(실제 저장은 mysel_l6.rs).
const SAVE_BTN = '#mysel-view button[title="엔진 검사를 거쳐 정의를 저장하기"]';
const setField = (sel, v) => evaluate(`(() => { const i = document.querySelector(${JSON.stringify(sel)}); i.value = ${JSON.stringify(v)}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
CASES.push(['55 내 선정기 편집: 편집 단추 → 표 칸 고침 → 저장(expected=열 때 지문) → 계산 화면으로 돌아가 새 이름', () => withBrowser(async () => {
  await openMysel();
  await evaluate(`window.__myselOpen.hash = 'h1'; window.__myselOpen.text = JSON.stringify(window.__myselOpen.definition); window.__myselSave = (a) => { const d = JSON.parse(a.text); window.__myselOpen = { ...window.__myselOpen, hash: 'h2', definition: d, text: a.text }; return { status: 'saved', id: 'a.one', name: d.name, hash: 'h2', created: false, problems: [] }; };`);
  await until('목록', `document.querySelectorAll('#mysel-view .msel-item').length === 2`);
  await clickOn('#mysel-view .msel-item');
  await until('계산 결과', `document.querySelector('#mysel-view .msel-table')?.textContent.includes('부품1')`);
  await clickOn('#mysel-view button[title="이 정의를 표 형식으로 고치기"]');
  await until('편집 화면', `!!document.querySelector('#mysel-view table[aria-label="입력"]') && !document.querySelector('#mysel-view .msel-counts')`);
  ok(await evaluate(`document.querySelector('#mysel-view [aria-label="입력 1번 줄 키"]').value === 'x' && document.querySelector('#mysel-view [aria-label="입력 1번 줄 종류"]').value === 'number'`), '입력 표의 칸 값·기본 종류');
  await setField('#mysel-view [aria-label="입력 1번 줄 이름"]', '하중 고침');
  await setField('#mysel-view #msel-ed-이름', '고친 이름');
  await clickOn(SAVE_BTN);
  await until('계산 화면으로 복귀', `document.querySelector('#mysel-view .msel-def')?.textContent === '고친 이름' && !!document.querySelector('#mysel-view .msel-counts')`);
  const save = (await calls()).filter((c) => c.cmd === 'mysel_save');
  ok(save.length === 1 && save[0].args.id === 'a.one' && save[0].args.expected === 'h1', `save 호출 한 번·id·expected: ${JSON.stringify(save)}`);
  ok(JSON.parse(save[0].args.text).inputs[0].label === '하중 고침', '고친 칸이 글에 들어감');
  ok(await evaluate(`document.querySelector('#mysel-view input').value === '2'`), '다시 열어 입력 칸이 그대로');
  ok((await calls()).filter((c) => c.cmd === 'mysel_list').length >= 2, '저장 뒤 목록을 다시 읽음');
  const p = problems();
  ok(p.length === 0, p.join(' | '));
})]);
CASES.push(['56 내 선정기 새로 만들기: 같은 id 가 있으면 충돌 안내(덮지 않음)·편집 화면 유지, 고친 것 있는 채 취소하면 확인(기본 취소)', () => withBrowser(async () => {
  await openMysel();
  await evaluate(`window.__myselSave = { status: 'conflict', id: 'a.one', name: '첫째 정의' };`);
  await until('목록', `document.querySelectorAll('#mysel-view .msel-item').length === 2`);
  await clickOn('#mysel-view button[title="빈 정의를 표 형식으로 새로 만들기"]');
  await until('새 정의 편집', `document.querySelector('#mysel-view #msel-ed-id') && !document.querySelector('#mysel-view #msel-ed-id').disabled`);
  await setField('#mysel-view #msel-ed-id', 'a.one');
  await setField('#mysel-view #msel-ed-이름', '충돌 시험');
  await clickOn(SAVE_BTN);
  await until('충돌 안내', `document.querySelector('#mysel-view [role=alert]')?.textContent.includes("같은 id 'a.one'") && document.querySelector('#mysel-view [role=alert]').textContent.includes('덮어쓰지 않습니다')`);
  const save = (await calls()).filter((c) => c.cmd === 'mysel_save');
  ok(save.length === 1 && save[0].args.id === null && save[0].args.expected === null && JSON.parse(save[0].args.text).id === 'a.one', `새로 만들기는 id·expected 없이: ${JSON.stringify(save)}`);
  ok(await evaluate(`document.querySelector('#mysel-view #msel-ed-id').value === 'a.one'`), '입력한 id 가 남아 있어 바꿀 수 있다');
  await clickOn('#mysel-view button[title="고치기를 그만두고 계산 화면으로 돌아가기"]');
  await until('확인 대화상자', `!document.getElementById('ask').hidden && document.querySelector('#ask-text').textContent.includes('고친 내용이 있습니다')`);
  ok(await evaluate(`document.activeElement?.textContent === '취소'`), '기본 초점은 취소');
  await enter();
  await until('대화상자 닫힘', `document.getElementById('ask').hidden`);
  ok(await evaluate(`!!document.querySelector('#mysel-view #msel-ed-id')`), '취소하면 편집 화면 그대로');
  const p = problems();
  ok(p.length === 0, p.join(' | '));
})]);


// P6: 계산 제어 — 실제 앱 연결(calc_ctl.js): F9 지금 계산·F5 전체 계산 요청이 나가고(웹뷰 새로고침은 막힘) 같은 창이 살아 있다.
CASES.push(['58 계산 제어: F9 는 지금 계산·F5 는 전체 계산 요청(calc_now)을 보내고 화면은 그대로', () => withBrowser(async () => {
  await evaluate('window.__calls.length = 0; window.__alive = 1');
  await press({ key: 'F9', code: 'F9', vk: 120 });
  await until('F9 요청', `window.__calls.some((c) => c.cmd === 'calc_now')`);
  await press({ key: 'F5', code: 'F5', vk: 116 });
  await until('F5 요청', `window.__calls.filter((c) => c.cmd === 'calc_now').length === 2`);
  const sent = (await calls()).filter((c) => c.cmd === 'calc_now').map((c) => c.args);
  ok(JSON.stringify(sent) === JSON.stringify([{ id: 'd1', full: false }, { id: 'd1', full: true }]), `calc_now 인자: ${JSON.stringify(sent)}`);
  ok(await evaluate('window.__alive === 1'), 'F5 가 웹뷰를 새로 고치지 않음');
  await clickOn('#pack-list');
  await until('질문 대화상자', `!document.getElementById('ask').hidden`);
  await press({ key: 'F5', code: 'F5', vk: 116 });
  ok(await evaluate('window.__alive === 1'), '대화상자가 떠 있을 때 F5 를 눌러도 페이지가 살아 있음');
  await esc();
  ok(problems().length === 0, problems().join(' | '));
})]);

// P6: 키워드 숨김 — 수식 영역의 스위치를 켜면 set_hide_keywords 한 번이 나가고 화면 글이 접힌 식으로 바뀌고(aria-checked), 끄면 돌아온다. 글 영역에는 단추가 없다.
CASES.push(['59 키워드 숨김: 켜면 화면 글이 접히고 끄면 돌아온다(편집 하나씩·aria-checked), 글 영역엔 단추 없음', () => withBrowser(async () => {
  const sw = '#regions [data-region-id="m1"] .tools .hidekw';
  const shown = `document.querySelector('#regions [data-region-id="m1"] .mathview').textContent`;
  ok(await evaluate(`document.querySelector(${JSON.stringify(sw)}).getAttribute('role') === 'switch' && document.querySelector(${JSON.stringify(sw)}).getAttribute('aria-checked') === 'false'`), '처음엔 꺼짐');
  ok(await evaluate(`!document.querySelector('#regions [data-region-id="t1"] .tools .hidekw')`), '글 영역에는 단추 없음');
  ok(await evaluate(`${shown}.includes('abc') && !${shown}.includes('xyz')`), '처음엔 원래 식');
  await evaluate('window.__calls.length = 0');
  await clickOn(sw);
  await until('접힘', `${shown}.includes('xyz')`);
  ok(await evaluate(`document.querySelector(${JSON.stringify(sw)}).getAttribute('aria-checked') === 'true' && !${shown}.includes('abc')`), '켜면 접힌 식·aria-checked true');
  await clickOn(sw);
  await until('돌아옴', `${shown}.includes('abc')`);
  ok(await evaluate(`document.querySelector(${JSON.stringify(sw)}).getAttribute('aria-checked') === 'false' && !${shown}.includes('xyz')`), '끄면 원래 식·aria-checked false');
  const ops = (await calls()).filter((c) => c.cmd === 'doc_apply').map((c) => JSON.stringify(c.args.op));
  ok(JSON.stringify(ops) === JSON.stringify([JSON.stringify({ op: 'set_hide_keywords', region: 'm1', on: true }), JSON.stringify({ op: 'set_hide_keywords', region: 'm1', on: false })]), `편집 둘: ${ops}`);
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, regions: [{ ...mview('m1', 'abc', 'abc'), hide_keywords: false }, tview('t1', hello)] } })]);

// P6b: xlsx — 영역 넣기 메뉴 항목과 표 머리줄 단추가 보이고 이름이 읽힌다(글 영역엔 단추 없음). 파일 대화상자를 취소하면 어떤 명령도 안 나간다(대역: dialog_pick 은 null).
CASES.push(['60 xlsx: 영역 넣기 메뉴 \'xlsx 를 표로…\'·표 머리줄 \'xlsx 로 내보내기\' 단추가 보이고 이름이 읽힘, 대화상자 취소는 명령 없음', () => withBrowser(async () => {
  await clickOn('#add-open');
  ok(await evaluate(`(() => { const i = document.querySelector('#add-pop #xlsx-import'); return !!i && i.getAttribute('role') === 'menuitem' && i.textContent.trim() === 'xlsx 를 표로…' && !i.hidden; })()`), '메뉴 항목');
  await evaluate('window.__calls.length = 0');
  await clickOn('#xlsx-import');
  await until('가져오기 대화상자', `window.__calls.some((c) => c.cmd === 'dialog_pick')`);
  const pick = (await calls()).find((c) => c.cmd === 'dialog_pick').args;
  ok(JSON.stringify(pick.exts) === '["xlsx"]' && pick.saving === false, `열기 대화상자: ${JSON.stringify(pick)}`);
  const btn = '#regions [data-region-id="g1"] .tools .xlsx';
  const label = await evaluate(`document.querySelector(${JSON.stringify(btn)})?.getAttribute('aria-label')`);
  ok(label === '표 영역 2 xlsx 로 내보내기', `단추 이름이 읽힘: ${label}`);
  ok(await evaluate(`!document.querySelector('#regions [data-region-id="m1"] .tools .xlsx')`), '수식 영역에는 단추 없음');
  await clickOn(btn);
  await until('저장 대화상자', `window.__calls.filter((c) => c.cmd === 'dialog_pick').length === 2`);
  ok((await calls()).filter((c) => c.cmd === 'dialog_pick')[1].args.saving === true, '내보내기는 저장 대화상자');
  ok(!(await calls()).some((c) => c.cmd === 'xlsx_to_table' || c.cmd === 'table_to_xlsx'), '취소하면 가져오기·내보내기 명령이 안 나감');
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, regions: [mview('m1', 'a', 'a'), { section: 's', id: 'g1', kind: 'table', spec: { columns: [{ name: 'a', unit: null }], cells: [['1']] } }] } })]);

// W7-8 잇기: 표 머리줄 'csv 로 내보내기' 단추 → 저장 대화상자(csv) → table_to_csv(id·영역·고른 경로·overwrite=true) → 성공 안내. 취소는 명령 없음, 수식 영역엔 단추 없음.
CASES.push(['60b csv 내보내기: 표 머리줄 단추 → 저장 대화상자 → table_to_csv, 취소는 명령 없음', () => withBrowser(async () => {
  const btn = '#regions [data-region-id="g1"] .tools .csv';
  const label = await evaluate(`document.querySelector(${JSON.stringify(btn)})?.getAttribute('aria-label')`);
  ok(label === '표 영역 2 csv 로 내보내기', `단추 이름이 읽힘: ${label}`);
  ok(await evaluate(`!document.querySelector('#regions [data-region-id="m1"] .tools .csv')`), '수식 영역에는 단추 없음');
  await evaluate('window.__calls.length = 0');
  await clickOn(btn);
  await until('저장 대화상자', `window.__calls.some((c) => c.cmd === 'dialog_pick')`);
  const pick = (await calls()).find((c) => c.cmd === 'dialog_pick').args;
  ok(JSON.stringify(pick.exts) === '["csv"]' && pick.saving === true, `저장 대화상자: ${JSON.stringify(pick)}`);
  ok(!(await calls()).some((c) => c.cmd === 'table_to_csv'), '취소하면 명령이 안 나감');
  await evaluate(`window.__pickTo = '/d/a/out.csv'; window.__calls.length = 0`);
  await clickOn(btn);
  await until('내보내기 요청', `window.__calls.some((c) => c.cmd === 'table_to_csv')`);
  const sent = (await calls()).find((c) => c.cmd === 'table_to_csv').args;
  ok(sent.id === 'd1' && sent.region === 'g1' && sent.path === '/d/a/out.csv' && sent.overwrite === true, `인자: ${JSON.stringify(sent)}`);
  await until('성공 안내', `Array.from(document.querySelectorAll('.otoast-text'), (e) => e.textContent).join(' ').includes('csv 로 내보냈습니다')`);
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, regions: [mview('m1', 'a', 'a'), { section: 's', id: 'g1', kind: 'table', spec: { columns: [{ name: 'a', unit: null }], cells: [['1']] } }] } })]);

// W9-1 SH3: 시트 도구 줄(정렬·채우기 단추·필터·서식 칸)이 읽히고, 단추·Alt+Shift+↓ 정렬이 Rust transform 응답 spec 을 kind op 하나로 저장한다. 필터는 op 없이 보기만 바꾼다.
CASES.push(['61 시트: 정렬 단추는 transform 응답을 op 하나로 저장, 필터는 op 없음', () => withBrowser(async () => {
  await evaluate(`window.__sheetReply = { cells: { A1: '1', A2: '3' } }`);
  await until('시트 도구 줄', `!!document.querySelector('#regions [data-region-id="sh1"] .sheet-tools')`);
  const names = await evaluate(`[...document.querySelectorAll('#regions [data-region-id="sh1"] .sheet-tool')].map((b) => b.getAttribute('aria-label') + '|' + b.disabled)`);
  ok(names.length === 4 && names.every((n) => !n.endsWith('|true')) && names[0].includes('정렬') && names[3].includes('채우기'), `단추 이름이 읽힘: ${names}`);
  ok(await evaluate(`['.sheet-filter', '.sheet-rule', '.sheet-tone'].every((q) => !!document.querySelector('#regions [data-region-id="sh1"] ' + q + '[aria-label]'))`), '필터·서식 칸에 이름이 있음');
  await evaluate('window.__calls.length = 0');
  await evaluate(`document.querySelector('#regions [data-region-id="sh1"] .sheet-tool').click()`);
  await until('정렬 저장', `window.__calls.some((c) => c.cmd === 'doc_apply')`);
  const log = await calls();
  const kind = log.find((c) => c.cmd === 'doc_kind');
  ok(kind && kind.args.kind === 'sheet' && kind.args.name === 'transform' && kind.args.args.action === 'sort' && kind.args.args.range === 'A1:A2' && kind.args.args.key === 'A', `transform 호출: ${JSON.stringify(kind && kind.args)}`);
  const ops = log.filter((c) => c.cmd === 'doc_apply').map((c) => c.args.op);
  ok(ops.length === 1 && ops[0].op === 'kind' && ops[0].kind === 'sheet' && JSON.stringify(ops[0].spec) === JSON.stringify({ cells: { A1: '1', A2: '3' } }), `kind op 하나: ${JSON.stringify(ops)}`);
  await evaluate('window.__calls.length = 0');
  await evaluate(`(() => { const f = document.querySelector('#regions [data-region-id="sh1"] .sheet-filter'); f.value = '>2'; f.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); })()`);
  await until('필터 표시', `document.querySelector('#regions [data-region-id="sh1"] .sheet-note').textContent.includes('필터')`);
  ok(!(await calls()).some((c) => c.cmd === 'doc_apply' || c.cmd === 'doc_kind'), '필터는 op·명령 없음(보기 전용)');
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, regions: [{ section: 's', id: 'sh1', kind: 'sheet', spec: { cells: { A1: '3', A2: '1' } } }] }, count: 1 })]);

// W8-11 MB1 숫자 자판: 손가락으로 숫자 핀을 누르면 자판이 뜨고(소프트 키보드 대신), 누른 숫자가 확인으로 칸에 들어가 set_selector 하나로 확정된다. 취소하면 칸은 그대로.
CASES.push(['70 숫자 자판: 터치로 숫자 핀 → 자판·라벨·값 → 확인하면 칸·set_selector, 취소는 그대로', () => withBrowser(async () => {
  const tap = async () => {
    const pt = await evaluate('(() => { const e = document.querySelector("#regions .sel-in"); e.scrollIntoView({ block: "center" }); const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()');
    await cdp('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: pt.x, y: pt.y }] });
    await cdp('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  };
  await sleep(300);
  await tap();
  await until('자판', 'document.querySelector(".numpad")');
  ok(await evaluate('document.querySelector(".numpad-label").textContent') === '축방향 하중 (N)', '라벨');
  ok(await evaluate('document.activeElement?.classList.contains("sel-in")') === false, '소프트 키보드를 부르는 칸 포커스 없음');
  for (const k of ['7', 'cancel']) await clickOn(`.numpad-key[data-key="${k}"]`);
  await until('닫힘', '!document.querySelector(".numpad")');
  ok(await evaluate('document.querySelector("#regions .sel-in").value') === '2000 N', '취소하면 칸 그대로');
  ok(!(await calls()).some((c) => c.cmd === 'doc_apply'), '취소는 명령 없음');
  await tap();
  await until('자판', 'document.querySelector(".numpad")');
  for (const k of ['3', '5', '.', '5', 'ok']) await clickOn(`.numpad-key[data-key="${k}"]`);
  await until('닫힘', '!document.querySelector(".numpad")');
  await until('set_selector', 'window.__calls.some((c) => c.cmd === "doc_apply")');
  const last = (await calls()).filter((k) => k.cmd === 'doc_apply').at(-1);
  ok(JSON.stringify(last.args.op) === JSON.stringify({ op: 'set_selector', region: 's1', inputs: [{ pin: 'load', text: '35.5 N' }], selection: null }), `op: ${JSON.stringify(last.args.op)}`);
  ok(await evaluate('document.querySelector("#regions .sel-in").value') === '35.5 N', '입력 글(자판 확정은 핀 단위를 붙인다 — f9112a8)');
  ok((await evaluate('window.__csp')).length === 0, 'CSP 위반');
  const p = problems();
  ok(p.length === 0, p.join(' | '));
}, { doc: selSummary, count: 1 })]);

// W8-3 PX3b: 그래프 영역 통계 종류 — 히스토그램 프레임(h8: 경계 0·1.75·3.5·5.25·7, 개수 2·2·2·2)이 실제 브라우저(Worker)에서 그려지고, 종류 고르기에 아홉 종류가 있고 y 축 라벨 '개수' 가 보인다.
const plotFrame = (() => {
  const head = Buffer.from(JSON.stringify({ kind: 'histogram', units: { x: '', y: '', y2: '' }, axes: null, legend: null, markers: null, series: [{ name: null, axis: 'y', style: null, bins: 4 }] }));
  const at = Math.ceil((8 + head.length) / 8) * 8, nums = [0, 1.75, 3.5, 5.25, 7, 2, 2, 2, 2], out = Buffer.alloc(at + nums.length * 8);
  out.write('PLT1'); out.writeUInt32LE(head.length, 4); head.copy(out, 8);
  nums.forEach((n, i) => out.writeDoubleLE(n, at + i * 8));
  return [...out];
})();
const GPU_NOISE = /^로그: (No available adapters\.|\[\]Automatic fallback to software WebGL has been deprecated\.|\[\.WebGL-0x[0-9a-f]+\]GL Driver Message \(OpenGL, Performance, GL_CLOSE_PATH_NV, High\): GPU stall due to ReadPixels)/;
CASES.push(['75 그래프 영역 통계 종류: 종류 고르기에 막대·히스토그램·상자 그림, 히스토그램이 그려지고 y 축 라벨 \'개수\'', () => withBrowser(async () => {
  const box = '#regions [data-region-id="p1"]', sel = `${box} select[aria-label="그래프 종류"]`;
  await until('그래프 영역', `!!document.querySelector(${JSON.stringify(sel)})`);
  const kinds = await evaluate(`[...document.querySelectorAll(${JSON.stringify(sel + ' option')})].map((o) => o.value).join()`);
  ok(kinds.endsWith('bar,histogram,box'), `종류: ${kinds}`);
  ok(await evaluate(`document.querySelector(${JSON.stringify(sel)}).value === 'histogram'`), '저장된 종류가 선택됨');
  await until('y 축 라벨', `document.querySelector(${JSON.stringify(box)}).textContent.includes('개수')`);
  ok(await evaluate(`(() => { const c = document.querySelector(${JSON.stringify(box + ' canvas')}); return !!c && c.width > 0; })()`), '캔버스가 있다');
  ok(!problems().some((p) => !GPU_NOISE.test(p)), problems().join(' | ')); // 이 PC 의 GPU 탐색 로그 세 문구만 뺀다 — 예외·console.error 는 거르지 않는다
}, { doc: { ...summary, plotFrame, regions: [{ section: 's', id: 'p1', kind: 'plot', spec: { kind: 'histogram', traces: [{ y: 'h8' }] } }] }, count: 1 })]);

// W8-3 나머지: 그래프 영역 '차트 꾸미기' 판(접이식)과 '도면 위 그래프'. 도면 영역 d1 을 고른 그래프 p1 에서 도면 그림이 캔버스 뒤 층(.under)에 깔리고,
// 판에서 범례 위치를 바꾸고 '꾸미기 적용' 을 누르면 kind op 하나(legend.pos)가 나간다.
CASES.push(['85 그래프 꾸미기·도면 위 그래프: 차트 꾸미기 판, 도면 그림이 뒤에 깔림, 적용 → plot kind op 하나', () => withBrowser(async () => {
  const box = '#regions [data-region-id="p1"]', det = `${box} details.chart-style`;
  await until('차트 꾸미기 판', `!!document.querySelector(${JSON.stringify(det)})`);
  ok(await evaluate(`document.querySelector(${JSON.stringify(det + ' summary')}).textContent === '차트 꾸미기'`), '판 이름');
  await until('도면 그림', `!!document.querySelector(${JSON.stringify(box + ' svg[aria-label="도면"]')})`);
  ok(await evaluate(`document.querySelector(${JSON.stringify(box + ' svg[aria-label="도면"]')}).parentElement.nextElementSibling.tagName === 'CANVAS'`), '도면 층이 캔버스 바로 앞(뒤쪽)');
  ok(await evaluate(`document.querySelector(${JSON.stringify(det + ' select[aria-label="도면 위에 그리기"]')}).value === 'd1'`), '고른 도면이 판에 보인다');
  await evaluate(`(() => { const s = document.querySelector(${JSON.stringify(det + ' select[aria-label="범례 위치"]')}); s.value = 'tr'; })()`);
  await evaluate(`window.__calls.length = 0; [...document.querySelectorAll(${JSON.stringify(det + ' button')})].find((b) => b.textContent === '꾸미기 적용').click()`);
  await until('plot kind op', `window.__calls.some((c) => c.cmd === 'doc_apply')`);
  const ops = (await calls()).filter((c) => c.cmd === 'doc_apply').map((c) => c.args.op);
  ok(ops.length === 1 && ops[0].op === 'kind' && ops[0].kind === 'plot' && ops[0].spec.legend.pos === 'tr' && ops[0].spec.axes.overlay.drawing === 'd1', `op 하나: ${JSON.stringify(ops)}`);
  // 계열 줄 빼고 적용 → 저장 본문(계열 0개)에서 줄을 다시 만들어 줄 수가 맞는다
  await evaluate(`window.__calls.length = 0; (() => { const b = document.querySelector(${JSON.stringify(box)}); b.querySelector('.traces .trace button').click(); [...b.querySelectorAll('button')].find((x) => x.textContent === '그래프 적용').click(); })()`);
  await until('계열 줄 뺀 적용', `window.__calls.some((c) => c.cmd === 'doc_apply')`);
  const after = (await calls()).filter((c) => c.cmd === 'doc_apply').map((c) => c.args.op.spec.traces.length);
  ok(after.length === 1 && after[0] === 0 && await evaluate(`document.querySelectorAll(${JSON.stringify(box + ' .traces .trace')}).length === 0`), `줄 수가 저장 본문과 같다: ${after}`);
  ok(!problems().some((p) => !GPU_NOISE.test(p)), problems().join(' | '));
}, { doc: { ...summary, plotFrame, regions: [{ section: 's', id: 'p1', kind: 'plot', spec: { kind: 'histogram', traces: [{ y: 'h8' }], axes: { overlay: { drawing: 'd1' } } } }, { section: 's', id: 'd1', kind: 'drawing', spec: { shapes: [{ id: 'S1', type: 'line', p1: [0, 0], p2: [7, 0] }, { id: 'S2', type: 'circle', c: [3.5, 1], r: 1 }] } }] }, count: 2 })]);

// W4-8 값 고정: 수식 영역 머리줄 단추가 이름이 읽히고, 누르면 calc_capture 한 번(영역 id)으로 식이 숫자로 바뀐다. 글 영역에는 단추가 없다.
CASES.push(['76 값 고정: 수식 영역 단추 → calc_capture(영역 id) 한 번, 식이 숫자로 바뀜', () => withBrowser(async () => {
  const btn = '#regions [data-region-id="m1"] .tools .capture';
  ok(await evaluate(`document.querySelector(${JSON.stringify(btn)})?.getAttribute('aria-label')?.includes('값 고정')`), '단추 이름이 읽힘');
  ok(await evaluate(`!document.querySelector('#regions [data-region-id="t1"] .tools .capture')`), '글 영역에는 단추 없음');
  await evaluate('window.__calls.length = 0');
  await clickOn(btn);
  await until('고정 요청', `window.__calls.some((c) => c.cmd === 'calc_capture')`);
  const sent = (await calls()).filter((c) => c.cmd === 'calc_capture').map((c) => JSON.stringify(c.args));
  ok(sent.length === 1 && sent[0] === JSON.stringify({ id: 'd1', region: 'm1' }), `명령 하나: ${sent}`);
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, regions: [mview('m1', 'x := 1+1', 'x := 1+1'), tview('t1', hello)] } })]);

// W7-6 csv 를 표로: 영역 넣기 메뉴 'csv 를 표로…' → 열기 대화상자(csv) → csv_to_table(고른 경로). 취소는 명령 없음.
CASES.push(['77 csv: 영역 넣기 메뉴 \'csv 를 표로…\' → 대화상자(csv)가 고른 경로로 csv_to_table, 취소는 명령 없음', () => withBrowser(async () => {
  await clickOn('#add-open');
  ok(await evaluate(`(() => { const i = document.querySelector('#add-pop #csv-import'); return !!i && i.getAttribute('role') === 'menuitem' && i.textContent.trim() === 'csv 를 표로…' && !i.hidden; })()`), '메뉴 항목');
  await evaluate('window.__calls.length = 0');
  await clickOn('#csv-import');
  await until('열기 대화상자', `window.__calls.some((c) => c.cmd === 'dialog_pick')`);
  const pick = (await calls()).find((c) => c.cmd === 'dialog_pick').args;
  ok(JSON.stringify(pick.exts) === '["csv"]' && pick.saving === false, `열기 대화상자: ${JSON.stringify(pick)}`);
  ok(!(await calls()).some((c) => c.cmd === 'csv_to_table'), '취소하면 명령이 안 나감');
  await evaluate(`window.__pickTo = '/d/a/t.csv'; window.__calls.length = 0`);
  await clickOn('#add-open');
  await clickOn('#csv-import');
  await until('csv 요청', `window.__calls.some((c) => c.cmd === 'csv_to_table')`);
  const sent = (await calls()).find((c) => c.cmd === 'csv_to_table').args;
  ok(sent.id === 'd1' && sent.path === '/d/a/t.csv', `고른 경로가 그대로 감: ${JSON.stringify(sent)}`);
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, path: 'C:/a.odpad' } })]);

// W7-8 문서 내보내기: 탭 메뉴에 형식 넷, 누르면 그 확장자의 저장 대화상자 → doc_export(id·형식·고른 경로), 취소는 명령 없음.
CASES.push(['78 문서 내보내기: 탭 메뉴 형식 넷 → 저장 대화상자 → doc_export, 취소는 명령 없음', () => withBrowser(async () => {
  const openTabMenu = async () => {
    await evaluate('(() => { const t = document.querySelector("#tabs .tab"); t.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, clientX: 40, clientY: 20 })); })()');
    await until('탭 메뉴', '!document.querySelector("#ctx").hidden');
  };
  const tabMenu = async (label) => {
    await openTabMenu();
    await evaluate(`[...document.querySelectorAll("#ctx .mi")].find((e) => e.textContent.includes(${JSON.stringify(label)})).click()`);
  };
  await openTabMenu();
  const names = await evaluate('[...document.querySelectorAll("#ctx .mi")].map((e) => e.textContent.trim())');
  ok(['docx', 'tex', 'md', 'html'].every((f) => names.some((n) => n.includes(`(${f})로 내보내기`))), `형식 넷: ${names}`);
  await evaluate('document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); window.__calls.length = 0'); // Esc 로 메뉴를 닫는다
  await until('탭 메뉴 닫힘', 'document.querySelector("#ctx").hidden');
  await tabMenu('Word 문서(docx)로 내보내기');
  await until('저장 대화상자', `window.__calls.some((c) => c.cmd === 'dialog_pick')`);
  const pick = (await calls()).find((c) => c.cmd === 'dialog_pick').args;
  ok(JSON.stringify(pick.exts) === '["docx"]' && pick.saving === true, `저장 대화상자: ${JSON.stringify(pick)}`);
  ok(!(await calls()).some((c) => c.cmd === 'doc_export'), '취소하면 명령이 안 나감');
  await evaluate(`window.__pickTo = 'C:/out.md'; window.__calls.length = 0`);
  await tabMenu('Markdown(md)로 내보내기');
  await until('내보내기 요청', `window.__calls.some((c) => c.cmd === 'doc_export')`);
  const sent = (await calls()).find((c) => c.cmd === 'doc_export').args;
  ok(sent.id === 'd1' && sent.format === 'md' && sent.path === 'C:/out.md', `id·형식·경로: ${JSON.stringify(sent)}`);
  await until('성공 안내', `Array.from(document.querySelectorAll('.otoast-text'), (e) => e.textContent).join(' ').includes('Markdown(md)로 내보냈습니다: C:/out.md')`);
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, path: 'C:/a.odpad' } })]);

// W7-8 잇기: 탭 메뉴 '묶음(.odpadz)로 내보내기' → 저장 대화상자(odpadz) → doc_export(format=odpadz). 거절 글(저장 안 한 문서 등)은 그대로 오류 줄에 나온다.
CASES.push(['78b 묶음 내보내기: 탭 메뉴 묶음(.odpadz) → 저장 대화상자 → doc_export(odpadz)', () => withBrowser(async () => {
  await evaluate('(() => { const t = document.querySelector("#tabs .tab"); t.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, clientX: 40, clientY: 20 })); })()');
  await until('탭 메뉴', '!document.querySelector("#ctx").hidden');
  const names = await evaluate('[...document.querySelectorAll("#ctx .mi")].map((e) => e.textContent.trim())');
  ok(names.some((n) => n.includes('묶음(.odpadz)로 내보내기')), `묶음 항목: ${names}`);
  await evaluate(`window.__pickTo = 'C:/out.odpadz'; window.__calls.length = 0`);
  await evaluate(`[...document.querySelectorAll("#ctx .mi")].find((e) => e.textContent.includes('묶음(.odpadz)로 내보내기')).click()`);
  await until('내보내기 요청', `window.__calls.some((c) => c.cmd === 'doc_export')`);
  const calls1 = await calls();
  const pick = calls1.find((c) => c.cmd === 'dialog_pick').args;
  ok(JSON.stringify(pick.exts) === '["odpadz"]' && pick.saving === true, `저장 대화상자: ${JSON.stringify(pick)}`);
  const sent = calls1.find((c) => c.cmd === 'doc_export').args;
  ok(sent.id === 'd1' && sent.format === 'odpadz' && sent.path === 'C:/out.odpadz', `id·형식·경로: ${JSON.stringify(sent)}`);
  await until('성공 안내', `Array.from(document.querySelectorAll('.otoast-text'), (e) => e.textContent).join(' ').includes('묶음(.odpadz)로 내보냈습니다: C:/out.odpadz')`);
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, path: 'C:/a.odpad' } })]);

// 문서 설정: 단추 → 대화상자(현재 설정이 칸에 있다) → 바뀐 칸마다 doc_apply 하나(단위계·TOL·머리글), 응답 settings 로 다시 연 칸이 맞춰지고, 취소는 명령 없음.
CASES.push(['83 문서 설정: 대화상자에서 단위계·TOL·머리글을 바꿔 저장 → set_units_system·set_calc_options·set_header_footer, 다시 열면 새 값, 취소는 명령 없음', () => withBrowser(async () => {
  const open = async () => {
    await evaluate('document.getElementById("docopts-open").click()');
    await until('문서 설정 열림', '!document.getElementById("ask").hidden && !!document.querySelector("[aria-label=\\"단위계\\"]")');
  };
  const put = (label, value) => evaluate(`(() => { const e = document.querySelector('[aria-label="${label}"]'); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  const read = (label) => evaluate(`document.querySelector('[aria-label="${label}"]').value`);
  await open();
  ok(await read('단위계') === 'SI' && await read('머리글 왼쪽') === '{title}', '처음 칸: SI·기본 머리글');
  ok(await evaluate('(() => { const b = document.querySelector("#ask .box"); return b.scrollHeight > b.clientHeight && b.scrollTop === 0; })()'), '창보다 긴 문서 설정은 맨 위부터 보인다(기본 단추 초점이 아래로 굴리지 않는다)');
  await put('단위계', 'CGS'); await put('TOL 허용오차', '0.01'); await put('머리글 가운데', '기밀');
  await clickOn('#ask-buttons button:first-child');
  await until('문서 설정 저장', 'document.getElementById("ask").hidden && window.__calls.filter((c) => c.cmd === "doc_apply").length === 1');
  const sent = (await calls()).filter((c) => c.cmd === 'doc_apply').map((c) => c.args.op);
  ok(sent.length === 1 && sent[0].op === 'batch', `저장은 batch 하나: ${JSON.stringify(sent)}`);
  const ops = sent[0].ops;
  ok(ops.map((o) => o.op).join() === 'set_units_system,set_calc_options,set_header_footer', `편집 순서: ${ops.map((o) => o.op)}`);
  ok(ops[0].system === 'CGS' && ops[1].tol === 0.01 && !('ctol' in ops[1]) && ops[2].header_footer.header.center === '기밀', `편집 값: ${JSON.stringify(ops)}`);
  await open();
  ok(await read('단위계') === 'CGS' && await read('TOL 허용오차') === '0.01' && await read('머리글 가운데') === '기밀', '다시 열면 응답 settings 가 칸에 반영');
  await put('단위계', 'USCS');
  await clickOn('#ask-buttons button:last-child');
  await until('취소로 닫힘', 'document.getElementById("ask").hidden');
  ok((await calls()).filter((c) => c.cmd === 'doc_apply').length === 1, '취소는 편집 없음');
  // 저장 응답이 늦을 때: 응답 전에 다시 눌러도 대화상자는 응답 뒤에 새 값(TOL 0.5)으로 열린다.
  await evaluate('(() => { window.__settingsHold = new Promise((r) => { window.__releaseSettings = r; }); return 1; })()');
  await open();
  await put('TOL 허용오차', '0.5');
  await clickOn('#ask-buttons button:first-child');
  await until('늦은 저장 전송', 'document.getElementById("ask").hidden && window.__calls.filter((c) => c.cmd === "doc_apply").length === 2');
  await evaluate('document.getElementById("docopts-open").click()');
  await new Promise((r) => setTimeout(r, 300));
  ok(await evaluate('document.getElementById("ask").hidden'), '저장 응답 전에는 대화상자가 열리지 않는다');
  await evaluate('window.__releaseSettings()');
  await until('응답 뒤 열림', '!document.getElementById("ask").hidden && !!document.querySelector("[aria-label=\\"단위계\\"]")');
  ok(await read('TOL 허용오차') === '0.5' && await read('머리글 가운데') === '기밀', '응답 뒤에 새 값으로 열렸고 앞 저장의 다른 칸도 그대로');
  await clickOn('#ask-buttons button:last-child');
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, settings: { units_system: 'SI', tol: null, ctol: null, result_format: null, region_formats: {}, header_footer: '' } } })]);
// W6-5 나머지: 수식 영역 머리줄 '결과 서식…' 단추 → 작은 대화상자(문서 기본 따르기·표기·자리 수…) → set_result_format(region) op 하나(batch 아님),
// 속성 창에 영역 서식이 보이고, 문서 기본 따르기로 되돌리면 format null. 글 영역엔 단추 없음. (Rust 쪽 우선·되돌리기·저장 왕복은 tests/doc_settings.rs)
CASES.push(['86 영역 결과 서식: 단추 → 대화상자 → op 하나(region), 다시 열면 저장한 값, 문서 기본 따르기로 지우면 format null', () => withBrowser(async () => {
  const btn = '#regions [data-region-id="m1"] .tools .resfmt';
  const open = async () => {
    await clickOn(btn);
    await until('결과 서식 열림', '!document.getElementById("ask").hidden && !!document.querySelector("[aria-label=\\"문서 기본 따르기\\"]")');
  };
  const put = (label, value) => evaluate(`(() => { const e = document.querySelector('[aria-label="${label}"]'); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  const follow = (on) => evaluate(`(() => { const e = document.querySelector('[aria-label="문서 기본 따르기"]'); e.checked = ${on}; e.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  const read = (label, prop = 'value') => evaluate(`document.querySelector('[aria-label="${label}"]').${prop}`);
  const sent = async () => (await calls()).filter((c) => c.cmd === 'doc_apply').map((c) => c.args.op);
  ok(await evaluate(`!document.querySelector('#regions [data-region-id="t1"] .tools .resfmt')`), '글 영역에는 단추 없음');
  await open();
  ok(await read('문서 기본 따르기', 'checked') === true && await read('결과 표기', 'disabled') === true, '처음엔 문서 기본을 따르고 칸이 잠김');
  ok(await read('결과 표기') === 'fixed' && await read('자리 수(유효 숫자·소수 자리)') === '4', '칸은 문서 기본 값으로 채워짐');
  await evaluate('window.__calls.length = 0');
  await clickOn('#ask-buttons button:first-child');
  await until('같으면 닫힘', 'document.getElementById("ask").hidden');
  ok((await sent()).length === 0, '안 바꾸고 저장하면 편집 없음');
  await open();
  await follow(false);
  ok(await read('결과 표기', 'disabled') === false, '따르기를 끄면 칸이 풀림');
  await put('결과 표기', 'sig'); await put('자리 수(유효 숫자·소수 자리)', '3');
  await clickOn('#ask-buttons button:first-child');
  await until('저장 전송', 'document.getElementById("ask").hidden && window.__calls.filter((c) => c.cmd === "doc_apply").length === 1');
  const ops = await sent();
  ok(ops.length === 1 && JSON.stringify(ops[0]) === JSON.stringify({ op: 'set_result_format', region: 'm1', format: { notation: 'sig', digits: 3 } }), `op 하나: ${JSON.stringify(ops)}`);
  await open();
  ok(await read('문서 기본 따르기', 'checked') === false && await read('결과 표기') === 'sig' && await read('자리 수(유효 숫자·소수 자리)') === '3', '다시 열면 저장한 영역 서식');
  await follow(true);
  await evaluate('window.__calls.length = 0');
  await clickOn('#ask-buttons button:first-child');
  await until('지움 전송', 'document.getElementById("ask").hidden && window.__calls.filter((c) => c.cmd === "doc_apply").length === 1');
  const clear = await sent();
  ok(JSON.stringify(clear) === JSON.stringify([{ op: 'set_result_format', region: 'm1', format: null }]), `지움 op: ${JSON.stringify(clear)}`);
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, settings: { units_system: 'SI', tol: null, ctol: null, result_format: { notation: 'fixed', digits: 4 }, region_formats: {}, header_footer: '' } } })]);
// 사용자 단위계·환율표(W4-7): 같은 문서 설정 대화상자의 두 칸 묶음 → batch 하나(정의 → 이름 고르기 → 환율표 순), 다시 열면 응답 settings 대로 칸이 채워지고 기준 화폐 칸은 잠긴다.
CASES.push(['83b 문서 설정: 사용자 단위계·환율표 칸을 채워 저장 → set_custom_units·set_units_system·set_currency 한 묶음, 다시 열면 새 값·기준 화폐 칸 잠김', () => withBrowser(async () => {
  const open = async () => {
    await evaluate('document.getElementById("docopts-open").click()');
    await until('문서 설정 열림', '!document.getElementById("ask").hidden && !!document.querySelector("[aria-label=\\"사용자 단위계 이름\\"]")');
  };
  const put = (label, value) => evaluate(`(() => { const e = document.querySelector('[aria-label="${label}"]'); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  const read = (label) => evaluate(`document.querySelector('[aria-label="${label}"]').value`);
  const disabled = (label) => evaluate(`document.querySelector('[aria-label="${label}"]').disabled`);
  await open();
  ok(await read('기준 화폐') === '' && await disabled('환율 USD'), '처음: 환율표 안 씀, 환율 칸 잠김');
  await put('사용자 단위계 이름', '구조'); await put('사용자 단위계 단위 목록', 'mm, kN, MPa'); await put('단위계', 'custom');
  await put('기준 화폐', 'KRW'); await put('환율 USD', '1350'); await put('환율 JPY', '9');
  ok(!await disabled('환율 USD') && await disabled('환율 KRW'), '기준 화폐를 고르면 나머지 환율 칸이 열리고 기준 칸은 잠김');
  await clickOn('#ask-buttons button:first-child');
  await until('문서 설정 저장', 'document.getElementById("ask").hidden && window.__calls.filter((c) => c.cmd === "doc_apply").length === 1');
  const sent = (await calls()).filter((c) => c.cmd === 'doc_apply').map((c) => c.args.op);
  ok(sent.length === 1 && sent[0].op === 'batch', `저장은 batch 하나: ${JSON.stringify(sent)}`);
  const ops = sent[0].ops;
  ok(ops.map((o) => o.op).join() === 'set_custom_units,set_units_system,set_currency', `편집 순서: ${ops.map((o) => o.op)}`);
  ok(JSON.stringify(ops[0].custom_units) === JSON.stringify({ name: '구조', parent: 'SI', picks: ['mm', 'kN', 'MPa'] }) && ops[1].system === '구조', `정의·이름: ${JSON.stringify(ops)}`);
  ok(JSON.stringify(ops[2].currency) === JSON.stringify({ base: 'KRW', rates: { USD: 1350, JPY: 9 } }), `환율표: ${JSON.stringify(ops[2])}`);
  await open();
  ok(await read('단위계') === 'custom' && await read('사용자 단위계 이름') === '구조' && await read('사용자 단위계 단위 목록') === 'mm, kN, MPa', '다시 열면 응답 settings 가 단위계 칸에 반영');
  ok(await read('기준 화폐') === 'KRW' && await read('환율 USD') === '1350' && await disabled('환율 KRW'), '다시 열면 환율표 칸도 반영');
  await clickOn('#ask-buttons button:last-child');
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, settings: { units_system: 'SI', tol: null, ctol: null, result_format: null, region_formats: {}, header_footer: '', currency: null, custom_units: null } } })]);
CASES.push(['83c 문서 설정: 기준 화폐를 바꾸면 환율 칸이 새 기준으로 다시 계산되고, 이름 없는 사용자 단위계는 저장하지 않고 안내한다', () => withBrowser(async () => {
  const open = async () => {
    await evaluate('document.getElementById("docopts-open").click()');
    await until('문서 설정 열림', '!document.getElementById("ask").hidden && !!document.querySelector("[aria-label=\\"사용자 단위계 이름\\"]")');
  };
  const put = (label, value) => evaluate(`(() => { const e = document.querySelector('[aria-label="${label}"]'); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  const read = (label) => evaluate(`document.querySelector('[aria-label="${label}"]').value`);
  const hidden = (label) => evaluate(`document.querySelector('[aria-label="${label}"]').hidden`);
  await open();
  await put('기준 화폐', 'USD');
  ok(await read('환율 JPY') === String(Number((9 / 1350).toPrecision(12))) && await read('환율 KRW') === String(Number((1 / 1350).toPrecision(12))) && await read('환율 USD') === '', `기준을 USD 로: JPY=${await read('환율 JPY')} KRW=${await read('환율 KRW')}`);
  ok(!await hidden('환율표 안내'), '다시 계산했다는 안내가 보임');
  await put('단위계', 'custom');
  ok(!await hidden('단위계 안내'), '이름 없는 사용자 단위계 안내가 보임');
  await clickOn('#ask-buttons button:first-child');
  await until('같은 칸으로 다시 열림', '!document.getElementById("ask").hidden && !!document.querySelector("[aria-label=\\"사용자 단위계 이름\\"]")');
  ok((await calls()).filter((c) => c.cmd === 'doc_apply').length === 0, '막힌 저장은 편집을 보내지 않음');
  ok(await read('단위계') === 'custom' && await read('기준 화폐') === 'USD', '다시 열린 대화상자는 고치던 칸 그대로');
  await put('사용자 단위계 이름', '구조');
  await clickOn('#ask-buttons button:first-child');
  await until('저장', 'document.getElementById("ask").hidden && window.__calls.filter((c) => c.cmd === "doc_apply").length === 1');
  const ops = (await calls()).find((c) => c.cmd === 'doc_apply').args.op.ops;
  ok(ops.map((o) => o.op).join() === 'set_custom_units,set_units_system,set_currency' && ops[2].currency.base === 'USD' && ops[2].currency.rates.JPY === Number((9 / 1350).toPrecision(12)), `저장: ${JSON.stringify(ops)}`);
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, settings: { units_system: 'SI', tol: null, ctol: null, result_format: null, region_formats: {}, header_footer: '', currency: { base: 'KRW', rates: { USD: 1350, JPY: 9 } }, custom_units: null } } })]);
// 그림 영역(imgver): ＋ 메뉴 '그림 영역 더하기'가 켜져 있고, 그림 선택 → 열기 대화상자(그림 확장자) → image_import → kind op(asset_id) → image_load 로 미리보기 data URL.
const IMG_ID = 'ab'.repeat(32);
const IMG_DOC = (path) => ({ ...summary, path, regions: [mview('m1', 'a', 'a'), { section: 's', id: 'i1', kind: 'image', spec: { asset_id: '', alt: '도면', select: '' } }] });
const pickButton = `[...document.querySelectorAll('#regions [data-region-id="i1"] button')].find((b) => b.textContent === '그림 선택…')`;
CASES.push(['80 그림: ＋ 메뉴 항목이 켜지고 그림 선택은 대화상자 → image_import → kind op → 미리보기', () => withBrowser(async () => {
  await clickOn('#add-open');
  ok(await evaluate(`(() => { const i = document.querySelector('#add-pop #add-image'); return !!i && !i.disabled && i.textContent.trim() === '그림 영역 더하기'; })()`), '메뉴 항목이 켜짐');
  await until('그림 선택 단추', `!!(${pickButton}) && !(${pickButton}).disabled`);
  await evaluate(`window.__pickTo = 'C:/x.png'; window.__imageId = ${JSON.stringify(IMG_ID)}; window.__png = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3]; window.__calls.length = 0; (${pickButton}).click()`);
  await until('편집 요청', `window.__calls.some((c) => c.cmd === 'doc_apply' && c.args.op.kind === 'image')`);
  const all = await calls();
  const pick = all.find((c) => c.cmd === 'dialog_pick').args;
  ok(JSON.stringify(pick.exts) === '["png","jpg","jpeg","gif","webp"]' && pick.saving === false, `열기 대화상자: ${JSON.stringify(pick)}`);
  const imp = all.find((c) => c.cmd === 'image_import').args;
  ok(imp.id === 'd1' && imp.path === 'C:/x.png', `image_import: ${JSON.stringify(imp)}`);
  const op = all.find((c) => c.cmd === 'doc_apply' && c.args.op.kind === 'image').args.op;
  ok(op.op === 'kind' && op.region === 'i1' && op.spec.asset_id === IMG_ID && op.spec.alt === '도면', `kind op: ${JSON.stringify(op)}`);
  await until('미리보기', `document.querySelector('#regions [data-region-id="i1"] img')?.src.startsWith('data:image/png;base64,')`);
  ok((await calls()).some((c) => c.cmd === 'image_load' && c.args.asset === IMG_ID), '자산을 읽어 그림을 그림');
  ok(problems().length === 0, problems().join(' | '));
}, { doc: IMG_DOC('C:/a.odpad') })]);

CASES.push(['81 그림: 저장 전(이름 없는) 문서는 대화상자 없이 알림 글', () => withBrowser(async () => {
  await until('그림 선택 단추', `!!(${pickButton}) && !(${pickButton}).disabled`);
  await evaluate(`window.__calls.length = 0; (${pickButton}).click()`);
  await until('알림 글', `document.querySelector('#regions [data-region-id="i1"] [role=status]')?.textContent.includes('먼저 문서를 저장하세요')`);
  ok(!(await calls()).some((c) => c.cmd === 'dialog_pick' || c.cmd === 'image_import'), '대화상자도 명령도 없음');
  ok(problems().length === 0, problems().join(' | '));
}, { doc: IMG_DOC(null) })]);

// 검증 블록(imgver): ＋ 메뉴 항목, target 이 없는 옛 블록은 '미지원', 비교 대상을 적으면 kind op 한 개 → 재계산 결과의 통과 판정이 글자·기호로 보인다.
const VERIFY_SPEC = { reference: '250 MPa', tol: '5 MPa', tol_source: '표 3' };
const verdictOf = (verdict, label, extra = {}) => ({ text: label, verify: { verdict, label, tol_source: '표 3', ...extra } });
CASES.push(['82 검증 블록: ＋ 메뉴 항목 · 옛 블록은 미지원 · 대상을 적으면 kind op → 통과 판정 표시', () => withBrowser(async () => {
  await clickOn('#add-open');
  ok(await evaluate(`(() => { const i = document.querySelector('#add-pop #add-verify'); return !!i && !i.disabled && i.textContent.trim() === '검증 영역 넣기'; })()`), '메뉴 항목이 켜짐');
  const chip = `document.querySelector('#regions [data-region-id="v1"] .verify-judge .chip')?.textContent`;
  await until('옛 블록 미지원', `(${chip}) === '– 미지원'`);
  const target = `document.querySelector('#regions [data-region-id="v1"] input[aria-label^="비교 대상"]')`;
  ok(await evaluate(`(${target}).value === ''`), '대상 칸은 비어 있음');
  await evaluate(`window.__verifyReply = ${JSON.stringify(verdictOf('pass', '통과', { actual: { v: 252e6, unit: 'kg/(m*s^2)' }, diff: { v: 2e6, unit: 'kg/(m*s^2)' } }))}; window.__calls.length = 0; const i = ${target}; i.focus(); i.value = 'sigma_max'; i.dispatchEvent(new Event('input', { bubbles: true })); i.dispatchEvent(new Event('change', { bubbles: true }))`);
  await until('편집 요청', `window.__calls.some((c) => c.cmd === 'doc_apply' && c.args.op.kind === 'verify')`);
  const op = (await calls()).find((c) => c.cmd === 'doc_apply' && c.args.op.kind === 'verify').args.op;
  ok(op.op === 'kind' && op.region === 'v1' && JSON.stringify(op.spec) === JSON.stringify({ ...VERIFY_SPEC, target: 'sigma_max' }), `kind op: ${JSON.stringify(op)}`);
  await until('통과 판정', `(${chip}) === '✓ 통과'`);
  ok(await evaluate(`document.querySelector('#regions [data-region-id="v1"] .verify-judge .chip').className === 'chip s-pass'`), '통과 class');
  ok(await evaluate(`document.querySelector('#regions [data-region-id="v1"] .verify-judge dl').textContent.includes('실제값')`), '실제값 표시');
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, path: 'C:/a.odpad', regions: [mview('m1', 'a', 'a'), { section: 's', id: 'v1', kind: 'verify', spec: VERIFY_SPEC }], results: { v1: verdictOf('unsupported', '미지원', { reason: '비교 대상(target)이 없는 옛 검증 블록입니다' }) } } })]);


// W7-9 LB4: 영역 넣기 메뉴 '라이브러리 폴더 열기' → library_dir_open 한 번 → 열린 경로를 화면 글로 알림, 실패는 오류 글. (실제 폴더 만들기·열기는 pad-app library_lb4.rs 와 손 시험.)
CASES.push(['97 라이브러리 폴더 열기: 메뉴 항목 → library_dir_open 호출 한 번, 열린 경로를 알리고 실패는 오류 글', () => withBrowser(async () => {
  await evaluate(`window.__libraryDir = 'C:/데이터/library'; window.__calls.length = 0`);
  await clickOn('#add-open');
  ok(await evaluate(`document.getElementById('library-open')?.getAttribute('role') === 'menuitem'`), '메뉴 항목이 menuitem 으로 있다');
  await clickOn('#library-open');
  await until('경로 알림', `Array.from(document.querySelectorAll('.otoast-text'), (e) => e.textContent).join(' ').includes('C:/데이터/library')`);
  ok(await evaluate(`!document.querySelector('.otoast-error')`), '성공은 오류 표시가 아님');
  const opens = (await calls()).filter((c) => c.cmd === 'library_dir_open');
  ok(opens.length === 1, `library_dir_open 호출 ${opens.length}번`);
  await evaluate(`window.__libraryFail = 'C:/데이터/library: 폴더를 만들지 못했습니다'`);
  await clickOn('#add-open');
  await clickOn('#library-open');
  await until('오류 알림', `!!document.querySelector('.otoast-error') && Array.from(document.querySelectorAll('.otoast-text'), (e) => e.textContent).join(' ').includes('만들지 못했습니다')`);
  ok(problems().length === 0, problems().join(' | '));
})]);

// 화면을 찍어 16×16 화소 블록을 읽는다(R0633 떠 있는 창 시험이 씀)
const shotPixels = async (rects) => {
  const data = (await cdp('Page.captureScreenshot', { format: 'png' })).data;
  return evaluate(`(async () => {
    const img = new Image(); img.src = 'data:image/png;base64,${data}'; await img.decode();
    const c = document.createElement('canvas'); c.width = img.width; c.height = img.height;
    const g = c.getContext('2d', { willReadFrequently: true }); g.drawImage(img, 0, 0);
    const out = { w: img.width, h: img.height, blocks: [] };
    for (const [x, y] of ${JSON.stringify(rects)}) out.blocks.push(Array.from(g.getImageData(x, y, 16, 16).data));
    return out;
  })()`);
};
// R0633·R0645 떠 있는 창: 뒤에 흰 글자를 깔았을 때와 아닐 때 창 안 화소 차이 ≤ 2/255(뒤가 비치지 않는 불투명 판). 창: 배경 설정(질문 상자)·새 메뉴·문서 탐색 판.
CASES.push(['99 떠 있는 창(설정·메뉴·판)은 뒤 내용이 비치지 않는다: 흰 글자 유무 화소 차 ≤ 2/255(불투명 판)·뒤 흐림 없음', () => withBrowser(async () => {
  await cdp('Emulation.setDeviceMetricsOverride', { width: 1600, height: 1000, deviceScaleFactor: 1, mobile: false });
  await sleep(300);
  // 흰 글자 층: 모든 창 밑(z-index 3)에 깐다(다시 읽을 때마다 새로 깐다). 켜고 끄는 것만 다르게 display 로 토글.
  const plant = () => evaluate(`(() => { const d = document.createElement('div'); d.id = 'probe-text'; d.textContent = 'WWWWW 가나다 '.repeat(3000);
    d.style.cssText = 'position:fixed;inset:0;z-index:3;overflow:hidden;color:#fff;font:700 24px/1 sans-serif;word-break:break-all;display:none'; document.body.append(d); })()`);
  const restart = async () => {
    await cdp('Page.reload');
    await until('다시 열기', 'document.querySelectorAll("#regions .region").length >= 1');
    await sleep(300); await plant();
  };
  // 창 안에서 글자·단추 없는 16×16 자리를 찾는다(맨 위가 창 자신이거나 글·칸이 없는 안쪽 상자인 자리).
  const freeBlock = (sel) => evaluate(`(() => {
    const w = document.querySelector(${JSON.stringify(sel)}), r = w.getBoundingClientRect();
    const blank = (e) => !(['INPUT', 'BUTTON', 'SVG', 'svg', 'CANVAS', 'LABEL', 'SELECT', 'TEXTAREA', 'A', 'SPAN', 'P', 'SUMMARY'].includes(e.tagName)) && ![...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim());
    // 시작은 모서리 둥글기(칸 24px) 밖 — 6px 안쪽은 둥근 모서리 바깥이라 창 밖 흰 글자가 덮개 뒤로 비친다(창 높이가 바뀌면 글자 무늬가 달라져 우연히 걸린다)
    for (let y = Math.ceil(r.top) + 28; y + 22 < r.bottom - 6; y += 3) for (let x = Math.ceil(r.left) + 28; x + 22 < r.right - 6; x += 3) {
      const pts = [[x, y], [x + 15, y], [x, y + 15], [x + 15, y + 15], [x + 7, y + 7]];
      if (pts.every(([px, py]) => { const t = document.elementsFromPoint(px + 0.5, py + 0.5); const top = t[0]; return (top === w || (w.contains(top) && blank(top))) && t.indexOf(document.getElementById('probe-text')) > t.indexOf(w); })) return [x, y];
    }
    return null;
  })()`);
  const results = [];
  const measure = async (label, sel) => {
    await evaluate(`document.getElementById('probe-text').style.display = 'block'`);
    const at = await freeBlock(sel); ok(at, `${label}: 글자 없는 16×16 자리를 못 찾음`);
    await evaluate(`document.getElementById('probe-text').style.display = 'none'`); await sleep(150);
    const plainShot = (await shotPixels([at, [1200, 500]])).blocks, plain = plainShot[0];
    await evaluate(`document.getElementById('probe-text').style.display = 'block'`); await sleep(150);
    const textShot = (await shotPixels([at, [1200, 500]])).blocks, text = textShot[0];
    let seen = 0; for (let i = 0; i < 1024; i++) if (i % 4 < 3) seen = Math.max(seen, Math.abs(plainShot[1][i] - textShot[1][i])); // 눈금 확인: 창 밖(어두운 덮개 뒤)에는 같은 흰 글자가 보인다
    ok(seen > 10, `${label}: 창 밖에서 흰 글자가 안 보임(차 ${seen}) — 시험 층이 안 깔림`);
    await evaluate(`document.getElementById('probe-text').style.display = 'none'`);
    let diff = 0; for (let i = 0; i < plain.length; i++) if (i % 4 < 3) diff = Math.max(diff, Math.abs(plain[i] - text[i]));
    results.push(`${label} 흰 글자 차 ${diff}/255`);
    ok(diff <= 2, `${label}: 흰 글자를 깔았을 때와 화소 차 ${diff} > 2`);
  };
  const open = async () => {
    await clickOn('#background-settings'); await until('배경 설정 열기', '!document.querySelector("#ask").hidden && document.querySelector(".bg-settings")'); await sleep(200);
  };
  const states = [['딥', {}]];
  for (const [name, value] of states) {
    await restart(value);
    await open();
    ok(await evaluate(`!!getComputedStyle(document.querySelector('#ask .box')).backgroundImage.match(/gradient/) && getComputedStyle(document.querySelector('#ask .box')).backdropFilter === 'none'`), `${name}: 뒤 흐림 없음·바탕 층`);
    await measure(`${name}·설정 창`, '#ask .box');
    await evaluate(`document.getElementById('probe-text').style.display = 'block'`); await sleep(150); // 그림용: 창 뒤에 흰 글자를 깐 채 한 장
    await writeFile(join(SCRATCH, `float-settings.png`), Buffer.from((await cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
    await evaluate(`document.getElementById('probe-text').style.display = 'none'`);
    await esc(); await until('설정 닫기', 'document.querySelector("#ask").hidden');
    await clickOn('#add-open'); await until('영역 넣기 메뉴', '!document.querySelector("#add-pop").hidden'); await sleep(250);
    ok(await evaluate(`(() => { const e = document.querySelector('#add-pop'), s = getComputedStyle(e); return /gradient/.test(s.backgroundImage) && s.backdropFilter === 'none' && true; })()`), `${name}·영역 넣기 메뉴: 바탕 층·번짐 조각(끔이면 없음)·뒤 흐림 없음`);
    await esc(); await until('메뉴 닫기', 'document.querySelector("#add-pop").hidden');
    // 메뉴 바탕은 비어 있는 .menu 하나를 새로 띄워 잰다(창이 새로 생겨도 관찰되는지 겸함)
    await evaluate(`(() => { const m = document.createElement('div'); m.className = 'menu'; m.id = 'probe-menu'; m.style.cssText = 'left:300px;top:420px;width:260px;height:170px'; document.body.append(m); })()`); await sleep(300);
    await measure(`${name}·메뉴(.menu)`, '#probe-menu');
    await evaluate(`document.getElementById('probe-menu').remove()`);
  }
  results.forEach((l) => console.log('      ' + l));
  ok(problems().length === 0, problems().join(' | '));
}, { doc: summary })]);

// R0645 딥 하나: 계산 화면(우하단 도형·본문 밑)·번짐 잔재 없음·판 불투명·설정 창 칸 겹침 없음.
CASES.push(['D1 딥 하나: 계산 화면 도형(우하단·본문 밑)·번짐·테마·칸 불투명 잔재 없음·판 불투명·설정 창 칸 겹침 없음', () => withBrowser(async () => {
  await cdp('Emulation.setDeviceMetricsOverride', { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
  await evaluate(`localStorage.setItem('odyssey.pad.bg', JSON.stringify({ v: 3, skin: 'base', s1: 60, panel: 30 }))`); // 옛 번짐 저장값이 있어도 안 읽는다
  await cdp('Page.reload');
  await until('다시 열기', 'document.querySelectorAll("#regions .region").length >= 1');
  await sleep(300);
  ok(await evaluate(`(() => { const d = document.documentElement, cs = getComputedStyle(d); return !document.querySelector('.app-bg, canvas.app-bg-img') && d.dataset.bg === undefined && d.dataset.skin === undefined && !d.style.getPropertyValue('--bgimg-panel') && !cs.getPropertyValue('--aur-1').trim() && !cs.getPropertyValue('--bgimg-panel').trim() && !cs.getPropertyValue('--float-tint').trim() && !cs.getPropertyValue('--float-img').trim() && !('bleedParams' in window.padBackground) && !('SKINS' in window.padBackground) && window.padDefaultSkin === undefined; })()`), '번짐 층·data-bg·data-skin·번짐 변수·번짐 함수·첫 실행 테마 훅 없음');
  const base = await evaluate(`(() => { const cs = getComputedStyle(document.documentElement); return { bg: cs.getPropertyValue('--bg').trim(), primary: cs.getPropertyValue('--primary').trim(), body: getComputedStyle(document.body).backgroundColor, app: getComputedStyle(document.querySelector('.app')).backgroundColor }; })()`);
  ok(base.bg === '#0c0d11' && base.primary === '#ff8f2e', `창 바탕 #0c0d11·primary 주황: ${JSON.stringify(base)}`);
  ok(await evaluate(`(() => { const g = (q) => getComputedStyle(document.querySelector(q)).backgroundImage; return /url\\("data:image\\/svg/.test(g('#regions')) && ['.ribbon', '.topbar', '#regions'].every((q) => /linear-gradient\\(.*rgb\\(35, 38, 47\\).*rgb\\(13, 14, 18\\)/.test(g(q)) && !/rgba/.test(g(q))) && getComputedStyle(document.getElementById('regions')).backdropFilter === 'none'; })()`), '판: #23262f → #0d0e12 불투명 그라데이션·계산판에 아이콘 도형 층·뒤 흐림 없음');
  ok(await evaluate(`(() => { const a = document.querySelector('.topbar').getBoundingClientRect(), b = document.getElementById('regions').getBoundingClientRect(); return a.bottom <= b.top + 1 && b.right <= innerWidth + 1 && b.bottom <= innerHeight + 1; })()`), '계산 화면: 윗줄과 계산판이 안 겹치고 창 안에 듦');
  await writeFile(join(SCRATCH, 'deep-calc.png'), Buffer.from((await cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  await clickOn('#background-settings'); await until('배경 설정 열기', '!document.querySelector("#ask").hidden && document.querySelector(".bg-settings")'); await sleep(250);
  const rows = await evaluate(`(() => { const box = document.querySelector('#ask .box').getBoundingClientRect(), list = [...document.querySelector('.bg-settings').children].filter((e) => e.getBoundingClientRect().height > 0).map((e) => e.getBoundingClientRect());
    let overlap = 0; for (let i = 0; i < list.length; i++) for (let j = i + 1; j < list.length; j++) if (list[i].top < list[j].bottom - 1 && list[j].top < list[i].bottom - 1 && list[i].left < list[j].right - 1 && list[j].left < list[i].right - 1) overlap += 1;
    const s = getComputedStyle(document.querySelector('#ask .box'));
    return { overlap, rows: list.length, inside: box.left >= 0 && box.top >= 0 && box.right <= innerWidth && box.bottom <= innerHeight, opaque: /linear-gradient/.test(s.backgroundImage) && !/rgba/.test(s.backgroundImage) && s.boxShadow !== 'none' && s.backdropFilter === 'none' }; })()`);
  ok(rows.rows >= 1 && rows.overlap === 0 && rows.inside && rows.opaque, `설정 창: 줄 ${rows.rows}개·겹침 ${rows.overlap}·창 안 ${rows.inside}·불투명 판+그늘 ${rows.opaque}`);
  await writeFile(join(SCRATCH, 'deep-settings.png'), Buffer.from((await cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  await esc(); await until('설정 닫기', 'document.querySelector("#ask").hidden');
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, regions: [mview('m1', 'a+a', 'a+a'), tview('t1', hello)] } })]);

// ---- 밝게 테마(R0662): 어둡게·밝게 두 벌 캡처와 밝게 화면 검사 ----
// 밝게는 문서 뿌리 data-theme="light" 로 고른다 — 앱이 쓰는 한 곳(padAppColor.theme)을 그대로 부른다. 어둡게는 속성이 없는 것(지금 화면).
// 캡처: SMOKE_CAPS(기본: 이번 실행의 임시 폴더/caps — 끝에 지워진다)에 <테마>-<화면>.png. 시험 자료는 표본 문서뿐이다. SMOKE_THEMES=dark 면 어둡게만(옛 트리와 어둡게 캡처 비교용).
// 계산된 색은 rgb()/rgba() 또는 color(srgb r g b / a)(color-mix 결과, 0~1)로 온다 — 둘 다 0~255 의 [r, g, b, a] 로 읽는다.
const PARSE_COLOR = `const parse = (c) => { const n = c.match(/[\\d.]+/g).map(Number); const unit = c.startsWith('color(') ? 255 : 1; return [n[0] * unit, n[1] * unit, n[2] * unit, n.length > 3 ? n[3] : 1]; };`;
const THEME_PROBE = await readFile(join(HERE, 'theme_probe.js'), 'utf8');
const CAPS = process.env.SMOKE_CAPS ?? join(SCRATCH, 'caps');
const THEMES = (process.env.SMOKE_THEMES ?? 'dark,light').split(',');
// 테마는 실제 앱 길로 바꾼다: 색 파일의 테마 줄이 바뀐 뒤 Rust 가 `app_colors` 답(theme·default·ink 를 같이 싣는다)을 `app-colors-changed` 로 보내면 appcolor.js 가 그 답을 apply 한다.
// 속성만 붙이면(예전 방식) 대표색을 바꾼 밝게 화면에서 ink 가 없어 초점 선·테두리가 기본 ink 로 남고 설정 줄 눌림도 옛 값이다. 이 시험의 문서는 모두 appColors 를 줘야 한다.
const setTheme = (t) => evaluate(`(async () => {
  window.__appTheme = ${JSON.stringify(t)};
  const answer = await window.__TAURI__.core.invoke('app_colors');
  if (!answer) throw new Error('이 문서는 appColors 가 없어 실제 길로 테마를 바꿀 수 없다');
  window.__listeners['app-colors-changed']({ payload: answer });
})()`);
const THEME_FOUND = [];
// 한 화면: 어둡게 캡처 → 밝게 캡처 → 밝게 탐침(명암비·어둡게 조각). 끝나면 어둡게로 돌려 놓아 다음 화면 준비가 지금 모양에서 이어진다.
const sizeTo = (height) => cdp('Emulation.setDeviceMetricsOverride', { width: 1200, height, deviceScaleFactor: 1, mobile: false }); // 창 크기를 바꾸면 열린 메뉴가 닫히므로 화면을 열기 전에 맞춘다
async function themeShot(name, { frames = [], skip = [] } = {}) {
  await mkdir(CAPS, { recursive: true });
  for (const theme of THEMES) {
    await setTheme(theme);
    await sleep(450);
    await writeFile(join(CAPS, `${theme}-${name}.png`), Buffer.from((await cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
    if (theme !== 'light') continue;
    for (const frame of [null, ...frames]) {
      const r = await evaluate(`${THEME_PROBE}\nthemeProbe(${JSON.stringify({ frame, skip })})`);
      const at = frame ? `${name}(${frame})` : name;
      console.log(`      밝게 ${at}: 글 ${r.texts}·아이콘 ${r.icons} 검사, 명암비 미달 ${r.low.length}, 어둡게 조각 ${r.dark.length}`);
      for (const x of [...r.low, ...r.dark].slice(0, 25)) THEME_FOUND.push(`${at} ${x.kind} ${x.sel} ${x.fg ? `${x.fg} on ` : ''}${x.bg}${x.ratio ? ` ${x.ratio}/${x.need}` : ` ${x.area}px²`}`);
    }
  }
  await setTheme('dark');
}
const themeVerdict = () => { const found = THEME_FOUND.splice(0); ok(found.length === 0, `밝게 화면 ${found.length}건:\n      ${found.join('\n      ')}`); };
const lightMain = { ...summary, regions: [mview('m1', 'a+a', 'a+a'), tview('t1', hello), sview('s1', [], 'ballscrew'), aview], results: { s1: selResult('적합') } };

CASES.push(['T1 밝게(R0662) 주 화면: 문서(수식·글·셀렉터·해석)와 영역 넣기 메뉴·찾기·팩 목록·배경 설정 — 두 테마 캡처, 밝게는 명암비·어둡게 조각 검사', () => withBrowser(async () => {
  await sleep(600);
  await sizeTo(1100);
  await themeShot('main');
  await sizeTo(800);
  await clickOn('#add-open');
  await until('영역 넣기 메뉴', '!document.querySelector("#add-pop").hidden');
  await themeShot('add-menu');
  await esc();
  await evaluate('document.querySelector(".ProseMirror").focus()');
  await press({ key: 'k', code: 'KeyK', vk: 75, mods: 2 });
  await until('찾기 띠', '!document.querySelector("#find-bar").hidden');
  await commitText('안녕');
  await until('글 일치', 'document.querySelector("#find-count").textContent === "1 / 1개 일치"');
  await themeShot('find');
  await esc();
  await evaluate(`window.__packs = [{ name: 'pack0', title: '표본 선정기 팩', version: '1.0', tools: [], state: '정상', signer: '시험' }, { name: 'pack1', title: '표본 선정기 팩 둘', version: '1.0', tools: [], state: '서명 없음', signer: '시험' }]`);
  await clickOn('#pack-list');
  await until('팩 질문', '!document.querySelector("#ask").hidden');
  await themeShot('pack-list');
  await esc();
  await until('팩 질문 닫힘', 'document.querySelector("#ask").hidden');
  await clickOn('#background-settings');
  await until('배경 설정 열기', '!document.querySelector("#ask").hidden && !!document.querySelector(".app-color")');
  // 저작권 표시(R0670): 글 그대로·대표색 줄·팩 설명 줄(R0749) 아래 맨 끝·대화상자 안에서 안 잘림(1200·360 폭) — 보조 글 색은 themeShot 의 밝게 명암비 검사가 본다
  const copyrightLine = () => evaluate(`(() => { const p = document.querySelector('.bg-copyright'), box = document.querySelector('.bg-settings'); if (!p) return null; const r = p.getBoundingClientRect(), b = box.getBoundingClientRect(); return { text: p.textContent, last: box.lastElementChild === p, after: p.previousElementSibling === document.querySelector('.pack-explain') && document.querySelector('.pack-explain').previousElementSibling === document.querySelector('.app-color'), inside: r.left >= b.left - 1 && r.right <= b.right + 1 && p.scrollWidth <= p.clientWidth + 1 && r.height > 0 }; })()`);
  const wide = await copyrightLine();
  ok(wide && wide.text === '© 2026 Moon. 무상 사용 허락, 보증 없음.' && wide.last && wide.after && wide.inside, `배경 설정 맨 아래 저작권 표시: ${JSON.stringify(wide)}`);
  await themeShot('settings');
  await cdp('Emulation.setDeviceMetricsOverride', { width: 360, height: 800, deviceScaleFactor: 1, mobile: false });
  await sleep(300);
  const narrow = await copyrightLine();
  ok(narrow && narrow.inside, `좁은 폭(360)에서도 저작권 표시가 안 잘림: ${JSON.stringify(narrow)}`);
  await themeShot('settings-narrow');
  await sizeTo(800);
  await esc();
  const p = problems();
  ok(p.length === 0, p.join(' | '));
  themeVerdict();
}, { doc: { ...lightMain, appColors: APP_COLOR_PINK }, count: 4 })]);

// 메모·태그·링크가 있는 표본 문서(45 와 같은 모양) — 속성 판·메모 대화상자·수식 편집 화면에 쓴다
const lightMemo = { ...summary, regions: [{ ...mview('m1', 'a', 'a'), tags: ['검토', '승인 전'], memo: '<검토 메모>\n근거 확인' }, tview('t1', { type: 'doc', content: [
  { type: 'heading', attrs: { level: 2 }, content: [{ type: 'text', text: '검토 제목' }] },
  { type: 'paragraph', content: [{ type: 'text', text: '제목으로 가기', marks: [{ type: 'link', attrs: { href: '#t1?heading=0' } }] }] }, para('새 링크')] })] };
CASES.push(['T2 밝게(R0662) 판·대화 상자: 찾기 막대·메모 대화상자·문서 설정·탭 메뉴·수식 편집', () => withBrowser(async () => {
  await sleep(500);
  await themeShot('memo-links');
  for (const [id, panel, shot] of [['find-open', 'find-bar', 'find-bar']]) {
    await clickOn(`#${id}`);
    await until(shot, `!document.getElementById('${panel}').hidden`);
    await themeShot(shot);
    await clickOn(`#${id}`);
    await until(`${shot} 닫힘`, `document.getElementById('${panel}').hidden`);
  }
  await evaluate('document.querySelector(".ProseMirror").focus()');
  await press({ key: 'm', code: 'KeyM', vk: 77, mods: 3 });
  await until('메모 대화상자', '!!document.querySelector("dialog[open] textarea")');
  await themeShot('memo-dialog');
  await esc();
  await until('메모 대화상자 닫힘', '!document.querySelector("dialog[open]")');
  await evaluate('document.getElementById("docopts-open").click()');
  await until('문서 설정 열림', '!document.getElementById("ask").hidden && !!document.querySelector("[aria-label=\\"단위계\\"]")');
  await themeShot('docopts');
  await esc();
  await until('문서 설정 닫힘', 'document.getElementById("ask").hidden');
  await evaluate('(() => { const t = document.querySelector("#tabs .tab"); t.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, clientX: 40, clientY: 20 })); })()');
  await until('탭 메뉴', '!document.querySelector("#ctx").hidden');
  await themeShot('tab-menu');
  await esc();
  await clickOn('#regions [data-region-id="m1"] .mathview');
  await until('수식 칸', '!!document.querySelector("#regions math-field")');
  await themeShot('math-edit');
  await esc();
  const p = problems();
  ok(p.length === 0, p.join(' | '));
  themeVerdict();
}, { doc: { ...lightMemo, settings: { units_system: 'SI', tol: null, ctol: null, result_format: null, region_formats: {}, header_footer: '' }, appColors: APP_COLOR_PINK }, count: 2 })]);

CASES.push(['T3 밝게(R0662) 셀렉터 도식: 등각 선 묶음 카드·기구 입체 카드·메커니즘북 격자', async () => {
  await withBrowser(async () => {
    await until('도식 단추', `!!document.querySelector('${toggle}') && !document.querySelector('${toggle}').hidden`);
    await until('live', sceneReady, 20000);
    await sleep(500);
    // 밝게에서 대표색(lit) 부품의 몸통(슬라이더)은 같은 도식의 받침 몸통과 밝기가 갈려야 한다(WCAG 상대 휘도 비 ≥ 1.3) — 화면 색만 본다(내보내기는 T6 이 같은지 본다)
    await setTheme('light');
    const lumRatio = await evaluate(`(() => {
      ${PARSE_COLOR}
      const lum = (c) => { const [r, g, b] = parse(c).slice(0, 3).map((x) => { x /= 255; return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
      const lit = document.querySelector('#regions .mf-solid[data-lit] > .mf-fill'), base = document.querySelector('#regions .si-part:not([data-color]) .mf-solid:not([data-lit]) > .mf-fill');
      if (!lit || !base) return null;
      const [a, b] = [lum(getComputedStyle(lit).fill), lum(getComputedStyle(base).fill)].sort((x, y) => y - x);
      return (a + 0.05) / (b + 0.05);
    })()`);
    ok(lumRatio !== null && lumRatio >= 1.3, `밝게 슬라이더 몸통과 받침 몸통의 휘도 비 ${lumRatio === null ? '요소 없음' : lumRatio.toFixed(3)} < 1.3`);
    await setTheme('dark');
    await themeShot('sel-iso');
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  }, { doc: { ...sceneSummary, appColors: APP_COLOR_DEFAULT }, count: 2 });
  await withBrowser(async () => {
    await until('기구 카드', `!!document.querySelector('#regions .sel3d-panel figure.mf[data-kind="ball_screw"] .mf-svg .mf-solid')`, 20000);
    await sleep(500);
    await themeShot('sel-mech');
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  }, { doc: { ...mechSummary, appColors: APP_COLOR_DEFAULT }, count: 2 });
  await withBrowser(async () => {
    await until('격자 13장', `document.querySelectorAll('#regions .mg-keep .mg-card').length === 13`, 20000);
    await evaluate(`document.querySelector('#regions .mg-card[data-kind="worm"]').scrollIntoView({ block: 'center' })`);
    await clickOn('#regions .mg-card[data-kind="worm"]');
    await until('큰 도식', `!!document.querySelector('#regions .mg-detail figure.mf[data-kind="worm"] input.mf-range')`);
    await sleep(500);
    await themeShot('mech-gallery');
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  }, { doc: { ...summary, regions: [{ section: 's', id: 'g1', kind: 'mechanism', spec: { figure: 'gallery' } }], appColors: APP_COLOR_DEFAULT }, count: 1 });
  themeVerdict();
}]);


const regionsDoc = { ...summary, path: 'C:/a.odpad', plotFrame, regions: [mview('m1', 'a', 'a'),
  { section: 's', id: 'sh1', kind: 'sheet', spec: { cells: { A1: '3', A2: '1' } } },
  { section: 's', id: 'p1', kind: 'plot', spec: { kind: 'histogram', traces: [{ y: 'h8' }] } },
  { section: 's', id: 'v1', kind: 'verify', spec: VERIFY_SPEC }, { section: 's', id: 'v2', kind: 'verify', spec: VERIFY_SPEC }, { section: 's', id: 'v3', kind: 'verify', spec: VERIFY_SPEC }],
  results: { v1: verdictOf('pass', '통과', { actual: { v: 252e6, unit: 'kg/(m*s^2)' }, diff: { v: 2e6, unit: 'kg/(m*s^2)' } }), v2: verdictOf('fail', '실패', { actual: { v: 270e6, unit: 'kg/(m*s^2)' }, diff: { v: 20e6, unit: 'kg/(m*s^2)' } }), v3: verdictOf('unsupported', '미지원', { reason: '비교 대상(target)이 없는 옛 검증 블록입니다' }) },
  sceneTool: null, appColors: APP_COLOR_PINK };
CASES.push(['T5 밝게(R0662) 영역 종류: 시트·그래프·검증 판정(통과·실패·미지원)·구역·내 선정기 탭', () => withBrowser(async () => {
  await sleep(800);
  await sizeTo(2200);
  await themeShot('regions');
  await sizeTo(800);
  await openMysel();
  await until('내 선정기 탭', `document.body.dataset.view === 'mysel'`);
  await until('목록', `document.querySelectorAll('#mysel-view .msel-item').length === 2`);
  await clickOn('#mysel-view .msel-item');
  await until('계산 결과', `!!document.querySelector('#mysel-view .msel-table')`);
  await themeShot('mysel');
  const p = problems();
  ok(p.filter((x) => !GPU_NOISE.test(x)).length === 0, p.join(' | '));
  themeVerdict();
}, { doc: regionsDoc, count: 6 })]);

// 내보내기는 테마·대표색과 무관해야 한다(R0662·R0660 W1): 같은 도식을 어둡게·밝게·분홍 대표색에서 PDF 용 정지 그림으로 굽고 byte 가 같은지 본다.
const pdfImage = async () => {
  await evaluate(`window.__pdfTo = 'C:/o.pdf'; window.__calls.length = 0`);
  await clickOn('#pdf');
  await until('PDF 요청', `window.__calls.some((c) => c.cmd === 'doc_print_pdf')`);
  return (await calls()).find((c) => c.cmd === 'doc_print_pdf').args.sceneImages?.s1 ?? null;
};
const invariantPng = async (label) => {
  const base = await pdfImage();
  ok(base && base.startsWith('data:image/png;base64,') && base.length > 1000, `${label}: 기준 그림`);
  ok(await pdfImage() === base, `${label}: 같은 상태에서 두 번 구우면 같다(비교의 바닥)`);
  const states = { 밝게: () => setTheme('light'), '분홍 대표색': async () => { await setTheme('dark'); await evaluate(`window.padAppColor.apply(${JSON.stringify(APP_COLOR_PINK)})`); }, '밝게+분홍': () => setTheme('light') };
  for (const [name, put] of Object.entries(states)) {
    await put(); await sleep(300);
    ok(await pdfImage() === base, `${label}: ${name} 에서 구운 PDF 그림이 어둡게·기본색과 다르다(화면 값이 새고 있다)`);
  }
  await setTheme('dark');
};
CASES.push(['T6 내보내기는 테마와 무관(R0662·R0660 W1): 등각 도식·기구 카드의 PDF 정지 그림이 어둡게·밝게·분홍 대표색에서 같다', async () => {
  await withBrowser(async () => {
    await until('도식 단추', `!!document.querySelector('${toggle}') && !document.querySelector('${toggle}').hidden`);
    await until('live', sceneReady, 20000);
    await sleep(400);
    await invariantPng('등각 도식');
  }, { doc: { ...sceneSummary, appColors: APP_COLOR_DEFAULT }, count: 2 });
  await withBrowser(async () => {
    await until('기구 카드', `!!document.querySelector('#regions .sel3d-panel figure.mf[data-kind="ball_screw"] .mf-svg .mf-solid')`, 20000);
    await sleep(400);
    await invariantPng('기구 카드');
  }, { doc: { ...mechSummary, appColors: APP_COLOR_DEFAULT }, count: 2 });
}]);

CASES.push(['T7 밝게 탐침 자가 점검(R0662): 어둡게에서는 어둡게 조각을 찾고, 밝게에서 글자색을 흰색으로 바꾸면 명암비 미달을 찾는다', () => withBrowser(async () => {
  const probe = (frame = null) => evaluate(`${THEME_PROBE}\nthemeProbe(${JSON.stringify({ frame })})`);
  await sleep(400);
  const dark = await probe();
  ok(dark.dark.length > 0, '어둡게 화면에서 어둡게 조각이 하나도 안 잡히면 탐침이 죽은 것');
  await setTheme('light');
  await sleep(300);
  ok((await probe()).low.length === 0 && (await probe()).dark.length === 0, '밝게 기준 화면은 0건');
  await evaluate(`document.documentElement.style.setProperty('--text', '#ffffff')`);
  await sleep(200);
  ok((await probe()).low.length > 0, '밝은 판 위 흰 글자는 명암비 미달로 잡혀야 한다');
  await evaluate(`document.documentElement.style.removeProperty('--text')`);
  await setTheme('dark');
  ok(await evaluate(`document.documentElement.getAttribute('data-theme') === null && getComputedStyle(document.documentElement).colorScheme === 'dark'`), '어둡게로 돌리면 속성이 없고 color-scheme 은 dark');
  await setTheme('light');
  ok(await evaluate(`getComputedStyle(document.documentElement).colorScheme === 'light'`), '밝게에서 color-scheme 은 light(기본 입력·스크롤 막대)');
}, { doc: { ...lightMain, appColors: APP_COLOR_DEFAULT }, count: 4 })]);

// ---- 테마 줄(R0662 둘째 마디): 설정 '테마' 줄·app_theme_set·바깥 변경 따라오기·브라우저만일 때 조용함 ----
const attrOf = () => evaluate(`document.documentElement.getAttribute('data-theme')`);
const pressedOf = () => evaluate(`[...document.querySelectorAll('.ac-theme-opt')].map((b) => b.getAttribute('aria-pressed')).join()`);
const openSettings = async () => { await clickOn('#background-settings'); await until('배경 설정 열기', '!document.querySelector("#ask").hidden && !!document.querySelector(".app-color")'); };
const themeCalls = async () => (await calls()).filter((c) => c.cmd === 'app_theme_set').map((c) => c.args.theme);
CASES.push(['T8 테마 줄(R0662): 대표색 줄 바로 위·눌림·누르면 app_theme_set 한 번에 바로 반영(밝게 화면 명암비 0건)·실패 글·바깥 변경이 초점 때 따라옴·대표색과 함께 --acc-ink', () => withBrowser(async () => {
  await mkdir(CAPS, { recursive: true });
  await sizeTo(800);
  ok(await attrOf() === null, '시작은 어둡게(속성 없음)');
  await openSettings();
  ok(await evaluate(`(() => { const a = document.querySelector('.app-color'); const rows = [...a.children].filter((c) => c.classList.contains('ac-line')); return rows.length === 2 && rows[0].classList.contains('ac-theme') && rows[0].textContent.startsWith('테마') && rows[1].textContent.startsWith('대표색') && rows[0].nextElementSibling === rows[1]; })()`), '테마 줄이 대표색 줄 바로 위');
  ok(await evaluate(`[...document.querySelectorAll('.ac-theme-opt')].map((b) => b.textContent).join() === '어둡게,밝게'`), '어둡게·밝게 둘');
  ok(await pressedOf() === 'true,false', '지금 값(어둡게)이 눌림');
  ok(await evaluate(`!document.querySelector('.app-color button[type=submit], .app-color .ac-save')`), '저장 단추를 거치지 않는다');
  await writeFile(join(CAPS, 'dark-settings-theme.png'), Buffer.from((await cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  await evaluate('window.__calls.length = 0');
  await clickOn('.ac-theme-opt[data-theme-value="light"]');
  await until('밝게 반영', `document.documentElement.getAttribute('data-theme') === 'light'`);
  ok(JSON.stringify(await themeCalls()) === '["light"]', 'app_theme_set 한 번(light)');
  ok(await pressedOf() === 'false,true', '누른 값이 눌림');
  ok(await evaluate(`getComputedStyle(document.documentElement).colorScheme === 'light'`), '밝게에서 color-scheme 도 따라온다');
  ok(await evaluate(`document.documentElement.style.getPropertyValue('--acc-ink')`) === '#802e45', '밝게+바꾼 색(분홍)이면 Rust 가 준 ink 로 판 위 글자색');
  await sleep(450);
  await writeFile(join(CAPS, 'light-settings-theme.png'), Buffer.from((await cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  const r = await evaluate(`${THEME_PROBE}\nthemeProbe(${JSON.stringify({ frame: null })})`);
  console.log(`      밝게 설정 줄: 글 ${r.texts}·아이콘 ${r.icons} 검사, 명암비 미달 ${r.low.length}, 어둡게 조각 ${r.dark.length}`);
  for (const x of [...r.low, ...r.dark].slice(0, 25)) THEME_FOUND.push(`settings-theme ${x.kind} ${x.sel} ${x.fg ? `${x.fg} on ` : ''}${x.bg}${x.ratio ? ` ${x.ratio}/${x.need}` : ` ${x.area}px²`}`);
  // 실패: 대표색 줄과 같은 자리(.ac-msg)에 글, 화면·눌림은 그대로
  await evaluate('window.__appThemeFail = "색 파일을 쓰지 못했습니다: 접근 거부"');
  await clickOn('.ac-theme-opt[data-theme-value="dark"]');
  await until('오류 글', 'document.querySelector(".ac-msg").textContent === "색 파일을 쓰지 못했습니다: 접근 거부"');
  ok(await attrOf() === 'light' && await pressedOf() === 'false,true', '실패하면 화면·눌림 그대로');
  ok(await evaluate(`document.querySelectorAll('.ac-msg').length === 1`), '오류 글 자리는 대표색 줄과 같은 하나');
  await evaluate('window.__appThemeFail = null');
  await clickOn('.ac-theme-opt[data-theme-value="dark"]');
  await until('어둡게 반영', `document.documentElement.getAttribute('data-theme') === null`);
  ok(await evaluate(`document.querySelector('.ac-msg').textContent === ''`) && await pressedOf() === 'true,false', '다시 누르면 글을 지우고 어둡게');
  ok(await evaluate(`document.documentElement.style.getPropertyValue('--acc-ink')`) === '', '어둡게면 --acc-ink 를 덮지 않는다(deep.css 값)');
  // 대표색을 바꾸면 밝게에서도 테마가 그대로다(색 답이 테마를 같이 싣는다)
  await clickOn('.ac-theme-opt[data-theme-value="light"]');
  await until('밝게 반영 2', `document.documentElement.getAttribute('data-theme') === 'light'`);
  await clickOn('.ac-sw[data-hex="#5ad15a"]');
  await until('고른 색 반영', 'document.documentElement.style.getPropertyValue("--acc-mid") === "#5ad15a"');
  ok(await attrOf() === 'light' && await pressedOf() === 'false,true', '색을 골라도 테마는 그대로');
  await esc(); await until('Esc 닫기', 'document.querySelector("#ask").hidden');
  // 바깥(런처·다른 창)에서 테마를 바꾼 흉내: 색 파일의 테마 줄이 바뀐 뒤 초점 때 Rust 가 app-colors-changed 를 보낸다
  await evaluate(`(async () => { window.__appTheme = 'dark'; window.__listeners['app-colors-changed']({ payload: await window.__TAURI__.core.invoke('app_colors') }); })()`);
  await until('바깥 변경 따라옴(어둡게)', `document.documentElement.getAttribute('data-theme') === null`);
  await openSettings();
  ok(await pressedOf() === 'true,false', '다시 연 설정 줄도 바깥에서 바뀐 값');
  await evaluate(`(async () => { window.__appTheme = 'light'; window.__listeners['app-colors-changed']({ payload: await window.__TAURI__.core.invoke('app_colors') }); })()`);
  await until('열려 있는 줄도 따라옴', `document.documentElement.getAttribute('data-theme') === 'light'`);
  ok(await pressedOf() === 'false,true', '열려 있는 줄의 눌림도 바깥 변경을 따라온다');
  await esc();
  const p = problems();
  ok(p.length === 0, p.join(' | '));
  themeVerdict();
}, { doc: { ...lightMain, appColors: APP_COLOR_PINK }, count: 4 })]);

// ---- 밝게 + 바꾼 대표색(R0662·R0660, 1회차 수정 C4·C5·C6·C7): 실제 길(app_colors 답에 theme·default·ink)로 본다 ----
// 기본 ink(주황 #804817)가 분홍 대표색 화면에 남으면 초점 선·테두리가 옛 색이다 — 켜 둔 화면 요소마다 계산된 색을 훑어 그 값이 남았는지 본다.
const INK_PINK = 'rgb(128, 46, 69)', INK_DEFAULT = 'rgb(128, 72, 23)';
const inkLeaks = (state) => evaluate(`(() => {
  const props = ['color', 'borderTopColor', 'borderRightColor', 'borderBottomColor', 'borderLeftColor', 'outlineColor', 'backgroundColor', 'fill', 'stroke', 'boxShadow', 'caretColor'];
  const bad = [];
  for (const el of document.querySelectorAll('body *')) {
    const r = el.getBoundingClientRect();
    if (!r.width || !r.height) continue;
    for (const pseudo of [null, '::before', '::after']) {
      const cs = getComputedStyle(el, pseudo);
      for (const prop of props) if (String(cs[prop]).includes(${JSON.stringify(INK_DEFAULT)})) bad.push(${JSON.stringify(state)} + ' ' + el.tagName.toLowerCase() + '.' + String(el.className?.baseVal ?? el.className).split(' ')[0] + (pseudo ?? '') + ' ' + prop);
    }
  }
  return bad;
})()`);
CASES.push(['T10 밝게+분홍 대표색(C4·C5): 실제 답(theme·default:false·ink)이 오면 찾기 입력·찾은 영역·탭 메뉴 초점·판 어디에도 기본 ink 가 남지 않고 초점 선은 Rust 가 준 ink', () => withBrowser(async () => {
  await sleep(500);
  await setTheme('light');
  await sleep(200);
  ok(await evaluate(`document.documentElement.style.getPropertyValue('--acc-ink')`) === '#802e45', '실제 답이 오면 --acc-ink 는 Rust 가 준 ink');
  const leaks = [];
  await evaluate('document.querySelector(".ProseMirror").focus()');
  await press({ key: 'k', code: 'KeyK', vk: 75, mods: 2 });
  await until('찾기 띠', '!document.querySelector("#find-bar").hidden');
  await commitText('안녕');
  await until('글 일치', 'document.querySelector("#find-count").textContent === "1 / 1개 일치"');
  await sleep(300);
  ok(await evaluate(`getComputedStyle(document.querySelector('#find-bar input')).outlineColor`) === INK_PINK, '찾기 입력 초점 선이 Rust 가 준 ink');
  ok(await evaluate(`getComputedStyle(document.querySelector('.region.find-current')).outlineColor`) === INK_PINK, '찾은 영역 윤곽이 Rust 가 준 ink');
  leaks.push(...await inkLeaks('찾기'));
  await esc();
  await evaluate('(() => { const t = document.querySelector("#tabs .tab"); t.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, clientX: 40, clientY: 20 })); })()');
  await until('탭 메뉴', '!document.querySelector("#ctx").hidden');
  await sleep(300);
  ok(await evaluate(`getComputedStyle(document.activeElement).outlineColor`) === INK_PINK, '탭 메뉴 초점 선이 Rust 가 준 ink');
  leaks.push(...await inkLeaks('탭 메뉴'));
  await esc();
  await clickOn('#background-settings');
  await until('배경 설정 열기', '!document.querySelector("#ask").hidden && !!document.querySelector(".app-color")');
  leaks.push(...await inkLeaks('배경 설정'));
  await esc();
  ok(leaks.length === 0, `기본 ink 가 남은 자리 ${leaks.length}곳: ${leaks.slice(0, 12).join(' | ')}`);
  const p = problems();
  ok(p.length === 0, p.join(' | '));
}, { doc: { ...lightMain, appColors: APP_COLOR_PINK }, count: 4 })]);

CASES.push(['T11 설정 테마 줄(C6): 실제 길(theme:"light" 답)로 밝게가 눌림 — 판을 연 뒤 바깥에서 바뀌어도 눌림이 따라온다', () => withBrowser(async () => {
  await sleep(500);
  await setTheme('light');
  await openSettings();
  ok(await pressedOf() === 'false,true', '밝게 답이 온 뒤 연 설정 줄은 밝게가 눌림');
  await setTheme('dark');
  await until('열린 줄 어둡게', `document.querySelector('.ac-theme-opt').getAttribute('aria-pressed') === 'true'`);
  ok(await pressedOf() === 'true,false', '열린 채 바깥에서 어둡게로 바뀌면 눌림이 따라온다');
  await setTheme('light');
  await until('열린 줄 밝게', `document.querySelectorAll('.ac-theme-opt')[1].getAttribute('aria-pressed') === 'true'`);
  ok(await pressedOf() === 'false,true', '열린 채 바깥에서 밝게로 바뀌면 눌림이 따라온다');
  await esc();
}, { doc: { ...lightMain, appColors: APP_COLOR_PINK }, count: 4 })]);

// 색 계열: 고른 항목의 바탕과 테두리(왼쪽 막대)는 어둡게에서 같은 뿌리 색이다 — 밝게도 한 계열이어야 한다(색상 각 차이 ≤ 20°).
const hueGap = (a, b) => evaluate(`(() => {
  ${PARSE_COLOR}
  const hue = (c) => { const [r, g, b] = parse(c).slice(0, 3).map((x) => x / 255); const mx = Math.max(r, g, b), mn = Math.min(r, g, b), d = mx - mn; if (d < 0.02) return null; const h = mx === r ? ((g - b) / d + 6) % 6 : mx === g ? (b - r) / d + 2 : (r - g) / d + 4; return h * 60; };
  const x = hue(${JSON.stringify(a)}), y = hue(${JSON.stringify(b)});
  if (x === null || y === null) return null;
  const g = Math.abs(x - y); return Math.min(g, 360 - g);
})()`);
CASES.push(['T12 내 선정기 고른 항목(C7): 밝게에서도 바탕과 왼쪽 막대가 한 색 계열(--primary-bg 는 deep.css 식 그대로) — 견본 여덟 색', () => withBrowser(async () => {
  await sleep(600);
  await openMysel();
  await until('목록', `document.querySelectorAll('#mysel-view .msel-item').length === 2`);
  await clickOn('#mysel-view .msel-item');
  await until('계산 결과', `!!document.querySelector('#mysel-view .msel-table')`);
  // 견본 여덟 색과 Rust ink_on_light 값(app_colors.rs 시험의 값 표)
  const INKS = ['#184380', '#804817', '#106053', '#4e2e80', '#54585f', '#802e45', '#796118', '#2d692d'];
  for (const [i, sw] of APP_SWATCHES.entries()) {
    await evaluate(`window.__appColors = { ...${JSON.stringify(APP_COLOR_PINK)}, b: ${JSON.stringify(sw.hex)}, ink: ${JSON.stringify(INKS[i])} }`);
    await setTheme('light');
    await sleep(100);
    const c = await evaluate(`(() => { const cs = getComputedStyle(document.querySelector('.msel-item.on')); return { bg: cs.backgroundColor, bar: cs.borderLeftColor, fg: cs.color }; })()`);
    const gap = await hueGap(c.bg, c.bar);
    ok(gap !== null && gap <= 20, `${sw.name}(${sw.hex}) 고른 항목 바탕 ${c.bg} 과 막대 ${c.bar} 의 색상 차이 ${gap === null ? '무채색' : gap.toFixed(1) + '°'}`);
    // 글자(ink)와 그 바탕의 명암비: 바탕은 판 가장 어두운 끝(#edeff3) 위 알파 합성 값으로 잰다(고른 항목은 판 위에 선다)
    const ratio = await evaluate(`(() => {
      const lum = (c) => { const [r, g, b] = c.map((x) => { x /= 255; return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
      ${PARSE_COLOR}
      const [br, bg, bb, ba] = parse(${JSON.stringify(c.bg)}); const plate = [0xed, 0xef, 0xf3];
      const back = [br, bg, bb].map((x, k) => x * ba + plate[k] * (1 - ba));
      const fg = parse(${JSON.stringify(c.fg)}).slice(0, 3);
      const [hi, lo] = [lum(back), lum(fg)].sort((x, y) => y - x);
      return (hi + 0.05) / (lo + 0.05);
    })()`);
    ok(ratio >= 4.5, `${sw.name} 고른 항목 글자 명암비 ${ratio.toFixed(2)} < 4.5`);
  }
  await setTheme('dark');
  await evaluate(`window.__appColors = ${JSON.stringify(APP_COLOR_PINK)}`);
}, { doc: regionsDoc, count: 6 })]);

// 표·시트 영역 CSS(regions/table.css·sheet.css)가 tokens.css 를 @import 로 늦게 다시 불러와 deep.css 의 :root 값을 덮던 것(원래 있던 결함, 1회차 검토 6절). 표·시트가 든 문서의 뿌리 값은 없는 문서와 같아야 한다.
// 영역이 든 문서의 길이 달라도 뿌리 값만 비교한다: 어둡게 기본색·어둡게 분홍(대표색이 --primary 를 따라가는가)·밝게 기본색.
const TOKEN_ROOT_NAMES = ['--primary', '--primary-bg', '--bg', '--card', '--input', '--text-faint', '--on-primary'];
const tableRegion = { section: 's', id: 'g1', kind: 'table', spec: { columns: [{ name: 'a', unit: null }], cells: [['1']] } };
const sheetRegion = { section: 's', id: 'sh1', kind: 'sheet', spec: { cells: { A1: '3', A2: '1' } } };
async function rootVarsAfter(regions, theme, colors) {
  let got;
  await withBrowser(async () => {
    await sleep(500);
    for (const [kind, id] of [['table', 'pad-table-style'], ['sheet', 'pad-sheet-style']]) {
      if (regions.some((r) => r.kind === kind)) await until(`${kind} CSS 가 불러와짐`, `[...document.styleSheets].some((s) => s.ownerNode?.id === ${JSON.stringify(id)})`);
    }
    await setTheme(theme);
    await sleep(500); // @import 한 tokens.css 까지 적용될 틈
    got = await evaluate(`Object.fromEntries(${JSON.stringify(TOKEN_ROOT_NAMES)}.map((n) => [n, getComputedStyle(document.documentElement).getPropertyValue(n).trim()]))`);
  }, { doc: { ...summary, regions: [mview('m1', 'a', 'a'), ...regions], appColors: colors }, count: 1 + regions.length });
  return got;
}
CASES.push(['T15 표·시트 영역이 든 문서도 뿌리 값 일곱이 없는 문서와 같다: 어둡게 기본·분홍 대표색(--primary 가 따라감)·밝게 --on-primary', async () => {
  const bad = [];
  for (const [label, theme, colors] of [['어둡게 기본', 'dark', APP_COLOR_DEFAULT], ['어둡게 분홍', 'dark', APP_COLOR_PINK], ['밝게 기본', 'light', { ...APP_COLOR_DEFAULT, theme: 'light' }], ['밝게 분홍', 'light', { ...APP_COLOR_PINK, theme: 'light' }]]) {
    const base = await rootVarsAfter([], theme, colors);
    for (const [kind, regions] of [['표', [tableRegion]], ['시트', [sheetRegion]]]) {
      const v = await rootVarsAfter(regions, theme, colors);
      for (const n of TOKEN_ROOT_NAMES) if (v[n] !== base[n]) bad.push(`${label}·${kind} 있는 문서 ${n}: ${v[n]} (없는 문서 ${base[n]})`);
    }
    if (theme === 'dark' && label === '어둡게 분홍') ok(base['--primary'] === '#ff5c8a', `어둡게 분홍 --primary 가 대표색을 따르지 않음(없는 문서): ${base['--primary']}`);
  }
  ok(bad.length === 0, `뿌리 값이 다른 것 ${bad.length}건:\n      ${bad.join('\n      ')}`);
}]);

// 3D 장면(scene/md-scene.js)의 색 캐시: 대표색은 문서 뿌리에 직접 붙는 변수라 data-theme 속성이 안 바뀌어도 바뀐다 — 색을 반영하는 한 곳(appcolor.js apply)이 캐시를 같이 비워야 한다(원래 있던 결함, 1회차 검토).
CASES.push(['T13 md-scene 색 캐시: 대표색을 바꾸면(apply) 같은 장면이 새 색을 읽는다(테마 속성이 안 바뀌어도)', () => withBrowser(async () => {
  await sleep(400);
  const read = (name) => evaluate(`document.querySelector('md-scene')._color(${JSON.stringify(name)}).getHexString()`);
  await evaluate(`(async () => { await import('/scene/md-scene.js'); const el = document.createElement('md-scene'); document.body.append(el); await el.updateComplete; })()`);
  ok(await read('primary') === 'ff8f2e', '기본색(주황)을 읽는다');
  await evaluate(`window.padAppColor.apply(${JSON.stringify(APP_COLOR_PINK)})`);
  ok(await read('primary') === 'ff5c8a', '분홍 대표색으로 바꾸면 같은 장면이 새 색을 읽는다(옛 색이 캐시에 남지 않는다)');
  await evaluate(`window.padAppColor.apply(${JSON.stringify(APP_COLOR_DEFAULT)})`);
  ok(await read('primary') === 'ff8f2e', '기본값으로 돌리면 다시 주황');
  await evaluate(`document.querySelector('md-scene').remove()`);
}, { doc: { ...summary, appColors: APP_COLOR_DEFAULT }, count: 2, webgl: true })]);

// ---- 시작 번쩍임(1회차 W4): 밝게를 고른 사용자가 켤 때 어두운 틀이 먼저 그려지지 않는다 ----
// pad-plugin 이 창을 띄우기 전에 색 파일을 읽어 밝게면 싣는 글(brand.rs EARLY_THEME_LIGHT)을 그대로 뽑아 문서가 그려지기 전에 돌린다. Rust 쪽 글 만들기(밝게·어둡게·없음·모르는 값)는 brand.rs 시험이 본다.
const EARLY_THEME = (await readFile(join(HERE, '..', '..', 'pad-plugin', 'src', 'brand.rs'), 'utf8')).match(/const EARLY_THEME_LIGHT: &str = r#"(.*?)"#;/s)?.[1] ?? null;
// <html> 이 생기는 첫 순간의 속성값을 적어 두는 탐침(위 글의 감시자 다음에 등록돼 그 뒤에 돈다)
const FIRST_HTML_PROBE = `(() => { const o = new MutationObserver(() => { if (document.documentElement) { window.__seenAtHtml = document.documentElement.getAttribute('data-theme'); o.disconnect(); } }); o.observe(document, { childList: true }); })();`;
CASES.push(['T14 시작 번쩍임(W4): 밝게를 골랐으면 app_colors 답이 오기 전부터 밝게(<html> 이 생기는 첫 순간) — 답이 어둡게면 덮고, 하위 프레임엔 안 붙는다', async () => {
  ok(typeof EARLY_THEME === 'string' && EARLY_THEME.length > 20, 'brand.rs 에서 시작 스크립트 상수를 못 찾음');
  const lightDoc = { ...lightMain, appColors: APP_COLOR_DEFAULT, appTheme: 'light', holdAppColors: true };
  // 글이 없으면(고치기 전 길): 답이 올 때까지 속성이 없다 = 어둡게로 먼저 그려진다
  await withBrowser(async () => {
    await sleep(600);
    ok(await attrOf() === null, '글이 없으면 답이 오기 전에는 속성이 없다(번쩍임의 원인)');
    await evaluate('window.__openAppColors()');
    await until('답 반영', `document.documentElement.getAttribute('data-theme') === 'light'`);
  }, { doc: lightDoc, count: 4 });
  // 글이 있으면: 답이 안 왔는데도 이미 밝게, <html> 이 생기는 첫 순간부터
  await withBrowser(async () => {
    await sleep(600);
    ok(await attrOf() === 'light', '답이 오기 전에 이미 밝게');
    ok(await evaluate('window.__seenAtHtml') === 'light', '<html> 이 생긴 첫 순간에 이미 붙어 있다');
    ok(await evaluate(`getComputedStyle(document.documentElement).colorScheme === 'light'`), '밝게 값 표가 적용(color-scheme light)');
    // 하위 프레임에는 안 붙는다(윈도 WebView2 는 하위 프레임에도 이 스크립트를 돌린다)
    ok(await evaluate(`new Promise((done) => { const f = document.createElement('iframe'); f.src = '/tokens.css'; f.onload = () => { const a = f.contentDocument.documentElement.getAttribute('data-theme'); f.remove(); done(a === null); }; document.body.append(f); })`), '하위 프레임(nodeflow iframe 같은)에는 테마를 안 붙인다');
    // 뒤이어 오는 답이 그대로 덮는다: 어둡게 답이면 속성을 뗀다
    await evaluate(`window.__appTheme = 'dark'; window.__openAppColors()`);
    await until('어둡게 답이 덮음', `document.documentElement.getAttribute('data-theme') === null`);
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  }, { doc: lightDoc, count: 4, early: `${EARLY_THEME}\n${FIRST_HTML_PROBE}` });
}]);

CASES.push(['T9 브라우저만(Tauri 명령 없음)이면 테마도 조용히 어둡게·기본색: 속성 없음·테마 줄 없음·app_theme_set 호출 없음', () => withBrowser(async () => {
  await sleep(500);
  ok(await attrOf() === null && await evaluate(`getComputedStyle(document.documentElement).colorScheme === 'dark'`), '속성 없음·color-scheme dark');
  await clickOn('#background-settings'); await until('배경 설정 열기', '!document.querySelector("#ask").hidden && !!document.querySelector(".bg-settings")');
  ok(await evaluate(`!document.querySelector('.ac-theme, .ac-theme-opt, .app-color')`), '테마·대표색 줄 없음');
  ok((await themeCalls()).length === 0 && (await calls()).every((c) => c.cmd !== 'app_theme_set'), 'app_theme_set 을 부르지 않는다');
  await esc();
  ok(await attrOf() === null, '그대로 어둡게');
}, { doc: summary })]);

// 앱 사이 링크(R0726 연동 1단계): ErgoDesigner 탭 안(`window.__ergo` 있음)에서만 영역 머리줄 [링크 복사] 가 생기고, 링크로 열린 영역은 굴려서 밝힌다.
const ERGO_EARLY = (linkOf) => `window.__ergoCalls = []; window.__clip = null;
  window.__ergo = { id: 'tab-pad', report() {}, max() {}, invoke: async (cmd, args) => { window.__ergoCalls.push({ cmd, args }); ${linkOf} } };
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (t) => { window.__clip = t; } } });`;
const linkDoc = { ...summary, path: '/sync/pad/축/a.odpad', openRegion: 't1' };
CASES.push(['ERGO-1 링크 도착과 복사: 링크로 열리면 그 영역이 밝아지고, [링크 복사] 가 껍데기 명령으로 만든 글을 이름표·날짜와 함께 클립보드에 넣는다', () => withBrowser(async () => {
  await until('영역 밝히기', `document.querySelector('#regions [data-region-id="t1"]')?.classList.contains('ergo-flash')`);
  ok(await evaluate(`!document.querySelector('#regions [data-region-id="m1"]').classList.contains('ergo-flash')`), '다른 영역은 밝히지 않음');
  ok(await evaluate(`!document.body.textContent.includes('이미 열려 있는 문서')`), '링크 도착은 "이미 열려 있음" 알림을 내지 않음');
  ok(await evaluate(`document.querySelectorAll('#regions .tools button.link').length === 2`), '영역마다 [링크 복사] 단추');
  await clickOn('#regions [data-region-id="m1"] .tools button.link');
  await until('복사', `window.__clip !== null`);
  const text = await evaluate('window.__clip');
  ok(/^\[[^\]]+\]\(ergo:\/\/pad\/%EC%B6%95\/a\.odpad#m1 "패드 \d{4}-\d{2}-\d{2}"\)$/.test(text), `복사한 글: ${text}`);
  const call = await evaluate(`window.__ergoCalls.filter((c) => c.cmd === 'ergo_link_of' && c.args.region === 'm1').at(-1)`);
  ok(call?.args.path === '/sync/pad/축/a.odpad', `껍데기에 준 인자: ${JSON.stringify(call)}`);
  ok(problems().length === 0, problems().join(' | '));
}, { doc: linkDoc, count: 2, early: ERGO_EARLY("if (cmd === 'ergo_link_of') return 'ergo://pad/%EC%B6%95/a.odpad#' + args.region; return null;") })]);
CASES.push(['ERGO-2 패드 폴더를 안 정했으면 [링크 복사] 가 꺼지고 이유가 단추 설명에 나온다', () => withBrowser(async () => {
  await until('단추 끄기', `[...document.querySelectorAll('#regions .tools button.link')].length === 2 && [...document.querySelectorAll('#regions .tools button.link')].every((b) => b.disabled)`);
  ok(await evaluate(`document.querySelector('#regions .tools button.link').title === '패드 폴더 설정 뒤에 쓸 수 있어요'`), '이유 글');
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, path: '/sync/pad/a.odpad' }, count: 2, early: ERGO_EARLY("throw '패드 폴더 설정 뒤에 쓸 수 있어요';") })]);
CASES.push(['ERGO-3 단독판(껍데기 밖)에는 [링크 복사] 단추가 없다', () => withBrowser(async () => {
  ok(await evaluate(`document.querySelectorAll('#regions .tools button.link').length === 0 && document.querySelectorAll('#regions .tools button').length > 0`), '영역 단추는 있고 링크 단추만 없음');
  ok(problems().length === 0, problems().join(' | '));
}, { count: 2 })]);
CASES.push(['ERGO-4 글 영역의 ergo:// 링크: 탭 안에서는 눌러 ergo_open 을 부른다', () => withBrowser(async () => {
  await until('링크 그리기', `!!document.querySelector('#regions [data-region-id="t1"] a[href^="ergo://"]')`);
  await clickOn('#regions [data-region-id="t1"] a[href^="ergo://"]');
  await until('건너가기 요청', `window.__ergoCalls.some((c) => c.cmd === 'ergo_open')`);
  ok(await evaluate(`window.__ergoCalls.find((c) => c.cmd === 'ergo_open').args.uri === 'ergo://note/a.md#h'`), '링크 글자 그대로 껍데기에 줌');
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, regions: [mview('m1', 'a', 'a'), tview('t1', { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: '축 노트', marks: [{ type: 'link', attrs: { href: 'ergo://note/a.md#h', title: null } }] }] }] })] },
  count: 2, early: ERGO_EARLY("return null;") })]);
CASES.push(['ERGO-5 단독판의 글 영역: ergo:// 링크는 글자(링크 요소 없음)로 보이고 저장값은 그대로다', () => withBrowser(async () => {
  await until('글 그리기', `document.querySelector('#regions [data-region-id="t1"]')?.textContent.includes('축 노트')`);
  ok(await evaluate(`document.querySelectorAll('#regions [data-region-id="t1"] a').length === 0`), '링크 요소 없음');
  ok(problems().length === 0, problems().join(' | '));
}, { doc: { ...summary, regions: [mview('m1', 'a', 'a'), tview('t1', { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: '축 노트', marks: [{ type: 'link', attrs: { href: 'ergo://note/a.md#h', title: null } }] }] }] })] }, count: 2 })]);

CASES.push(['ERGO-6 [허브 할 일 만들기]: 탭 안에서만 단추가 있고, 제목 입력 창이 두 테마로 보이며, Enter 로 만들면 ergo_task_new 가 이 영역 링크와 함께 불린다(밝게는 명암비 검사)', () => withBrowser(async () => {
  await sleep(500);
  await sizeTo(800);
  ok(await evaluate(`document.querySelectorAll('#regions .tools button.hubtask').length === 2`), '영역마다 [허브 할 일 만들기] 단추');
  await clickOn('#regions [data-region-id="m1"] .tools button.hubtask');
  await until('제목 입력 창', `!document.querySelector('#ask').hidden && !!document.querySelector('#ask .hubtask-box input')`);
  ok(await evaluate(`document.activeElement === document.querySelector('#ask .hubtask-box input')`), '입력 칸에 초점');
  await themeShot('hubtask-dialog');
  await press({ key: 'Enter', code: 'Enter', vk: 13 });
  await until('할 일 만들기 요청', `window.__ergoCalls.some((c) => c.cmd === 'ergo_task_new')`);
  const call = await evaluate(`window.__ergoCalls.find((c) => c.cmd === 'ergo_task_new')`);
  ok(call.args.title.length > 0 && call.args.links.length === 1 && call.args.links[0].uri === 'ergo://pad/%EC%B6%95/a.odpad#m1', `껍데기에 준 인자: ${JSON.stringify(call)}`);
  await until('질문 상자 닫힘', `document.querySelector('#ask').hidden`);
  ok(problems().length === 0, problems().join(' | '));
  themeVerdict();
}, { doc: { ...linkDoc, appColors: APP_COLOR_PINK }, count: 2, early: ERGO_EARLY("if (cmd === 'ergo_link_of') return 'ergo://pad/%EC%B6%95/a.odpad#' + args.region; if (cmd === 'ergo_task_new') return 't1'; return null;") })]);

// MT1: 설계북 카드(작업대 책 창 .wb-generic)의 항목 표 — 글 항목(메커니즘북 기구 목록·설명 같은 긴 value_text)이 칸 안에서 줄을 바꾸고, 가로로 넘치지 않고, 이름 열이 글자 기준 폭을 지킨다.
// 지어낸 항목만: 한글 200자 이상 한 덩어리·띄어쓰기 없는 긴 영문/숫자·짧은 이름/긴 이름·숫자 값 줄(모양이 그대로여야 하는 쪽). MT_SHOTS=<폴더> 면 960·1366 × 어둡게·밝게로 찍는다(MT_TAG 로 파일 앞 이름).
const MT_ITEMS = [
  { key: 'm1', name: '링크', status: 'info', value_state: 'finite', value_text: '네마디링크기구입력회전을출력요동으로바꾸는평면기구의설명이띄어쓰기없이한덩어리로아주길게이어지는경우를지어낸글'.repeat(3) },
  { key: 'm2', name: '캠 종동절 왕복 운동 변환 기구의 이름이 아주 긴 항목', status: 'info', value_state: 'finite', value_text: 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789'.repeat(4) },
  { key: 'm3', name: '기어', status: 'info', value_state: 'finite', value_text: '1234567890'.repeat(30) },
  { key: 'm4', name: '벨트', status: 'info', value_state: 'finite', value_text: '짧은 글' },
  { key: 'life', name: '수명', status: 'pass', value_state: 'finite', value_text: '12000', unit: 'h', comparison: 'ge', allowed_text: '10000' },
];
const MT_DRAW = `(() => {
  document.querySelectorAll('.mt-host').forEach((n) => n.remove());
  const host = document.createElement('div');
  host.className = 'mt-host wb-panel';
  host.style.cssText = 'position:fixed;inset:0;z-index:99999;background:var(--bg);overflow:auto';
  const card = document.createElement('div');
  card.className = 'wb-card';
  const box = document.createElement('div');
  box.className = 'wb-generic';
  box.append(window.padSelView.drawTable(document, { items: ${JSON.stringify(MT_ITEMS)} }, 'complete', null));
  card.append(box);
  host.append(card);
  document.body.append(host);
  return true;
})()`;
const MT_FIT = `(() => {
  const card = document.querySelector('.mt-host .wb-card'), table = card.querySelector('.sel-table');
  const cr = card.getBoundingClientRect(), tr = table.getBoundingClientRect();
  const names = [...table.querySelectorAll('td.sel-name')].map((c) => c.getBoundingClientRect().width);
  let cellOver = 0;
  for (const c of table.querySelectorAll('td')) if (c.scrollWidth > c.clientWidth + 1) cellOver += 1;
  const life = table.querySelector('tr.sel-item.s-pass');
  const lifeVal = life.querySelector('.sel-value');
  return { cardScroll: card.scrollWidth - card.clientWidth, tableOver: Math.round(tr.right - cr.right), tableScroll: table.scrollWidth - table.clientWidth, cellOver, minName: Math.round(Math.min(...names)), lifeH: Math.round(life.getBoundingClientRect().height), lifeOneLine: (() => { const r = document.createRange(); r.selectNodeContents(lifeVal); return r.getClientRects().length === 1; })() };
})()`;
CASES.push(['MT1 설계북 카드 항목 표: 긴 글(한글 한 덩어리·긴 영문/숫자)이 칸 안에서 줄을 바꾸고 가로 넘침 0·이름 열 폭 확보·숫자 값 줄은 한 줄(960·1366 × 어둡게·밝게)', () => withBrowser(async () => {
  await until('앱', '!!window.padSelView');
  await evaluate(MT_DRAW);
  const dir = process.env.MT_SHOTS;
  if (dir) await mkdir(dir, { recursive: true });
  const bad = [];
  for (const theme of ['dark', 'light']) {
    await setTheme(theme);
    for (const width of [960, 1366]) {
      await cdp('Emulation.setDeviceMetricsOverride', { width, height: 900, deviceScaleFactor: 1, mobile: false });
      await sleep(400);
      const m = await evaluate(MT_FIT);
      if (dir) await writeFile(join(dir, `${process.env.MT_TAG || 'after'}-${theme}-${width}.png`), Buffer.from((await cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
      console.log('      MT1', theme, width, JSON.stringify(m));
      if (!(m.cardScroll <= 0 && m.tableOver <= 0 && m.tableScroll <= 0 && m.cellOver === 0)) bad.push(`${theme} ${width}: 가로 넘침`);
      if (!(m.minName >= 90)) bad.push(`${theme} ${width}: 이름 열 ${m.minName}px < 90`);
      if (!m.lifeOneLine || m.lifeH > 44) bad.push(`${theme} ${width}: 숫자 값 줄이 한 줄이 아님 ${m.lifeH}px`);
    }
  }
  await setTheme('dark');
  ok(bad.length === 0, bad.join(' | '));
}, { doc: { ...summary, appColors: APP_COLOR_PINK }, count: 2 })]);


// 찾기 탭에서 건너온 검색어(R0745): 영역 가운데로 굴리고, 그려진 글의 낱말을 모두 칠하고(CSS Custom Highlight), 편집·Esc 에 거둔다.
const longPara = (i) => para(`${i}번째 문단 — 베어링 하중과 수명 계산 메모. 이 줄은 스크롤 길이를 만들려는 지어낸 글이다.`);
const findDoc = (extra = {}) => ({ ...summary, regions: Array.from({ length: 40 }, (_, i) => tview(`t${i + 1}`, { type: 'doc', content: [
  ...Array.from({ length: 6 }, (_, k) => longPara(i * 10 + k)),
  ...(i === 4 || i === 29 ? [para('비틀림강성 검토: 비틀림강성이 부족하면 SHAFT 공진이 난다.')] : []),
  ...Array.from({ length: 6 }, (_, k) => longPara(i * 10 + 6 + k))] })), ...extra });
const centerProbe = `(() => {
  const now = CSS.highlights.get('ergo-find-now');
  const r = now && [...now][0];
  const box = document.getElementById('regions').getBoundingClientRect();
  if (!r) return null;
  const q = r.getBoundingClientRect();
  return { all: (CSS.highlights.get('ergo-find') ? [...CSS.highlights.get('ergo-find')].length : 0), y: (q.top + q.height / 2 - box.top) / box.height, text: r.toString() };
})()`;
for (const theme of ['dark', 'light']) CASES.push([`PADFIND-1 ${theme}: 찾기 탭 검색어로 열면 깊은 영역의 일치가 가운데(±15%)에 오고 모든 일치가 칠해진다`, () => withBrowser(async () => {
  await until('검색어 칠', `!!CSS.highlights.get('ergo-find-now')`);
  await sleep(300);
  await setTheme(theme);
  const m = await evaluate(centerProbe);
  ok(m && m.text === '비틀림강성' && m.all >= 3, `칠: ${JSON.stringify(m)}`); // t5·t30 의 일치 셋(두 번째 줄에 둘)
  ok(Math.abs(m.y - 0.5) <= 0.15, `가운데에서 벗어남: ${m.y}`);
  ok(await evaluate(`document.querySelector('#regions [data-region-id="t30"]').getBoundingClientRect().height > 0`), '일치가 든 영역(t30)이 열림');
  const inRegion = await evaluate(`(() => { const r = [...CSS.highlights.get('ergo-find-now')][0]; return !!r.startContainer.parentElement.closest('[data-region-id="t30"]'); })()`);
  ok(inRegion, '지금 일치는 링크가 가리키는 영역(t30)의 것');
  await mkdir(CAPS, { recursive: true });
  await writeFile(join(CAPS, `${theme}-padfind.png`), Buffer.from((await cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  await press({ key: 'Escape', code: 'Escape', vk: 27 });
  await until('Esc 로 거둠', `!CSS.highlights.get('ergo-find-now')`);
  ok(problems().length === 0, problems().join(' | '));
}, { doc: findDoc({ openRegion: 't30', openFind: '비틀림강성 shaft', appColors: APP_COLOR_DEFAULT }), count: 40 })]);
CASES.push(['PADFIND-2 일치 없는 검색어·빈 영역: 오류나 알림 없이 영역만 열린다(뜻만 맞은 줄은 검색어를 안 넘긴다)', () => withBrowser(async () => {
  await until('영역 밝히기', `document.querySelector('#regions [data-region-id="t30"]')?.classList.contains('ergo-flash')`);
  await sleep(400);
  ok(await evaluate(`!CSS.highlights.get('ergo-find')?.size`), '칠할 것이 없음');
  ok(await evaluate(`!document.querySelector('#toast, .toast, #status.warn, #status.err')?.textContent?.trim()`), '알림 없음');
  ok(problems().length === 0, problems().join(' | '));
}, { doc: findDoc({ openRegion: 't30', openFind: '없는낱말zzz' }), count: 40 })]);
CASES.push(['PADFIND-3 글을 고치면 칠이 거둬진다', () => withBrowser(async () => {
  await until('검색어 칠', `!!CSS.highlights.get('ergo-find-now')`);
  await sleep(300);
  await evaluate(`document.querySelector('#regions [data-region-id="t30"] .ProseMirror')?.focus()`);
  await press({ key: 'x', code: 'KeyX', vk: 88, text: 'x' });
  await until('편집에 거둠', `!CSS.highlights.get('ergo-find-now')`);
  ok(problems().length === 0, problems().join(' | '));
}, { doc: findDoc({ openRegion: 't30', openFind: '비틀림강성' }), count: 40 })]);

// 뜻 찾기(R0747): 문서 찾기 띠에 '뜻' 줄이 붙고, 글자 일치를 다 돈 뒤 다음(Enter)이 뜻이 맞은 영역(t20·t35)으로 이어진다. 껍데기 명령(ergo_sense_doc)은 가짜다.
const SENSE_EARLY = (mode) => ERGO_EARLY(`if (cmd === 'ergo_sense_doc') { ${mode === 'off' ? "return { status: 'off', message: '모델 없음', hits: [] };" : mode === 'throw' ? "throw 'x';" : "return { status: 'ok', hits: [{ anchor: 't20', line: null, cos: 0.6, snippet: '20번 영역 — 뜻만 가깝다' }, { anchor: 't35', line: null, cos: 0.5, snippet: '35번 영역 — 뜻만 가깝다' }] };"} } return null;`);
const senseOpen = async () => {
  await evaluate(`document.getElementById('find-open').click()`);
  await until('찾기 열림', `!document.querySelector('#find-bar').hidden && document.activeElement.id === 'find-query'`);
  await evaluate(`(() => { const q = document.getElementById('find-query'); q.value = '비틀림강성'; q.dispatchEvent(new Event('input', { bubbles: true })); })()`);
};
const senseProbe = `(() => { const r = document.querySelector('.region.find-sense-current'); if (!r) return null; const b = r.getBoundingClientRect(), box = document.getElementById('regions').getBoundingClientRect(); return { id: r.dataset.regionId, y: (b.top + b.height / 2 - box.top) / box.height, count: document.getElementById('find-sense-count').textContent }; })()`;
for (const theme of ['dark', 'light']) CASES.push([`PADSENSE-1 ${theme}: 글자 일치를 다 돈 뒤 다음이 뜻 영역으로 이어지고(점선 강조·가운데) 뜻 끝에서 글자 일치로 돌아온다`, () => withBrowser(async () => {
  await setTheme(theme);
  await cdp('Emulation.setDeviceMetricsOverride', { width: 1200, height: 1100, deviceScaleFactor: 1, mobile: false }); // 영역(약 500px)이 찾기 띠를 뺀 칸에 들어오게
  await sleep(300);
  await senseOpen();
  await until('뜻 줄', `!document.getElementById('find-sense').hidden && /2곳/.test(document.getElementById('find-sense-count').textContent)`);
  ok(await evaluate(`window.__ergoCalls.filter((c) => c.cmd === 'ergo_sense_doc').length === 1 && window.__ergoCalls.find((c) => c.cmd === 'ergo_sense_doc').args.units.length === 40`), '모델에 한 번, 영역 40토막을 보냄');
  ok(await evaluate(`/\\d \\/ 4개 일치/.test(document.getElementById('find-count').textContent) && !document.querySelector('.region.find-sense-current')`), '글자 일치(4곳)가 먼저, 뜻 칠 없음');
  await clickOn('#find-next'); await clickOn('#find-next'); await clickOn('#find-next'); // 글자 4번째
  ok(await evaluate(`document.getElementById('find-count').textContent.startsWith('4 / 4')`), '마지막 글자 일치');
  await clickOn('#find-next'); // → 뜻 1
  await sleep(500);
  const a = await evaluate(senseProbe);
  ok(a && a.id === 't20' && a.count === '1 / 2곳', `첫 뜻 영역: ${JSON.stringify(a)}`);
  ok(Math.abs(a.y - 0.5) <= 0.15, `가운데에서 벗어남: ${a.y}`);
  ok(await evaluate(`!CSS.highlights.get('ergo-find')?.size && (() => { const c = getComputedStyle(document.querySelector('.region.find-sense-current')); const o = getComputedStyle([...document.querySelectorAll('.region')].find((x) => !x.classList.contains('find-sense-current'))); return c.boxShadow !== 'none' && c.backgroundColor === o.backgroundColor && c.outlineStyle === 'none'; })()`), '글자 칠은 거두고 뜻 영역은 칠 없이 왼쪽 가장자리 줄 하나');
  ok(await evaluate(`document.getElementById('find-one').disabled && document.getElementById('find-kind').textContent === '뜻' && document.getElementById('find-sense').getAttribute('role') === 'status' && document.getElementById('find-next').getAttribute('aria-label') !== document.getElementById('find-sense-next').getAttribute('aria-label')`), '뜻 영역을 보는 동안 바꾸기 꺼짐·표시 뜻·접근성 이름이 다름');
  await mkdir(CAPS, { recursive: true });
  await writeFile(join(CAPS, `${theme}-padsense.png`), Buffer.from((await cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  await evaluate(`document.getElementById('find-query').focus()`);
  await press({ key: 'Enter', code: 'Enter', vk: 13 }); await sleep(400); // → 뜻 2
  ok((await evaluate(senseProbe))?.id === 't35', 'Enter 로 다음 뜻 영역(t35)');
  await press({ key: 'Enter', code: 'Enter', vk: 13, mods: 8 }); await sleep(400); // Shift+Enter → 뜻 1
  ok((await evaluate(senseProbe))?.id === 't20', 'Shift+Enter 로 이전 뜻 영역');
  await press({ key: 'Enter', code: 'Enter', vk: 13 }); await press({ key: 'Enter', code: 'Enter', vk: 13 }); await sleep(400); // 뜻 2 → 끝 넘김
  ok(await evaluate(`!document.querySelector('.region.find-sense-current') && document.getElementById('find-count').textContent.startsWith('1 / 4')`), '뜻 끝에서 Enter 면 글자 일치 처음으로');
  ok(await evaluate(`!document.getElementById('find-one').disabled && document.getElementById('find-kind').textContent === '글자'`), '글자 일치로 돌아오면 바꾸기 켜짐·표시 글자');
  await press({ key: 'Escape', code: 'Escape', vk: 27 });
  await until('띠 닫힘', `document.querySelector('#find-bar').hidden`);
  ok(await evaluate(`!document.querySelector('.region.find-sense-current') && document.getElementById('find-sense').hidden`), 'Esc 로 칠·뜻 줄 거둠');
  ok(problems().length === 0, problems().join(' | '));
}, { doc: findDoc({ appColors: APP_COLOR_DEFAULT }), count: 40, early: SENSE_EARLY('ok') })]);
for (const mode of ['off', 'throw', 'standalone']) CASES.push([`PADSENSE-2 ${mode}: 뜻 찾기를 못 쓰면 뜻 줄이 없고 글자 찾기는 그대로(알림·오류 없음)`, () => withBrowser(async () => {
  await senseOpen();
  await sleep(700);
  ok(await evaluate(`document.getElementById('find-sense').hidden && /\\d \\/ 4개 일치/.test(document.getElementById('find-count').textContent)`), '뜻 줄 없음·글자 4곳');
  await clickOn('#find-next'); await clickOn('#find-next'); await clickOn('#find-next'); await clickOn('#find-next');
  ok(await evaluate(`document.getElementById('find-count').textContent.startsWith('1 / 4') && !document.querySelector('.region.find-sense-current')`), '글자 4곳을 돌고 처음으로(뜻 칠 없음)');
  ok(await evaluate(`!document.querySelector('#toast, .toast, #status.warn, #status.err')?.textContent?.trim()`), '알림 없음');
  ok(problems().length === 0, problems().join(' | '));
}, { doc: findDoc(), count: 40, ...(mode === 'standalone' ? {} : { early: SENSE_EARLY(mode) }) })]);

let failed = 0, ran = 0;
try {
  const [part, parts] = (process.env.SMOKE_SHARD ?? '1/1').split('/').map(Number); // SMOKE_SHARD=2/4: 넷으로 나눈 둘째 조각 — 조각끼리 동시에 돌린다
  for (const [name, run] of CASES.filter((_, i) => i % parts === part - 1)) {
    if (process.env.SMOKE_ONLY && !name.startsWith(process.env.SMOKE_ONLY)) continue;
    ran += 1;
    try {
      await run();
      console.log(`통과  ${name}`);
    } catch (e) {
      failed += 1;
      console.log(`실패  ${name}\n      ${e.message}`);
    }
  }
} finally {
  server.close();
  if (OWN_SCRATCH) await rm(SCRATCH, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }).catch((e) => console.warn('임시 폴더 못 지움', SCRATCH, e.message));
}
const code = failed || !ran ? 1 : 0; // 필터가 아무것도 안 고르면 실패
console.log(`\n${ran - failed}/${ran} 통과, 종료코드 ${code}`);
process.exit(code);
