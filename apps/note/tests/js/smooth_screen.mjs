// R0721 움직임 화면 시험 — 공용 토스트 연결·들어옴/나감 치움·줄인 움직임·탭 바꿈 빈 프레임 없음·상태줄 칸 재사용.
// 사용: node smooth_screen.mjs <앱 주소> <Edge 경로> <캡처 폴더>. 브라우저 안 새 볼트(지어낸 노트)만 쓴다.
import { mkdirSync } from "node:fs";
import { launchEdge } from "./cdp.mjs";

const [url, edge, outDir] = process.argv.slice(2);
if (!url || !edge || !outDir) { console.log("사용: node smooth_screen.mjs <앱 주소> <Edge 경로> <캡처 폴더>"); process.exit(2); }
mkdirSync(outDir, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let pass = 0, fail = 0;
const check = (name, ok, detail = "") => { if (ok) { pass++; console.log("ok - " + name); } else { fail++; console.log("not ok - " + name + (detail ? " — " + detail : "")); } };

const cdp = launchEdge(edge, { profilePrefix: "odyssey-smooth-profile-", outDir, logMax: 4000, timeout: 20000 });
const { page, ev, waitFor, cleanup, connect, shot } = cdp;
const S = "window.__odyssey.S";
const UI = `(await import("/js/ui.js"))`;

try {
  await connect();
  await page("Runtime.enable"); await page("Page.enable");
  await page("Emulation.setDeviceMetricsOverride", { width: 1200, height: 800, deviceScaleFactor: 1, mobile: false });
  await page("Page.navigate", { url });
  await waitFor(`document.querySelector(".start")`);
  await ev(`[...document.querySelectorAll(".start .btn")].find((b) => b.textContent.includes("브라우저 안에 새 볼트"))?.click()`);
  await waitFor(`document.querySelector(".dialog .btn.primary")`);
  await ev(`document.querySelector(".dialog input").value = "움직임시험"; true`);
  await ev(`document.querySelector(".dialog .btn.primary").click()`);
  check("볼트가 열린다", await waitFor(`document.querySelector(".shell .doc-title")`));
  await ev(`(async () => { const O = window.__odyssey; await O.S.vault.writeText("가.md", "# 가\\n\\n첫째 노트\\n"); await O.S.vault.writeText("나.md", "# 나\\n\\n둘째 노트\\n"); return true; })()`);

  // 1) 알림은 공용 토스트 하나
  await ev(`(async () => { const u = ${UI}; u.toast("저장했어요.", "ok"); u.toast("실패했어요.", "err"); return true; })()`);
  check("공용 토스트가 선다(.otoast, 옛 .toasts 없음)", await ev(`!!document.querySelector(".otoast-root .otoast.otoast-ok[data-motion=rise]") && !document.querySelector(".toasts, .toast")`));
  check("한 번에 하나 — 둘째는 줄 서기", await ev(`document.querySelectorAll(".otoast").length`) === 1);
  await ev(`document.querySelector(".otoast-x").click()`);
  await waitFor(`document.querySelector(".otoast-error")`, 2000);
  check("오류는 role=alert 이고 닫을 때까지 남는다", await ev(`document.querySelector(".otoast-error").getAttribute("role")`) === "alert");
  await ev(`document.querySelector(".otoast-x").click()`);
  await sleep(300);
  check("닫으면 나감 뒤 치워진다", await ev(`document.querySelectorAll(".otoast").length`) === 0);

  // 2) 대화상자: 들어옴 속성 → 나감 속성 → 치움
  await ev(`(async () => { const u = ${UI}; window.__p = u.dialog({ title: "움직임 확인", body: u.h("p", { text: "본문" }) }); return true; })()`);
  check("대화상자는 pop·뒤 막은 fade 로 들어온다", await ev(`document.querySelector(".overlay").dataset.motion === "fade" && document.querySelector(".dialog").dataset.motion === "pop"`));
  await ev(`document.getAnimations().forEach((a) => { a.pause(); a.currentTime = 100; })`);
  await shot("dialog-mid.png");
  await ev(`document.getAnimations().forEach((a) => a.play())`);
  await sleep(350);
  await ev(`document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }))`);
  check("닫으면 나가는 중 표시(data-state=leaving)", await ev(`document.querySelector(".dialog")?.dataset.state === "leaving"`));
  check("닫기 값은 바로 돌려준다(Esc → null)", await ev(`window.__p.then((v) => v === null)`));
  await sleep(450);
  check("나감이 끝나면 오버레이가 치워진다", await ev(`!document.querySelector(".overlay")`));

  // 3) 메뉴
  await ev(`(async () => { const u = ${UI}; u.contextMenu(300, 200, [{ label: "하나", run() {} }, { label: "둘", run() {} }]); return true; })()`);
  check("메뉴는 menu 움직임으로 들어온다", await ev(`document.querySelector(".menu")?.dataset.motion === "menu"`));
  await ev(`document.getAnimations().forEach((a) => { a.pause(); a.currentTime = 60; })`);
  await shot("menu-mid.png");
  await ev(`document.getAnimations().forEach((a) => a.play())`);
  await sleep(250);
  await ev(`(async () => { const u = ${UI}; u.closeMenu(); return true; })()`);
  check("메뉴는 닫으면 바로 치워진다(나가는 중인 .menu 가 남지 않음)", await ev(`!document.querySelector(".menu")`));

  // 4) 줄인 움직임: 확대·이동 없이 페이드만
  await page("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  await ev(`(async () => { const u = ${UI}; window.__p = u.dialog({ title: "줄인 움직임", body: u.h("p", { text: "본문" }) }); return true; })()`);
  check("줄인 움직임이면 pop 이 아니라 페이드 키프레임이다", await ev(`getComputedStyle(document.querySelector(".dialog")).animationName`) === "motion-fade-in");
  await ev(`document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }))`);
  await sleep(450);
  await page("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "no-preference" }] });

  // 5) 탭 바꿈은 즉시 — 빈 프레임 없음(옛 화면이 새 화면이 찰 때까지 남는다)
  await ev(`window.__odyssey.openFile("가.md", { newTab: true }).then(() => true)`);
  await waitFor(`${S}.view?.path === "가.md" && document.querySelector(".doc-title")`);
  await ev(`window.__odyssey.openFile("나.md", { newTab: true }).then(() => true)`);
  await waitFor(`${S}.view?.path === "나.md" && document.querySelector(".doc-title")`);
  const blanks = await ev(`new Promise((res) => {
    let blank = 0, frames = 0, stop = false;
    const tick = () => {
      const vs = [...document.querySelectorAll(".view-host .view")].filter((v) => !v.classList.contains("view-loading"));
      frames++; if (!vs.some((v) => v.children.length > 0)) blank++;
      if (!stop) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
    window.__odyssey.openFile("가.md").then(() => { setTimeout(() => { stop = true; res({ blank, frames, path: window.__odyssey.S.view.path, views: document.querySelectorAll(".view-host .view").length }); }, 300); });
  })`);
  check("탭을 바꾸는 동안 빈 프레임이 없다", blanks.blank === 0 && blanks.frames > 3, JSON.stringify(blanks));
  check("바꾼 뒤 옛 화면은 걷혔다(화면 하나)", blanks.path === "가.md" && blanks.views === 1, JSON.stringify(blanks));
  check("탭 바꿈 자체에는 전이·애니메이션이 없다", await ev(`document.querySelector(".view-host .view").getAnimations().length === 0`));

  // 6) 칸 접기: 나감 뒤 접힘 · 펴면 들어옴
  await ev(`document.querySelector('.ribbon [aria-label="왼쪽 칸 접기·펴기"]').click()`);
  check("왼쪽 칸을 접으면 먼저 나가는 중이다", await ev(`document.querySelector(".side").dataset.state === "leaving" && !document.querySelector(".shell").classList.contains("no-side")`));
  await sleep(450);
  check("나감 뒤 접힌다(no-side)·표시 속성은 걷힌다", await ev(`document.querySelector(".shell").classList.contains("no-side") && !document.querySelector(".side").dataset.state`));
  await ev(`document.querySelector('.ribbon [aria-label="왼쪽 칸 접기·펴기"]').click()`);
  check("펴면 옆에서 들어온다(slide-left)", await ev(`!document.querySelector(".shell").classList.contains("no-side") && document.querySelector(".side").dataset.motion === "slide-left"`));
  await sleep(450);
  check("들어온 뒤 속성이 걷힌다", await ev(`!document.querySelector(".side").dataset.motion`));

  // 7) 상태줄 칸을 다시 짓지 않는다
  const same = await ev(`(() => { const O = window.__odyssey; const b = document.querySelector(".status .st-sync"); O.updateStatus(); O.updateStatus(); return b === document.querySelector(".status .st-sync") && b.isConnected; })()`);
  check("updateStatus 를 거듭 불러도 동기화 단추를 새로 만들지 않는다", same);

  // 8) 단추 눌림: 공용 :active 가 켜져 있다(앱 규칙이 덮지 않는 단추)
  check("단추에 눌림 전이(transform)가 걸려 있다", await ev(`/transform/.test(getComputedStyle(document.querySelector(".st-sync")).transitionProperty) || /transform/.test(getComputedStyle(document.querySelector("button:not(.st-sync)")).transitionProperty)`));
  await shot("final-1200.png");
} catch (e) {
  fail++; console.log("not ok - 예외: " + (e && e.stack || e)); console.log(cdp.edgeLog().slice(-600));
} finally { await cleanup(); }
console.log(`PASS ${pass} FAIL ${fail}`);
process.exit(fail ? 1 : 0);
