// 에뮬레이터(안드로이드, x86_64)에서 필기 칸을 실제 S펜 입력(adb input stylus)·CDP 펜 주입으로 시험한다(사용자 2026-12-01).
// 사용: APK=<apk> OUT=<캡처 폴더> node tests/android/ink_emu.mjs   (에뮬레이터가 떠 있어야 한다 — docs/설계도.md '필기 칸' 의 시험 방법)
// 지어낸 앱 폴더 볼트만 쓴다 — 진짜 볼트·동기화 서버는 열지 않는다.
import { launch, sleep, sh, adb, webviewBounds, shot, makeReport } from "./emu_lib.mjs";
const PKG = "app.odyssey.notes", OUT = process.env.OUT || "/tmp/ink-emu";
const R = makeReport(), check = R.check;
const stop = (m) => { console.log("not ok - " + m); process.exit(1); };

if (process.env.APK) adb("install", "-r", process.env.APK);
let a = await launch(PKG, { clear: true });
try {
  async function openToday() {
    await a.waitFor(`document.querySelector(".start .btn") || document.querySelector(".shell")`, 40000);
    if (await a.ev(`!!document.querySelector(".start .btn")`)) await a.clickText(".start .btn", "앱 폴더에 볼트 열기");
    check("볼트가 열린다", await a.waitFor(`document.querySelector(".shell")`, 40000));
    await sleep(2500);
    await a.click('.ribbon .ib[data-act="home"]'); await a.waitFor(`document.querySelector(".pill")`, 15000);
    await a.clickText(".pill", "오늘 페이지");
    check("오늘 페이지가 열린다", await a.waitFor(`document.querySelector(".cm-editor")`, 20000));
    await sleep(1500);
  }
  await openToday();
  const info = JSON.parse(await a.ev(`JSON.stringify({ mobile: document.documentElement.dataset.mobile, dpr: devicePixelRatio, w: innerWidth, h: innerHeight })`));
  console.log("화면 " + JSON.stringify(info));
  const dpr = info.dpr;

  // ── 도우미
  const wb = () => webviewBounds();
  const rectOf = async (sel) => JSON.parse(await a.ev(`JSON.stringify((() => { const r = document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; })())`));
  /** 화면 픽셀(adb) ← 웹 CSS 좌표 */
  let W0 = null;
  const px = (cx, cy) => [Math.round(W0[0] + cx * dpr), Math.round(W0[1] + cy * dpr)];
  /** 실제 S펜 입력: 점들을 잇는 한 획(adb input stylus motionevent) */
  const stylusPath = (pts) => {
    const cmds = pts.map(([x, y], i) => { const [sx, sy] = px(x, y); return `input stylus motionevent ${i === 0 ? "DOWN" : i === pts.length - 1 ? "UP" : "MOVE"} ${sx} ${sy}`; });
    sh(cmds.join("; "));
  };
  const stylusSwipe = (x0, y0, x1, y1, ms = 400) => { const [sx0, sy0] = px(x0, y0), [sx1, sy1] = px(x1, y1); sh(`input stylus swipe ${sx0} ${sy0} ${sx1} ${sy1} ${ms}`); };
  const paths = () => a.ev(`document.querySelectorAll(".ink-board path").length`);
  const pressTool = (label) => a.ev(`(() => { const b = [...document.querySelectorAll(".ink-sheet .ink-btn")].find((x) => x.textContent.trim() === ${JSON.stringify(label)}); if (!b || b.disabled) return false; b.click(); return true; })()`);
  const swatch = (n) => a.ev(`(() => { const b = document.querySelectorAll(".ink-sheet .ink-swatch")[${n}]; if (!b) return false; b.click(); return true; })()`);
  const sizeBtn = (n) => a.ev(`document.querySelectorAll(".ink-sheet .ink-size")[${n}].click()`);
  const svgFiles = async () => JSON.parse(await a.ev(`JSON.stringify([...window.__odyssey.S.index.files.keys()].filter((p) => p.endsWith(".svg")))`));
  const savedInk = async () => {
    const f = await svgFiles(); if (!f.length) return null;
    const j = await a.ev(`(async () => { const { svgToInk } = await import(new URL("js/ink.js", location.href).href); const t = new TextDecoder().decode(await window.__odyssey.S.vault.read(${JSON.stringify(f[0])})); const d = svgToInk(t); return JSON.stringify({ path: ${JSON.stringify(f[0])}, bytes: t.length, h: d.h, strokes: d.strokes }); })()`);
    return JSON.parse(j);
  };
  const logEvents = () => a.ev(`(() => { window.__plog = []; const b = document.querySelector(".ink-board"); for (const t of ["pointerdown", "pointermove", "pointerup", "pointercancel"]) b.addEventListener(t, (e) => window.__plog.push([t, e.pointerType, +e.pressure.toFixed(2), e.buttons]), true); return true; })()`);
  const events = async () => JSON.parse(await a.ev(`JSON.stringify(window.__plog)`));

  // ── 1) 필기 판 열기
  await a.click('.tabbar .ib[data-act="ink"]');
  check("필기 판이 열린다", await a.waitFor(`document.querySelector(".ink-sheet .ink-board")`));
  await sleep(600);
  W0 = wb();
  shot(OUT, "01-sheet-empty.png");
  const [bl, bt, bw, bh] = await rectOf(".ink-board");
  console.log("칸 " + JSON.stringify([bl, bt, bw, bh]) + " 웹뷰 " + JSON.stringify(W0));
  const X = (v) => bl + bw * v, Y = (v) => bt + bh * v;
  await logEvents();

  // ── 2) 실제 S펜(adb stylus): 볼펜 파랑 — 물결 한 획
  await swatch(1);
  stylusPath(Array.from({ length: 14 }, (_, i) => [X(0.08 + i * 0.06), Y(0.2 + 0.07 * Math.sin(i / 1.6))]));
  await sleep(500);
  const ev1 = await events();
  check("안드로이드가 스타일러스를 pointerType 'pen' 으로 넘긴다", ev1.length > 4 && ev1.every((e) => e[1] === "pen"), JSON.stringify(ev1.slice(0, 3)));
  check("스타일러스 획이 pointercancel 없이 끝난다", !ev1.some((e) => e[0] === "pointercancel"), JSON.stringify(ev1.filter((e) => e[0] === "pointercancel").length));
  check("물결 획이 생겼다", (await paths()) === 1, String(await paths()));

  // ── 3) 호버 없이 시작한 세로 획(전엔 touch-action pan-y 때문에 pointercancel 로 끊겼다)
  await sleep(2500);
  await a.ev(`window.__plog = []; true`);
  stylusSwipe(X(0.15), Y(0.35), X(0.17), Y(0.95), 600);
  await sleep(700);
  const ev2 = await events();
  check("호버 없이 시작한 세로 획도 안 끊긴다(pointercancel 0)", ev2.length > 4 && !ev2.some((e) => e[0] === "pointercancel"), JSON.stringify(ev2.slice(-3)));
  check("세로 획이 하나 더 생겼다", (await paths()) === 2, String(await paths()));

  // ── 4) 형광펜 노랑(실제 S펜 가로 긋기), 연필 초록
  await pressTool("형광펜"); await sizeBtn(2);
  stylusSwipe(X(0.22), Y(0.2), X(0.8), Y(0.21), 500); // 왼쪽 가장자리에서 시작하면 안드로이드 뒤로 가기 몸짓이 앱을 닫는다
  await sleep(500);
  await pressTool("연필"); await swatch(3); await sizeBtn(1);
  stylusPath(Array.from({ length: 10 }, (_, i) => [X(0.3 + i * 0.06), Y(0.5 + 0.03 * Math.cos(i))]));
  await sleep(500);
  check("형광펜·연필 획이 더해졌다(획 4)", (await paths()) === 4, String(await paths()));

  // ── 5) 필압·기울기: CDP 가 WebView 에 펜 입력을 직접 주입(필압 0.1→1 상승, 기울기 40°) — 붓펜 빨강
  await pressTool("붓펜"); await swatch(2); await sizeBtn(2);
  const cdpPen = (type, x, y, force, o = {}) => a.cdp("Input.dispatchMouseEvent", { type, x, y, button: type === "mouseMoved" && !o.down ? "none" : (o.buttons === 2 ? "right" : "left"), buttons: type === "mouseReleased" ? 0 : (o.buttons ?? 1), clickCount: type === "mouseMoved" ? 0 : 1, force, tiltX: o.tiltX ?? 0, pointerType: "pen" });
  await cdpPen("mouseMoved", X(0.1), Y(0.7), 0);
  await cdpPen("mousePressed", X(0.1), Y(0.7), 0.1, { tiltX: 40 });
  for (let i = 1; i <= 24; i++) await cdpPen("mouseMoved", X(0.1 + i * 0.033), Y(0.7 + 0.04 * Math.sin(i / 3)), 0.1 + 0.9 * i / 24, { down: true, tiltX: 40 });
  await cdpPen("mouseReleased", X(0.9), Y(0.7), 0);
  await sleep(400);
  check("CDP 펜 획(붓펜)이 더해졌다", (await paths()) === 5, String(await paths()));
  await shot(OUT, "02-pens.png");

  // ── 6) 저장: 자동 저장 뒤 파일·획 자료 확인
  await sleep(1500);
  let ink = await savedInk();
  check("자동 저장돼 attachments/필기-….svg 가 볼트에 생겼다", !!ink && /^attachments\/필기-\d{8}-\d{6}\.svg$/.test(ink.path), ink && ink.path);
  check("저장된 획 5개·펜 종류 넷(볼펜·형광펜·연필·붓펜)", !!ink && ink.strokes.length === 5 && new Set(ink.strokes.map((s) => s.t)).size === 4, ink && JSON.stringify(ink.strokes.map((s) => s.t)));
  const fountain = ink && ink.strokes.find((s) => s.t === "fountain");
  const prs = fountain ? fountain.p.map((q) => q[2]) : [];
  check("붓펜 필압이 0.1 근처에서 1 근처로 올라간 채 저장", prs.length > 10 && prs[0] < 0.3 && prs[prs.length - 1] > 0.8, JSON.stringify(prs.slice(0, 3)) + "…" + JSON.stringify(prs.slice(-2)));
  check("기울기(tx)가 저장됐다", !!fountain && fountain.p.some((q) => Math.abs(q[3] || 0) > 20), fountain && JSON.stringify(fountain.p[5]));
  const ball = ink && ink.strokes.find((s) => s.t === "ball");
  check("실제 S펜 볼펜 획은 필압 1(adb input 은 고정 필압)로 저장", !!ball && ball.p.every((q) => q[2] === 1), ball && JSON.stringify(ball.p.slice(0, 2)));

  // ── 7) 지우개: 획 지우개 도구 + 실제 S펜으로 물결 획 가로지르기
  await pressTool("지우개");
  stylusSwipe(X(0.2), Y(0.12), X(0.2), Y(0.3), 300);
  await sleep(500);
  check("지우개 도구 + S펜으로 닿은 획이 지워진다(물결·세로)", (await paths()) < 5, String(await paths()));
  const afterErase = await paths();
  await a.click('.ink-sheet .ink-btn[aria-label="되돌리기"]'); await sleep(300);
  check("되돌리기로 지운 획이 돌아온다", (await paths()) === afterErase + 1 || (await paths()) === 5, `${afterErase} → ${await paths()}`);

  // ── 8) 펜 단추 지우개(CDP 가 buttons 2 를 펜으로 주입) — 실제 S9 단추는 기기 확인 항목
  await pressTool("볼펜");
  const before = await paths();
  await cdpPen("mouseMoved", X(0.5), Y(0.75), 0);
  await cdpPen("mousePressed", X(0.45), Y(0.7), 0.5, { buttons: 2 });
  for (let i = 1; i <= 8; i++) await cdpPen("mouseMoved", X(0.45 + i * 0.03), Y(0.7), 0.5, { down: true, buttons: 2 });
  await cdpPen("mouseReleased", X(0.7), Y(0.7), 0);
  await sleep(400);
  const after = await paths();
  console.log("펜 단추(buttons 2) 지우기: " + before + " → " + after);
  check("펜 단추를 누른 채 지나가면 지워진다(CDP 주입)", after < before, `${before} → ${after}`);

  // ── 9) 손가락(실제 터치): 안 그리고 칸을 굴린다
  for (let i = 0; i < 5; i++) await a.click('.ink-sheet .ink-btn[aria-label="아래로 칸 늘리기"]');
  await sleep(1500); // 펜이 가까운 1.2초는 손바닥으로 무시
  await a.ev(`document.querySelector(".ink-scroll").scrollTop = 0`);
  const pc = await paths();
  const [fx, fy0] = px(X(0.5), Y(0.2)), [, fy1] = px(X(0.5), Y(0.02));
  sh(`input swipe ${fx} ${fy0 + 400} ${fx} ${fy0 - 300} 400`);
  await sleep(900);
  const st = await a.ev(`document.querySelector(".ink-scroll").scrollTop`);
  check("손가락 밀기로 칸이 굴러간다(직접 굴리기)", st > 100, "scrollTop=" + st);
  check("손가락은 그리지 않는다", (await paths()) === pc, `${pc} → ${await paths()}`);
  await a.ev(`document.querySelector(".ink-scroll").scrollTop = 0`);
  await sleep(300);
  shot(OUT, "03-drawn.png");

  // ── 10) 완료 → 노트에 끼워짐
  await sleep(800);
  await a.clickText(".ink-sheet .ink-btn", "완료");
  check("완료로 판이 닫힌다", await a.waitFor(`!document.querySelector(".ink-sheet")`, 8000));
  ink = await savedInk();
  const nStrokes = ink ? ink.strokes.length : -1;
  const embedPath = ink && ink.path;
  check("노트에 필기 SVG 가 이미지로 끼워져 보인다", await a.waitFor(`(() => { const i = document.querySelector("img.ink-embed"); return !!i && i.complete && i.naturalWidth > 0; })()`, 15000));
  await a.ev(`document.querySelector("img.ink-embed").scrollIntoView({ block: "center" })`);
  await sleep(600);
  shot(OUT, "04-embedded.png");
  console.log("저장된 획 수 " + nStrokes + ", 파일 " + embedPath + ", SVG " + (ink && ink.bytes) + "자");
  check("파일이 볼트에 하나 있고 노트 본문이 그 이름을 가리킨다", (await svgFiles()).length === 1 && (await a.ev(`[...window.__odyssey.S.docs.values()].some((d) => d.text.includes(${JSON.stringify(embedPath.split("/").pop())}))`)));
  await sleep(2500); // 노트 저장(디스크)
  check("화면 오류(예외) 0(저장까지)", a.errs.length === 0, a.errs.slice(0, 3).join(" | "));
  a.close();

  // ── 11) 앱 재시작 → 다시 보임 → 이어 쓰기
  sh(`am force-stop ${PKG}`);
  await sleep(1500);
  a = await launch(PKG, { clear: false });
  await openToday();
  check("재시작 뒤에도 노트에 필기가 보인다", await a.waitFor(`(() => { const i = document.querySelector("img.ink-embed"); return !!i && i.complete && i.naturalWidth > 0; })()`, 20000));
  await a.ev(`document.querySelector("img.ink-embed").scrollIntoView({ block: "center" })`);
  await sleep(600);
  shot(OUT, "05-after-restart.png");
  // 실제 터치로 끼움을 눌러 판을 다시 연다
  W0 = wb();
  const ir = await rectOf("img.ink-embed");
  const [tx, ty] = px(ir[0] + ir[2] / 2, ir[1] + ir[3] / 2);
  sh(`input tap ${tx} ${ty}`);
  check("끼움을 누르면 필기 판이 다시 열려 이어 쓸 수 있다", await a.waitFor(`document.querySelector(".ink-sheet .ink-board")`, 10000));
  await sleep(700);
  check("열린 판에 저장된 획이 그대로 있다", (await paths()) === nStrokes, `${await paths()} / ${nStrokes}`);
  const [cl, ct, cw, ch] = await rectOf(".ink-board");
  await logEvents();
  await pressTool("볼펜"); await swatch(0); await sizeBtn(1);
  W0 = wb();
  const cx = (v) => cl + cw * v;
  stylusPath(Array.from({ length: 12 }, (_, i) => [cx(0.55 + i * 0.03), ct + 190 - 12 * Math.sin(i / 2)])); // 칸이 늘어 길다 — 화면에 보이는 위쪽에 쓴다
  await sleep(600);
  check("이어서 쓴 획이 더해졌다", (await paths()) === nStrokes + 1, `${await paths()} / ${nStrokes + 1}`);
  shot(OUT, "06-continued.png");
  await sleep(1200);
  await a.clickText(".ink-sheet .ink-btn", "완료");
  await a.waitFor(`!document.querySelector(".ink-sheet")`, 8000);
  ink = await savedInk();
  check("같은 파일에 이어 저장됐다(획 +1, 파일 하나)", !!ink && ink.path === embedPath && ink.strokes.length === nStrokes + 1 && (await svgFiles()).length === 1, ink && `${ink.path} ${ink.strokes.length}`);
  await sleep(600);
  shot(OUT, "07-after-continue.png");
  check("화면 오류(예외) 0(재시작 뒤)", a.errs.length === 0, a.errs.slice(0, 3).join(" | "));
  a.close();
} catch (e) {
  console.log("not ok - 구동 중 오류: " + (e && e.stack || e));
  try { shot(OUT, "zz-error.png"); } catch { /* 무시 */ }
  process.exitCode = 1;
}
process.exit(R.done() ? 1 : (process.exitCode || 0));
