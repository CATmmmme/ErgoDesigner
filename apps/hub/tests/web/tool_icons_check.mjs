// 도구 아이콘(R0704, 사용자 2026-11-26 "허브는 도구들 아이콘을 따로 만들어줘. 아이콘들도 테마따라 색상이 따라가게") 화면 시험 — 헤드리스 크롬 + 가짜 Tauri.
// ① 도구 일곱이 모두 그림(svg)으로 그려지고 접근성 이름(글)·data-tool 이 그대로인지 ② 표에 없는 도구 키는 계약의 글자 칸(`icon`)으로 그려지는지(깨지지 않음)
// ③ 어둡게·밝게·대표색을 바꿨을 때 판(배경)·도형(선) 색이 토큰을 따라 바뀌고 도형 색은 박힌 값이 아닌지 ④ 판과 도형의 명암비(WCAG 비텍스트 3:1 이상 — 실측을 적는다)
// ⑤ 떠 있는 도구 모음 창과 자리표시 카드도 같은 그림. 사용: node tests/web/tool_icons_check.mjs <크롬 경로> <캡처 폴더>
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { launch } from "./harness.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/tool_icons_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const T = await launch(chrome, outDir, { mocks: ["mock_accent.js"] });
const { A, check, sleep } = T;
const { ev, shot, size } = A;
const KEYS = ["shortcuts", "todo", "drawing_index", "drawing_path", "dwg_edit", "bom_compare", "bom_check"];

const LUM = `const lum = (c) => { const m = c.match(/[\\d.]+/g).map(Number); const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }; return 0.2126 * f(m[0]) + 0.7152 * f(m[1]) + 0.0722 * f(m[2]); };
  const cr = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };`;
/** 도구 모음에서 일곱 판의 [배경색, 선색, 명암비] */
const probe = () => ev(`(() => { ${LUM}
  return [...document.querySelectorAll('.toolbox .tool-it')].map((b) => { const u = b.querySelector('u'), s = u.querySelector('svg'); const bg = getComputedStyle(u).backgroundColor, fg = s ? getComputedStyle(s).color : ''; return [b.dataset.tool, bg, fg, s ? +cr(bg, fg).toFixed(2) : 0, u.dataset.glyph]; });
})()`);
const openBox = async () => { await A.click(".head button[data-opener]"); await A.waitFor("document.querySelector('.toolbox .tool-it')", 3000); await sleep(150); };
const closeBox = async () => { await ev("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))"); await sleep(150); };

