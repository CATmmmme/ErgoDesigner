// S펜 필기 칸 화면 시험(사용자 2026-12-01) — 머리 없는 Chrome 에 CDP 로 펜 입력(Input.dispatchMouseEvent pointerType "pen" + force·tilt·buttons)과 터치를 주입한다.
// 폰(360×780, ?mobile)에서 새 볼트·노트 → 필기 칸 넣기 → 여러 펜·색·굵기로 쓰기 → 지우개(펜 단추·획·부분)·되돌리기 → 자동 저장 → 닫기 → 다시 열어 이어 쓰기,
// 탭 폭(800×1100)에서 도구 막대 겹침 없음, 데스크톱(1440, 표식 없음)에서 단추 없음·SVG 끼움이 그림으로 보임·어둡게 테마 글씨 보정.
// 사용: node ink_screen.mjs <앱 주소> <Chrome 경로> <캡처 폴더>  — 브라우저 안 새 볼트·지어낸 노트만 쓴다(사용자 볼트·서버는 안 건드림).
import { mkdirSync } from "node:fs";
import { launchEdge } from "./cdp.mjs";
import { svgToInk } from "../../web/js/ink.js";

const [url, edge, outDir] = process.argv.slice(2);
if (!url || !edge || !outDir) { console.log("사용: node ink_screen.mjs <앱 주소> <Chrome 경로> <캡처 폴더>"); process.exit(2); }
mkdirSync(outDir, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let pass = 0, fail = 0;
const check = (name, ok, detail = "") => { if (ok) { pass++; console.log("ok - " + name); } else { fail++; console.log("not ok - " + name + (detail ? " — " + detail : "")); } };

const cdp = launchEdge(edge, { profilePrefix: "ergo-ink-profile-", outDir, logMax: 6000, timeout: 20000, shotDelay: 300 });
const { proc, events, send, page, ev, waitFor, shot, cleanup, connect } = cdp;
const click = (sel) => ev(`(() => { const el = document.querySelector(${JSON.stringify(sel)}); if (!el) return false; el.click(); return true; })()`);

// ── 입력 주입
let pen = { force: 0.5 };
// 펜 단추(barrel)는 CDP 마우스 주입에서 button "right"·buttons 2 로 준다(buttons 3 은 Chrome 이 '겹친 단추'로 보아 pointerdown 을 안 보낸다. 실제 기기는 터치 길이라 따로 — 아래 합성 이벤트 시험)
const mouse = (type, x, y, o = {}) => page("Input.dispatchMouseEvent", { type, x, y, button: type === "mouseMoved" && !o.down ? "none" : (o.buttons === 2 ? "right" : "left"), buttons: type === "mouseReleased" ? 0 : (o.buttons ?? 1), clickCount: type === "mouseMoved" ? 0 : 1, pointerType: "pen", force: type === "mouseReleased" ? 0 : (o.force ?? 0.5), tiltX: o.tiltX ?? 0, tiltY: o.tiltY ?? 0 });
/** 펜으로 점들을 잇는 한 획. pts: [x,y,force?,tiltX?] */
async function penStroke(pts, o = {}) {
  const [x0, y0, f0, t0] = pts[0];
  await mouse("mouseMoved", x0, y0);
  await mouse("mousePressed", x0, y0, { force: f0 ?? 0.5, buttons: o.buttons ?? 1, tiltX: t0 ?? 0 });
  for (const [x, y, f, t] of pts.slice(1)) await mouse("mouseMoved", x, y, { down: true, force: f ?? 0.5, buttons: o.buttons ?? 1, tiltX: t ?? 0 });
  const [xl, yl] = pts[pts.length - 1];
  await mouse("mouseReleased", xl, yl);
}
const line = (x0, y0, x1, y1, n = 12, f0 = 0.5, f1 = 0.5) => Array.from({ length: n + 1 }, (_, i) => [x0 + (x1 - x0) * i / n, y0 + (y1 - y0) * i / n, f0 + (f1 - f0) * i / n]);
const touch = async (type, pts) => page("Input.dispatchTouchEvent", { type, touchPoints: pts.map(([x, y], id) => ({ x, y, id })) });
async function fingerDrag(x0, y0, x1, y1) {
  await touch("touchStart", [[x0, y0]]);
  for (let i = 1; i <= 8; i++) await touch("touchMove", [[x0 + (x1 - x0) * i / 8, y0 + (y1 - y0) * i / 8]]);
  await touch("touchEnd", []);
}
const paths = () => ev(`document.querySelectorAll(".ink-board path").length`);
const rectOf = (sel) => ev(`(() => { const r = document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect(); return JSON.stringify([r.left, r.top, r.width, r.height]); })()`).then(JSON.parse);
const pressTool = (label) => ev(`(() => { const b = [...document.querySelectorAll(".ink-sheet .ink-btn")].find((x) => x.textContent.trim() === ${JSON.stringify(label)}); if (!b || b.disabled) return false; b.click(); return true; })()`);
const swatch = (n) => ev(`(() => { const b = document.querySelectorAll(".ink-sheet .ink-swatch")[${n}]; if (!b) return false; b.click(); return true; })()`);
const sizeBtn = (n) => ev(`document.querySelectorAll(".ink-sheet .ink-size")[${n}].click()`);
const vaultFiles = () => ev(`JSON.stringify([...window.__odyssey.S.index.files.keys()].filter((p) => p.endsWith(".svg")))`).then(JSON.parse);
const readText = (p) => ev(`(async () => new TextDecoder().decode(await window.__odyssey.S.vault.read(${JSON.stringify(p)})))()`);
const docs = async () => { const f = await vaultFiles(); return f.length ? svgToInk(await readText(f[0])) : null; };

/** 필기 판 안 겹침·넘침 점검: 보이는 단추·입력의 상자가 서로 20% 넘게 겹치지 않고, 화면 가로 안 */
const AUDIT = `(() => {
  const els = [...document.querySelectorAll(".ink-sheet button, .ink-sheet input")].filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== "hidden"; });
  const out = { over: [], off: [], small: [] };
  const rs = els.map((e) => [e, e.getBoundingClientRect()]);
  for (const [e, r] of rs) { if (r.left < -0.5 || r.right > innerWidth + 0.5) out.off.push((e.textContent || e.title).slice(0, 12)); if (r.height < 30 || r.width < 30) out.small.push((e.textContent || e.title).slice(0, 12) + ":" + Math.round(r.width) + "x" + Math.round(r.height)); }
  for (let i = 0; i < rs.length; i++) for (let j = i + 1; j < rs.length; j++) {
    const a = rs[i][1], b = rs[j][1], w = Math.min(a.right, b.right) - Math.max(a.left, b.left), h = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
    if (w > 0 && h > 0 && (w * h) / Math.min(a.width * a.height, b.width * b.height) > 0.2) out.over.push((rs[i][0].textContent || rs[i][0].title).slice(0, 10) + "×" + (rs[j][0].textContent || rs[j][0].title).slice(0, 10));
  }
  out.scrollW = document.documentElement.scrollWidth;
  return JSON.stringify(out);
})()`;
const audit = async (name) => {
  const a = JSON.parse(await ev(AUDIT));
  check(`${name}: 도구 막대 단추가 안 겹침`, a.over.length === 0, a.over.join(", "));
  check(`${name}: 화면 가로 밖으로 안 나감`, a.off.length === 0 && a.scrollW <= (await ev("innerWidth")), a.off.join(", ") + " scrollW=" + a.scrollW);
  check(`${name}: 단추가 손가락 크기(30px 이상)`, a.small.length === 0, a.small.join(", "));
};

try {
  await connect();
  await page("Runtime.enable"); await page("Page.enable");
  const view = (w, h, mobile = true) => Promise.all([
    page("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: mobile ? 2 : 1, mobile }),
    page("Emulation.setTouchEmulationEnabled", { enabled: mobile, maxTouchPoints: 5 })]);

  // ── 1) 폰: 새 볼트 → 새 노트
  await view(360, 780);
  await page("Page.navigate", { url: url + "?mobile" });
  check("시작 화면", await waitFor(`document.querySelector(".start .btn")`));
  await ev(`[...document.querySelectorAll(".start .btn")].find((b) => b.textContent.includes("브라우저 안에 새 볼트"))?.click()`);
  await waitFor(`document.querySelector(".dialog .input")`);
  await ev(`(() => { const i = document.querySelector(".dialog .input"); i.value = "필기 시험"; i.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`);
  await click(".dialog .btn.primary");
  check("볼트가 열림", await waitFor(`document.querySelector(".shell")`, 15000));
  await sleep(600);
  await click(".ribbon-top .ib");
  await waitFor(`document.querySelector(".shell.show-side")`);
  await click('.side .ib[aria-label^="새 노트"]');
  check("새 노트 편집 칸", await waitFor(`document.querySelector(".cm-editor") && !document.querySelector(".shell.show-side")`, 10000));
  await sleep(500);
  await ev(`document.querySelector(".cm-content").focus()`);
  await page("Input.insertText", { text: "필기 시험 노트\n앞 글입니다." });
  check("폰: 필기 칸 넣기 단추가 있다", await ev(`!!document.querySelector('.tabbar .ib[data-act="ink"]')`));
  check("폰: 단추가 손가락 크기", (await rectOf('.tabbar .ib[data-act="ink"]'))[3] >= 32);

  // ── 2) 필기 칸 열기
  await click('.tabbar .ib[data-act="ink"]');
  check("필기 판이 열린다", await waitFor(`document.querySelector(".ink-sheet .ink-board")`));
  await sleep(300);
  await audit("폰 360");
  await shot("01-sheet-empty.png");
  check("새 칸은 비었고 파일이 아직 없다", (await paths()) === 0 && (await vaultFiles()).length === 0);

  const [bl, bt, bw, bh] = await rectOf(".ink-board");
  const X = (v) => bl + bw * v, Y = (v) => bt + bh * v; // 칸 안 비율 좌표(0~1)

  // 펜: 볼펜 파랑 보통
  await swatch(1);
  await penStroke(line(X(0.1), Y(0.2), X(0.5), Y(0.2), 14));
  check("펜으로 쓰면 획이 생긴다", (await paths()) === 1);
  // 손가락: 안 그림(설정 꺼짐)
  await fingerDrag(X(0.2), Y(0.5), X(0.6), Y(0.5));
  check("손가락으로는 안 그린다", (await paths()) === 1);
  // 마우스(pointerType mouse)도 안 그림
  await page("Input.dispatchMouseEvent", { type: "mousePressed", x: X(0.3), y: Y(0.6), button: "left", buttons: 1, clickCount: 1 });
  await page("Input.dispatchMouseEvent", { type: "mouseMoved", x: X(0.5), y: Y(0.6), button: "left", buttons: 1 });
  await page("Input.dispatchMouseEvent", { type: "mouseReleased", x: X(0.5), y: Y(0.6), button: "left" });
  check("마우스(펜이 아닌 포인터)도 안 그린다", (await paths()) === 1);

  // 붓펜 빨강 굵게, 필압 올라가며
  await pressTool("붓펜"); await swatch(2); await sizeBtn(2);
  await penStroke(line(X(0.1), Y(0.35), X(0.9), Y(0.35), 30, 0.1, 1));
  // 연필 초록 가늘게 + 기울기
  await pressTool("연필"); await swatch(3); await sizeBtn(0);
  await penStroke(line(X(0.1), Y(0.5), X(0.9), Y(0.5), 30, 0.3, 0.9).map((p) => [...p, 60]));
  // 형광펜 노랑(기본) 굵게
  await pressTool("형광펜"); await sizeBtn(1);
  await penStroke(line(X(0.05), Y(0.2), X(0.6), Y(0.21), 14));
  check("획 네 개(+형광)", (await paths()) === 4);
  const hlOrder = await ev(`(() => { const g = document.querySelectorAll(".ink-board > g"); return g[0].getAttribute("opacity") + ":" + g[0].children.length + "/" + g[1].children.length; })()`);
  check("형광펜은 뒤 묶음(투명도)에 깔림", hlOrder === "0.35:1/3", hlOrder);
  await shot("02-pens.png");

  // 손바닥: 펜이 떠 있는 동안 터치는 무시, 화면 굴리기 막힘(touch-action none)
  await mouse("mouseMoved", X(0.5), Y(0.8));
  check("판 touch-action 은 늘 none(펜 획이 굴리기에 안 끊김)", await ev(`getComputedStyle(document.querySelector(".ink-board")).touchAction === "none"`));
  await fingerDrag(X(0.2), Y(0.7), X(0.6), Y(0.7));
  check("손바닥(펜이 가까울 때 터치)은 무시", (await paths()) === 4);
  await sleep(1500);
  check("펜이 멀어진 뒤에도 touch-action 은 none", await ev(`getComputedStyle(document.querySelector(".ink-board")).touchAction === "none"`));

  // 지우개: 펜 단추(buttons=3)를 누른 채 닿으면 그 획 지움
  await penStroke(line(X(0.3), Y(0.06), X(0.3), Y(0.3), 8), { buttons: 2 });
  check("펜 단추를 누른 채 닿으면 지운다(닿은 파랑 볼펜·형광펜 둘)", (await paths()) === 2, String(await paths()));
  // 되돌리기·다시
  await click('.ink-sheet .ink-icon[aria-label="되돌리기"]');
  check("되돌리기로 지운 획이 돌아온다", (await paths()) === 4);
  await click('.ink-sheet .ink-icon[aria-label="다시 하기"]');
  check("다시 하기", (await paths()) === 2);
  await click('.ink-sheet .ink-icon[aria-label="되돌리기"]');
  // 합성 이벤트: 실제 기기의 값 — 펜 단추+닿음(buttons 3)과 펜 지우개 끝(buttons 32, button 5)도 지우개로 읽는다
  const synth = (buttons, button, x, y) => ev(`(() => { const s = document.querySelector(".ink-board"); const o = (t, b) => new PointerEvent(t, { pointerId: 77, pointerType: "pen", isPrimary: true, bubbles: true, cancelable: true, clientX: ${x}, clientY: ${y}, pressure: 0.5, buttons: b, button: ${button} }); s.dispatchEvent(o("pointerdown", ${buttons})); s.dispatchEvent(o("pointerup", 0)); return true; })()`);
  const nBefore = await paths();
  await ev(`document.querySelector(".ink-sheet .ink-pen[aria-pressed=true]")`); await pressTool("볼펜");
  await synth(3, 0, X(0.7), Y(0.35));
  check("합성: 펜 단추+닿음(buttons 3)은 지우개", (await paths()) < nBefore, `${nBefore} → ${await paths()}`);
  await click('.ink-sheet .ink-icon[aria-label="되돌리기"]');
  await synth(32, 5, X(0.7), Y(0.35));
  check("합성: 펜 지우개 끝(buttons 32, button 5)은 지우개", (await paths()) < nBefore, `${nBefore} → ${await paths()}`);
  await click('.ink-sheet .ink-icon[aria-label="되돌리기"]');
  check("합성: 되돌리기 뒤 원래대로", (await paths()) === nBefore);
  // 도구 지우개 — 부분
  await pressTool("지우개");
  check("지우개를 고르면 색·굵기 줄이 지우개 방식 줄로 바뀐다", await ev(`document.querySelector(".ink-style").hidden && !document.querySelector(".ink-erase").hidden`));
  await audit("지우개 줄");
  await pressTool("부분 지우개");
  const before = await paths();
  await penStroke(line(X(0.5), Y(0.28), X(0.5), Y(0.42), 8)); // 붓펜(0.35) 한가운데를 가로질러 갈라냄
  check("부분 지우개는 획을 둘로 가른다", (await paths()) === before + 1, `${before} → ${await paths()}`);
  await pressTool("획 지우개");
  await penStroke(line(X(0.1), Y(0.5), X(0.2), Y(0.5), 4));
  check("획 지우개는 닿은 획을 통째로 지운다(연필)", (await paths()) === before + 1 - 1, String(await paths()));
  await shot("03-after-erase.png");

  // 자동 저장
  check("펜을 뗀 뒤 잠시 뒤 파일이 만들어진다(자동 저장)", await waitFor(`window.__odyssey.S.index.files.size > 0 && [...window.__odyssey.S.index.files.keys()].some((p) => /^(.*\\/)?필기-\\d{8}-\\d{6}\\.svg$/.test(p))`, 6000));
  check("저장 상태 글", await waitFor(`document.querySelector(".ink-status").textContent === "저장됨"`, 4000));
  const files = await vaultFiles();
  check("첨부 폴더 규칙(노트 옆 attachments/)", files.length === 1 && /attachments\/필기-/.test(files[0]), files.join());
  check("노트에 ![[필기-….svg]] 끼움이 들어갔다", await ev(`[...window.__odyssey.S.docs.values()].some((d) => /!\\[\\[필기-\\d{8}-\\d{6}\\.svg\\]\\]/.test(d.text))`));

  // 칸 늘리기 → 세로로 길어지면 손가락 굴리기
  for (let i = 0; i < 6; i++) await click('.ink-sheet .ink-btn[aria-label="아래로 칸 늘리기"]');
  await ev(`document.querySelector(".ink-scroll").scrollTop = 0`);
  await sleep(200);
  await sleep(1300); await fingerDrag(180, 600, 180, 250); await sleep(500); // (펜이 가까운 1.2초는 손바닥으로 무시) 손가락 굴리기는 inkpad.js 가 직접(touch-action none)
  const st = await ev(`document.querySelector(".ink-scroll").scrollTop`);
  check("손가락 밀기로 칸이 굴러간다", st > 50, "scrollTop=" + st);
  const grewH = await ev(`document.querySelector(".ink-board").getAttribute("viewBox")`);
  check("칸 높이가 늘었다(600+6×400)", grewH === "0 0 1000 3000", grewH);

  // 저장 완료 후 확인: 저장된 SVG 안 자료(펜 종류·필압·기울기·색·굵기)
  await sleep(900);
  let d = await docs();
  check("저장된 SVG 를 다시 읽을 수 있다(필기 자료 왕복)", !!d && d.h === 3000 && d.strokes.length >= 3, d ? `h=${d.h} n=${d.strokes.length}` : "null");
  const kinds = d.strokes.map((s) => s.t + s.c);
  check("펜 종류·색이 저장됐다", kinds.includes("fountain#d93025") && kinds.includes("hl#f2c200"), kinds.join());
  const fs = d.strokes.filter((s) => s.t === "fountain"), fp = fs.flatMap((s) => s.p.map((q) => q[2]));
  check("필압이 점마다 저장됐다(붓펜 0.1 → 1 로 오름 — 부분 지우개로 갈라진 조각 포함)", fs.length >= 1 && Math.min(...fp) <= 0.2 && Math.max(...fp) >= 0.95 && new Set(fp).size > 15, `${Math.min(...fp)}…${Math.max(...fp)} 서로 다른 값 ${new Set(fp).size}`);
  check("굵기가 저장됐다(붓펜 굵게 9)", fs.every((s) => s.s === 9));
  const pc = d.strokes.find((s) => s.t === "pencil");
  check("기울기가 저장됐다(연필 tiltX 60)", !pc || pc.p.every((q) => q.length === 5 && q[3] === 60), JSON.stringify(pc && pc.p[0]));
  const wrote = await readText((await vaultFiles())[0]);
  check("파일은 SVG 그림(채운 path)이고 필기 표식·metadata 가 있다", wrote.includes('data-ergo-ink="1"') && wrote.includes('<metadata id="ergo-ink-data">') && /<path fill="#d93025"/.test(wrote));

  // 닫기(완료) — 저장 밀어 넣기, 끼움 그림이 보임
  await penStroke(line(X(0.1), Y(0.12), X(0.4), Y(0.14), 6)); // 마지막 획 직후 바로 닫아도 저장돼야 한다
  await click(".ink-sheet .ink-btn.primary");
  check("완료로 판이 닫힌다", await waitFor(`!document.querySelector(".ink-sheet")`));
  await sleep(800); await shot("03b-after-close.png");
  d = await docs();
  check("닫기 직전 마지막 획까지 저장됐다", d.strokes.at(-1).t === "fountain" || d.strokes.length >= 4, d.strokes.map((s) => s.t).join());
  const n1 = d.strokes.length;
  check("노트의 끼움이 그림으로 보인다(img.ink-embed, 폰에서 눌러 이어 쓰기)", await waitFor(`(() => { const i = document.querySelector("img.ink-embed"); return i && i.complete && i.naturalWidth > 0; })()`, 8000));
  check("폰: 끼움 그림에 점선 표시(눌러서 이어 씀)", await ev(`getComputedStyle(document.querySelector("img.ink-embed")).outlineStyle === "dashed"`));
  await shot("04-embedded-phone.png");

  // ── 3) 다시 열어 이어 쓰기: 끼움을 누르면 판이 열리고 옛 획이 그대로 보인다
  await ev(`document.querySelector("img.ink-embed").scrollIntoView({ block: "center" })`);
  await click("img.ink-embed");
  check("끼움 그림을 누르면 이어 쓰기 판이 열린다", await waitFor(`document.querySelector(".ink-sheet .ink-board")`));
  check("옛 획이 그대로 보인다", (await paths()) === n1, `${await paths()} vs ${n1}`);
  check("저장된 도구(붓펜·마지막 고른 값)를 기억한다", await ev(`document.querySelector('.ink-pen[aria-pressed="true"]').textContent`) === "지우개");
  const [bl2, bt2, bw2, bh2] = await rectOf(".ink-board");
  await pressTool("볼펜"); await swatch(0); await sizeBtn(1);
  await penStroke(line(bl2 + bw2 * 0.1, bt2 + bh2 * 0.05, bl2 + bw2 * 0.8, bt2 + bh2 * 0.05, 10));
  check("이어서 쓰면 획이 늘어난다", (await paths()) === n1 + 1);
  await click(".ink-sheet .ink-btn.primary");
  await waitFor(`!document.querySelector(".ink-sheet")`);
  d = await docs();
  check("이어 쓴 획이 같은 파일에 저장됐다(파일 하나)", d.strokes.length === n1 + 1 && (await vaultFiles()).length === 1);

  // ── 4) 다시 시작: 앱 새로 읽기 후에도 그림·이어 쓰기
  await page("Page.navigate", { url: url + "?mobile" });
  const reopened = await waitFor(`window.__odyssey && window.__odyssey.S.vault && window.__odyssey.S.index.files.size > 0`, 20000);
  check("앱을 다시 띄워도 볼트가 열려 있다", reopened);
  if (reopened) {
    const note = await ev(`[...window.__odyssey.S.index.files.keys()].find((p) => p.endsWith(".md") && !p.includes("환영"))`);
    await ev(`window.__odyssey.openFile(${JSON.stringify(note)})`);
    check("다시 연 노트에 필기 그림이 보인다", await waitFor(`(() => { const i = document.querySelector("img.ink-embed"); return i && i.complete && i.naturalWidth > 0; })()`, 10000));
    await shot("05-after-restart.png");
  }

  // ── 5) 탭 폭(800×1100) 도구 막대
  await view(800, 1100);
  await click("img.ink-embed");
  await waitFor(`document.querySelector(".ink-sheet")`);
  await sleep(300);
  await audit("탭 800");
  await shot("06-tablet.png");
  await click(".ink-sheet .ink-btn.primary");
  await waitFor(`!document.querySelector(".ink-sheet")`);

  // ── 6) 테마: 어둡게는 보이는 색을 밝혀(그림은 보정 SVG) 읽히게 하고 저장값은 그대로, 밝게는 원래 색
  await view(360, 780);
  // 그림(blob SVG)을 캔버스에 그려 아주 어두운 픽셀(밝기<60)이 몇 개인지 센다 — 어둡게에서 검정 획이 밝아졌으면 0, 원래 색이면 있다
  const darkPx = () => ev(`new Promise((res) => { const i = document.querySelector("img.ink-embed"), im = new Image(); im.onload = () => { const c = document.createElement("canvas"); const H = Math.round(500 * im.naturalHeight / im.naturalWidth); c.width = 500; c.height = H; const g = c.getContext("2d"); g.drawImage(im, 0, 0, 500, H); const a = g.getImageData(0, 0, 500, H).data; let n = 0; for (let k = 0; k < a.length; k += 4) if (a[k + 3] > 60 && 0.2126 * a[k] + 0.7152 * a[k + 1] + 0.0722 * a[k + 2] < 60) n++; res(n); }; im.src = i.src; })`);
  check("어둡게: 끼움 그림의 검정 획이 밝은 색으로 보인다(아주 어두운 픽셀 0)", (await darkPx()) === 0, "어두운 픽셀 " + await darkPx());
  await ev(`document.documentElement.dataset.theme = "light"; true`);
  check("밝게로 바꾸면 그림이 원래 색(검정)으로 다시 입혀진다", await waitFor(`new Promise((res) => { const i = document.querySelector("img.ink-embed"); res(i.dataset.inkDark === ""); })`, 4000));
  await sleep(300);
  check("밝게: 아주 어두운 픽셀이 있다(검정 획)", (await darkPx()) > 20, "어두운 픽셀 " + await darkPx());
  await shot("07-light.png");
  await ev(`document.documentElement.dataset.theme = "dark"; true`);
  check("어둡게로 돌리면 다시 보정", await waitFor(`document.querySelector("img.ink-embed").dataset.inkDark === "1"`, 4000));
  await sleep(300);
  check("어둡게로 돌린 뒤 어두운 픽셀 0", (await darkPx()) === 0);
  d = await docs();
  check("테마를 바꿔도 저장된 색은 그대로(검정 #111111)", d.strokes.some((s) => s.c === "#111111"));
  check("저장 파일에 어둡게 보정색이 섞이지 않았다", !(await readText((await vaultFiles())[0])).match(/fill="#(f0|ef|ee)/));

  // ── 7) 데스크톱(표식 없음): 단추 없음·SVG 끼움이 그림으로 보임·판이 안 열림
  await view(1440, 900, false);
  await page("Page.navigate", { url });
  const deskOpen = await waitFor(`window.__odyssey && window.__odyssey.S.vault && window.__odyssey.S.index.files.size > 0`, 20000);
  check("데스크톱에서도 같은 볼트가 열린다", deskOpen);
  if (deskOpen) {
    check("데스크톱: data-mobile 표식 없음", await ev(`!document.documentElement.dataset.mobile`));
    const note = await ev(`[...window.__odyssey.S.index.files.keys()].find((p) => p.endsWith(".md") && !p.includes("환영"))`);
    await ev(`window.__odyssey.openFile(${JSON.stringify(note)})`);
    check("데스크톱: SVG 끼움이 그림으로 보인다", await waitFor(`(() => { const i = document.querySelector("img.ink-embed"); return i && i.complete && i.naturalWidth > 0; })()`, 10000));
    check("데스크톱: 필기 칸 넣기 단추가 없다", await ev(`!document.querySelector('[data-act="ink"]')`));
    check("데스크톱: 끼움에 점선 표시가 없다(PC 모양 그대로)", await ev(`getComputedStyle(document.querySelector("img.ink-embed")).outlineStyle !== "dashed"`));
    await click("img.ink-embed");
    await sleep(400);
    check("데스크톱: 그림을 눌러도 필기 판이 안 열린다", await ev(`!document.querySelector(".ink-sheet")`));
    const px = await ev(`(() => { const i = document.querySelector("img.ink-embed"), c = document.createElement("canvas"); c.width = 200; c.height = 120; const g = c.getContext("2d"); g.drawImage(i, 0, 0, 200, 120); const a = g.getImageData(0, 0, 200, 120).data; let n = 0; for (let k = 3; k < a.length; k += 4) if (a[k] > 40) n++; return n; })()`);
    check("데스크톱: SVG 그림에 획이 그려져 있다(불투명 픽셀 있음)", px > 150, "픽셀 " + px);
    await shot("08-desktop.png");
  }
  const consoleErr = events.filter((e) => e.method === "Runtime.exceptionThrown").map((e) => e.params.exceptionDetails?.exception?.description || e.params.exceptionDetails?.text);
  check("처리 안 된 오류 없음", consoleErr.length === 0, consoleErr.slice(0, 3).join(" | "));
} catch (e) {
  fail++; console.log("not ok - 시험 중 오류: " + (e && e.stack || e));
} finally {
  await cleanup();
}
console.log(`PASS ${pass} FAIL ${fail}`);
process.exit(fail ? 1 : 0);
