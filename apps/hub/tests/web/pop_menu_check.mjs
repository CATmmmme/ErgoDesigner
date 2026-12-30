// 뜨는 메뉴(web/js/pop_menu.js) 화면 시험 — 헤드리스 크롬 + 가짜 Tauri. 다섯 도구가 같은 부품을 쓰므로 여기서는 부품이 맡은 것만 본다:
// ① 띄워도 본문이 안 밀림·단추 아래·창 안(넓은 창, 900×600, 글자 160%) ② 분할한 좁은 칸에서도 읽을 수 있는 폭 ③ 고정은 다시 켜도 남고 안 고정은 안 남음
// ④ 가려진 탭의 창은 Esc·바깥 누르기를 받지 않음 ⑤ 밝게 캡처
// 사용: node tests/web/pop_menu_check.mjs <크롬 경로> <캡처 폴더>
import { launch } from "./harness.mjs";

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/pop_menu_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const T = await launch(chrome, outDir, { mocks: [] });
const { A, check, sleep } = T;
const { ev, shot, size, click } = A;
const act = (name, arg) => ev(`import('/js/api.js').then((m) => m.act(${JSON.stringify(name)}, ${JSON.stringify(arg)})).then(() => 1)`);
const TOOLS = [["바로가기", ".t-shortcuts"], ["BOM 비교", ".t-bom-compare"], ["BOM 검사", ".t-bom-check"], ["도면 수정", ".t-dwg-edit"], ["할 일 관리", ".t-todo"]];
const esc = async () => { for (const type of ["keyDown", "keyUp"]) await A.send("Input.dispatchKeyEvent", { type, key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 }); await sleep(150); };
/** 탭 고르기 — 좁은 칸에서는 탭 줄이 굴러가 있으므로 먼저 보이게 굴린다 */
const tab = async (name) => { const p = await ev(`(() => { const t = [...document.querySelectorAll(".pane .tab .tx")].find((x) => x.textContent.trim() === ${JSON.stringify(name)}); t.scrollIntoView({ inline: "center", block: "nearest" }); const r = t.getBoundingClientRect(); return [r.left + Math.min(r.width / 2, 12), r.top + r.height / 2]; })()`); await A.clickAt(p[0], p[1]); };
const on = (R) => A.visible(`${R} .pop`);
const show = async (R) => { if (!(await on(R))) await click(`${R} .pop-btn`); await sleep(200); };
const hide = async (R) => { if (await on(R)) await click(`${R} .pop-x`); await sleep(120); };
/** 창·단추·본문(창과 단추 줄을 뺀 첫 덩이)의 자리 */
const geo = (R) => ev(`(() => { const q = document.querySelector('${R}'), p = q.querySelector('.pop'), b = q.querySelector('.pop-btn').getBoundingClientRect(), r = p.getBoundingClientRect(), last = [...q.children].filter((k) => k !== p && k.getBoundingClientRect().height > 0).pop().getBoundingClientRect();
  return { l: r.left, r: r.right, t: r.top, b: r.bottom, w: r.width, under: b.bottom, body: [last.left, last.top, last.width, last.height].map(Math.round).join(), iw: innerWidth, ih: innerHeight, over: p.scrollWidth - p.clientWidth }; })()`);
const inside = (g) => g.l >= 0 && g.r <= g.iw && g.b <= g.ih && g.t >= g.under && g.over <= 1;

try {
  await size(1360, 860, 1);
  await T.open("?persist");

  // ① 넓은 창 · 900×600 · 글자 160%
  for (const [name, R] of TOOLS) {
    if (name !== "바로가기") await T.openTool(name);
    await hide(R);
    const before = (await geo(R)).body;
    await show(R);
    const g = await geo(R);
    check(`${name}: 띄워도 본문이 안 밀림 · 단추 아래 · 창 안`, g.body === before && inside(g), JSON.stringify([before, g]));
    await size(900, 600, 1); await sleep(300);
    check(`${name}: 900×600 창 안`, inside(await geo(R)), JSON.stringify(await geo(R)));
    await size(1360, 860, 1); await sleep(200);
    await hide(R);
  }
  await T.fontScale(160);
  for (const [name, R] of TOOLS) {
    await tab(name); await sleep(250);
    await size(900, 600, 1); await sleep(250); await show(R);
    check(`${name}: 글자 160% · 900×600 창 안`, inside(await geo(R)), JSON.stringify(await geo(R)));
    await shot(`pm-160-${R.slice(3)}`);
    await hide(R); await size(1360, 860, 1); await sleep(200);
  }
  await T.fontScale(100);

  // ② 분할한 좁은 칸 — 칸보다 넓게 떠도 되지만 창 밖으로는 안 나가고, 안의 것이 한 글자씩 꺾이지 않는다
  await act("ws_set_split", { on: true }); await sleep(300);
  for (const [name, R] of TOOLS) {
    const left = await ev(`[...document.querySelectorAll(".pane.left .tab .tx")].some((x) => x.textContent.trim() === ${JSON.stringify(name)})`);
    await act("ws_set_ratio", { ratio: left ? 0.2 : 0.8 }); await sleep(200);   // 그 도구가 든 칸을 좁힌다
    await tab(name); await sleep(250); await show(R);
    const g = await geo(R);
    check(`${name}: 좁은 칸(약 267px)에서 폭 300px 넘고 창 안`, inside(g) && g.w >= 300, JSON.stringify(g));
    await shot(`pm-split-${R.slice(3)}`);
    await hide(R);
  }
  await act("ws_set_split", { on: false }); await sleep(300);

  // ④ 가려진 탭의 창: 고정해 둔 채 다른 탭에서 Esc 를 눌러도 그대로
  await tab("바로가기"); await sleep(250);
  await show(".t-shortcuts"); await click(".t-shortcuts .pop [aria-label='메뉴 고정']"); await sleep(150);
  await tab("할 일 관리"); await sleep(250);
  check("다른 탭에서는 고정한 창도 안 보임", !(await on(".t-shortcuts")));
  await show(".t-todo"); await esc();
  check("Esc 는 앞에 있는 탭의 창만 닫음", !(await on(".t-todo")) && (await ev("document.querySelector('.t-shortcuts .pop').hidden")) === false);
  await show(".t-todo");   // 고정하지 않고 띄운 채 끝낸다

  // ③ 다시 켜기
  await sleep(700);
  await T.open("?persist"); await sleep(400);
  await tab("할 일 관리"); await sleep(500);
  check("다시 켬: 고정하지 않은 창은 안 뜸", !(await on(".t-todo")));
  await tab("바로가기"); await sleep(500);
  check("다시 켬: 고정한 창은 떠 있고 핀도 켜짐", (await on(".t-shortcuts")) && (await ev("document.querySelector(\".t-shortcuts .pop [aria-label='메뉴 고정']\").getAttribute('aria-pressed')")) === "true");
  check("다시 켬: 창 자리도 단추 아래", inside(await geo(".t-shortcuts")), JSON.stringify(await geo(".t-shortcuts")));

  // ⑤ 밝게
  await ev("document.documentElement.setAttribute('data-theme', 'light'), true"); await sleep(250);
  await shot("pm-light-shortcuts");
} catch (e) { check("시험 중 예외 없음", false, e.stack || e); }
await T.finish();