try {
  await size(1360, 860, 1);
  await T.open();
  await openBox();
  // ① 일곱 모두 그림
  const dark = await probe();
  check("도구 모음: 일곱 도구 모두 svg 그림", dark.length === 7 && dark.every((r) => r[4] === "svg"), JSON.stringify(dark.map((r) => r[0] + ":" + r[4])));
  check("모르는 키(constructor·toString)도 글자로 — 프로토타입을 찾지 않음", await ev("import('/js/tool_icons.js').then((m) => ['constructor', 'toString', '__proto__'].every((k) => m.toolGlyph({ key: k, icon: '?' }).dataset.glyph === 'text'))"));
  check("도구 키 순서·data-tool 그대로", dark.map((r) => r[0]).join() === KEYS.join());
  const names = await ev("[...document.querySelectorAll('.toolbox .tool-it span')].map((e) => e.textContent)");
  check("이름 글이 옆에 그대로(그림은 aria-hidden)", names.join("|") === "바로가기|할 일 관리|도면 검색|도면 복사|도면 수정|BOM 비교|BOM 검사" && (await ev("[...document.querySelectorAll('.toolbox .tool-it u')].every((u) => u.getAttribute('aria-hidden') === 'true')")), names.join());
  const SVGS = await ev("[...document.querySelectorAll('.toolbox .tool-it u svg')].map((s) => s.innerHTML)");
  check("일곱 그림이 모두 다르고 비어 있지 않음", new Set(SVGS).size === 7 && SVGS.every((s) => s.length > 40), SVGS.map((s) => s.length).join());
  check("그림 속에 색 값이 박혀 있지 않음(currentColor 뿐)", (await ev("[...document.querySelectorAll('.toolbox .tool-it u svg')].every((s) => !/#[0-9a-f]{3,8}\\b|rgb|hsl/i.test(s.outerHTML) && s.getAttribute('stroke') === 'currentColor')")));
  const src = readFileSync(resolve(here, "../../web/js/tool_icons.js"), "utf8").split("\n").filter((l) => !l.trimStart().startsWith("//")).join("\n");
  check("tool_icons.js 에 색 값(#··· · rgb · hsl)이 없음", !/#[0-9a-fA-F]{3,8}\b|rgb\(|hsl\(/.test(src.replace(/\/\/.*$/gm, "")));
  console.log("어둡게 기본색:", JSON.stringify(dark[0].slice(1)), "명암비", dark.map((r) => r[3]).join("/"));
  check("어둡게·기본색: 판과 도형 명암비 3:1 이상(비텍스트)", dark.every((r) => r[3] >= 3), dark.map((r) => r[3]).join());
  const sz = await ev("[...document.querySelectorAll('.toolbox .tool-it u')].map((u) => { const s = u.querySelector('svg').getBoundingClientRect(), p = u.getBoundingClientRect(); return [Math.round(s.width), Math.round(s.height), Math.round(p.width)]; })");
  check("도구 모음: 그림이 판 62% 크기(16px 안팎)로 실제 그려짐", sz.every((r) => r[0] >= 14 && r[0] <= 18 && r[0] === r[1] && Math.abs(r[0] / r[2] - 0.62) < 0.05), JSON.stringify(sz[0]));
  await shot("tools-dark-default");

  // ③ 대표색 바꿈(분홍) — 판이 바뀌고 도형은 그대로 읽힘
  await closeBox(); await T.open("?pink"); await openBox();
  const pink = await probe();
  check("대표색 분홍: 판 색이 따라 바뀜(기본과 다름)", pink[0][1] !== dark[0][1], `${dark[0][1]} → ${pink[0][1]}`);
  check("대표색 분홍: 명암비 3:1 이상", pink.every((r) => r[3] >= 3), pink.map((r) => r[3]).join());
  console.log("어둡게 분홍:", JSON.stringify(pink[0].slice(1)), "명암비", pink.map((r) => r[3]).join("/"));
  await shot("tools-dark-pink");

  // 밝게
  await closeBox(); await T.open("?theme=light"); await openBox();
  const light = await probe();
  check("밝게: 테마가 붙음", (await ev("document.documentElement.getAttribute('data-theme')")) === "light");
  check("밝게: 명암비 3:1 이상", light.every((r) => r[3] >= 3), light.map((r) => r[3]).join());
  console.log("밝게 기본색:", JSON.stringify(light[0].slice(1)), "명암비", light.map((r) => r[3]).join("/"));
  await shot("tools-light-default");
  await closeBox(); await T.open("?theme=light&pink"); await openBox();
  const lp = await probe();
  check("밝게·분홍: 판 색이 분홍을 따름", lp[0][1] === pink[0][1] && lp.every((r) => r[3] >= 3), `${lp[0][1]} / ${lp.map((r) => r[3]).join()}`);
  console.log("밝게 분홍:", JSON.stringify(lp[0].slice(1)), "명암비", lp.map((r) => r[3]).join("/"));
  await shot("tools-light-pink");

  // 도형 색이 변수를 따름 — 변수를 바꾸면 그림 선색이 따라 바뀜(값이 박혀 있지 않다는 증거)
  await ev("document.documentElement.style.setProperty('--on-primary', 'rgb(255, 0, 0)'), 1");
  check("--on-primary 를 바꾸면 그림 선색이 따라 바뀜", (await ev("getComputedStyle(document.querySelector('.toolbox .tool-it u svg')).color")) === "rgb(255, 0, 0)");
  await ev("document.documentElement.style.setProperty('--acc-mid', 'rgb(0, 128, 0)'), 1");
  check("--acc-mid 를 바꾸면 판 색이 따라 바뀜", (await ev("getComputedStyle(document.querySelector('.toolbox .tool-it u')).backgroundColor")) === "rgb(0, 128, 0)");
  await closeBox();

  // ② 모르는 도구는 글자
  await T.open();
  await ev("import('/js/tool_icons.js').then((m) => { const u = m.toolGlyph({ key: 'new_tool', icon: '새' }); window.__g = [u.dataset.glyph, u.textContent, u.querySelector('svg') === null]; })");
  await sleep(200);
  const g = await ev("window.__g");
  check("표에 없는 도구 키: 글자 칸('새')으로 그림", g && g[0] === "text" && g[1] === "새" && g[2] === true, JSON.stringify(g));
  // 자리표시 카드(placeholder) — 같은 그림
  await ev("import('/js/tools/placeholder.js').then((m) => { const p = document.createElement('div'); document.body.append(p); m.placeholder(p, { tool: { key: 'todo', name: '할 일 관리', icon: '할', desc: '표본' } }); window.__ph = p.querySelector('u svg') !== null; p.remove(); })");
  await sleep(200);
  check("자리표시 카드도 같은 그림", (await ev("window.__ph")) === true);
  // 계약의 icon 글자 칸은 지우지 않음(Rust 도구 목록)
  const info = await ev("import('/js/state.js').then((m) => m.S.info.tools.map((t) => t.icon))");
  check("계약의 icon 글자 칸이 그대로 있음", info.length === 7 && info.every((x) => typeof x === "string" && x.length >= 1), JSON.stringify(info));
  const bar = await ev("(() => { const b = document.querySelector('.head button[data-opener]'); return !!b; })()");
  check("머리 줄 [도구 모음] 단추가 그대로", bar);

  // 떠 있는 도구 모음 창
  await A.send("Page.navigate", { url: T.base + "float/toolbox.html?kind=toolbox&payload=" + encodeURIComponent(JSON.stringify({ side: "left", ontop: false })) });
  await A.waitFor("window.__calls && window.__calls.includes('float_ready')", 8000); await sleep(400);
  const fl = await ev("[...document.querySelectorAll('.tool-it u')].map((u) => u.dataset.glyph + (u.querySelector('svg') ? ':svg' : ':글자'))");
  check("떠 있는 도구 모음 창: 일곱 모두 같은 그림", fl.length === 7 && fl.every((x) => x === "svg:svg"), fl.join());
  // 결함 찾기 1회차: 그림이 실제로 그려진 크기(판 26px 의 62% ≈ 16px)와 떠 있는 창의 색(판 = 대표색, 선 = 도형 색, 명암비 3:1 이상)
  const fz = await ev(`(() => { ${LUM} return [...document.querySelectorAll('.tool-it u')].map((u) => { const s = u.querySelector('svg').getBoundingClientRect(), p = u.getBoundingClientRect(); const bg = getComputedStyle(u).backgroundColor, fg = getComputedStyle(u.querySelector('svg')).color; return [Math.round(s.width), Math.round(s.height), Math.round(p.width), bg, fg, +cr(bg, fg).toFixed(2)]; }); })()`);
  check("떠 있는 창: 그림이 판 62% 크기(16px 안팎)로 실제 그려짐", fz.every((r) => r[0] >= 14 && r[0] <= 18 && r[0] === r[1] && Math.abs(r[0] / r[2] - 0.62) < 0.05), JSON.stringify(fz[0]));
  check("떠 있는 창: 판 = 대표색(rgb(155, 92, 255))·선 = 도형 색, 명암비 3:1 이상", fz.every((r) => r[3] === "rgb(155, 92, 255)" && r[4] === "rgb(13, 14, 18)" && r[5] >= 3), JSON.stringify(fz[0]));
  await shot("tools-float");
} catch (e) { check("시험이 끝까지 돎", false, e); }
T.close();
console.log(`\n${T.results().pass} 통과, ${T.results().fail} 실패`);
process.exit(T.results().fail ? 1 : 0);
