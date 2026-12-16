// R0714 상태 기억 화면 시험 — 상태를 바꾸고 → 다시 열고(새로 고침) → 같은 상태인지 본다.
// 사용: node restore_screen.mjs <앱 주소> <Edge 경로> <캡처 폴더>
// 브라우저 안 새 볼트(빈 프로필, 지어낸 노트)만 쓴다 — 사용자 볼트·서버는 건드리지 않는다.
import { mkdirSync } from "node:fs";
import { launchEdge } from "./cdp.mjs";

const [url, edge, outDir] = process.argv.slice(2);
if (!url || !edge || !outDir) { console.log("사용: node restore_screen.mjs <앱 주소> <Edge 경로> <캡처 폴더>"); process.exit(2); }
mkdirSync(outDir, { recursive: true });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let pass = 0, fail = 0;
function check(name, ok, detail = "") {
  if (ok) { pass++; console.log("ok - " + name); } else { fail++; console.log("not ok - " + name + (detail ? " — " + detail : "")); }
}

const cdp = launchEdge(edge, { profilePrefix: "odyssey-restore-profile-", outDir, logMax: 4000, timeout: 20000 });
const { page, ev, waitFor, cleanup, connect } = cdp;
const S = "window.__odyssey.S";
const LONG = "# 긴 노트\n\n" + Array.from({ length: 220 }, (_, i) => `${i + 1}번째 문단입니다. 스크롤 기억 시험용으로 지어낸 글이에요.\n`).join("\n");
const reopen = async () => { // 배치 저장(800ms 늦춤)을 기다린 뒤 새로 고침 — 앱을 끄고 다시 켠 것과 같다(같은 프로필·같은 IndexedDB)
  await sleep(1600);
  await page("Page.reload");
  await waitFor(`document.querySelector(".shell") && window.__odyssey?.S?.vault`, 15000);
  await sleep(700);
};
const view = () => ev(`(() => { const S = ${S}; const t = S.ws.tabs[S.ws.active]; return { active: t && t.path, tabs: S.ws.tabs.map((x) => x.path), top: Math.round(S.view?.scrollEl?.scrollTop ?? -1), side: S.ws.side, dialogs: document.querySelectorAll(".dialog").length, vault: S.meta && S.meta.name }; })()`);

try {
  await connect();
  await page("Runtime.enable"); await page("Page.enable");
  await page("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await page("Page.navigate", { url });
  check("시작 화면이 뜬다", await waitFor(`document.querySelector(".start")`));
  await ev(`[...document.querySelectorAll(".start .btn")].find((b) => b.textContent.includes("브라우저 안에 새 볼트"))?.click()`);
  await waitFor(`document.querySelector(".dialog .btn.primary")`);
  await ev(`document.querySelector(".dialog input").value = "기억시험"; true`);
  await ev(`document.querySelector(".dialog .btn.primary").click()`);
  check("볼트가 열린다", await waitFor(`document.querySelector(".shell .doc-title")`));
  await ev(`(async () => { const O = window.__odyssey; await O.S.vault.writeText("긴노트.md", ${JSON.stringify(LONG)}); await O.S.vault.writeText("짧은노트.md", "# 짧은 노트\\n\\n한 줄\\n"); await O.S.vault.writeText("곧없어질노트.md", "# 곧 없어질 노트\\n\\n본문\\n"); await O.refreshFiles(); return true; })()`);

  // 1) 상태 만들기: 탭 셋, 긴 노트를 700px 까지 내려 두고, 왼쪽 판을 '찾기'로
  await ev(`(async () => { const O = window.__odyssey; await O.openFile("짧은노트.md", { newTab: true }); await O.openFile("곧없어질노트.md", { newTab: true }); await O.openFile("긴노트.md", { newTab: true }); return true; })()`);
  check("긴 노트가 열렸다", await waitFor(`${S}.view?.path === "긴노트.md" && ${S}.view.scrollEl`));
  await sleep(500);
  await ev(`(() => { const el = ${S}.view.scrollEl; el.scrollTop = 700; return el.scrollTop; })()`);
  const set1 = await ev(`${S}.view.scrollEl.scrollTop`);
  check("긴 노트를 아래로 내렸다(시험 준비)", set1 > 600, String(set1));
  await ev(`document.querySelector('.side-tabs .ib[data-view="search"]')?.click(); true`);
  await sleep(300);
  const before = await view();

  // 2) 다시 열기 → 같은 볼트·같은 탭·같은 스크롤·같은 왼쪽 판
  await reopen();
  const a = await view();
  check("다시 열면 같은 볼트가 자동으로 열린다", a.vault === "기억시험" && a.dialogs === 0, JSON.stringify(a));
  check("열어 둔 탭 목록이 그대로다(홈 탭 하나만 더)", JSON.stringify(a.tabs.filter((p) => p !== "::home")) === JSON.stringify(before.tabs.filter((p) => p !== "::home")), JSON.stringify(a.tabs));
  check("마지막으로 보던 탭(긴 노트)이 열린다 — 홈이 아니다", a.active === "긴노트.md", a.active);
  await waitFor(`${S}.view?.scrollEl && Math.abs(${S}.view.scrollEl.scrollTop - ${set1}) <= 2`, 4000);
  const a2 = await view();
  check("스크롤 자리가 그대로다", Math.abs(a2.top - set1) <= 2, `${a2.top} / ${set1}`);
  check("왼쪽 판(찾기)이 그대로다", a2.side === before.side && before.side === "search", `${before.side} → ${a2.side}`);

  // 3) 다른 탭으로 옮기고 다시 열기 → 그 탭
  await ev(`window.__odyssey.openFile("짧은노트.md").then(() => true)`);
  await waitFor(`${S}.view?.path === "짧은노트.md"`);
  await reopen();
  check("탭을 옮겼다가 다시 열면 그 탭(짧은 노트)", (await view()).active === "짧은노트.md");

  // 4) 보던 노트가 없어졌으면 조용히 홈으로(오류 창·빈 화면 없음)
  await ev(`window.__odyssey.openFile("곧없어질노트.md").then(() => true)`);
  await waitFor(`${S}.view?.path === "곧없어질노트.md"`);
  await sleep(300);
  await ev(`(async () => { await ${S}.vault.remove("곧없어질노트.md"); return true; })()`);
  await reopen();
  const g = await view();
  check("보던 노트가 없어졌으면 홈으로 열린다", g.active === "::home" && !g.tabs.includes("곧없어질노트.md"), JSON.stringify(g));
  check("그때 오류 창이 없다", g.dialogs === 0 && (await ev(`document.querySelectorAll(".otoast-error, .badge.err").length`)) === 0);
  check("홈 화면이 그려진다", await waitFor(`document.querySelector(".home-view")`));

  // 5) 처음 쓰는 볼트(저장된 배치가 없음)는 환영 노트로
  await ev(`(async () => { const K = await import("./js/storage.js"); await K.kvDel("vaults", ${S}.meta.id).catch(() => {}); localStorage.removeItem("odyssey.lastVault"); return true; })()`);
  await page("Page.reload");
  check("마지막 볼트 기록이 없으면 시작 화면", await waitFor(`document.querySelector(".start")`, 10000));
} catch (e) {
  fail++; console.log("not ok - 시험이 중간에 죽음 — " + (e && e.stack || e));
} finally {
  await cleanup();
}
console.log(`PASS ${pass} FAIL ${fail}`);
process.exit(fail ? 1 : 0);
