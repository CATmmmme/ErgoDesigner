// 찾은 글 강조(R0745) 허브 화면 시험 — 헤드리스 크롬에 합성 쪽을 띄워 js/findmark.js 의 markPage·markList·selectInField 가
// (1) 긴 쪽의 깊은 일치를 가운데(±15%)로 굴리고 모든 일치를 칠하는지 (2) 메모칸(textarea)의 일치를 가운데로 굴리고 선택하는지
// (3) 편집·Esc 에 칠을 거두는지를 어둡게·밝게로 잰다. 합성 글만 쓴다.
// 사용: node tests/web/findmark_screen_check.mjs <크롬 경로> <캡처 폴더>
import { readFileSync } from "node:fs";
import { launch } from "./harness.mjs";
import { sleep } from "./cdp.mjs";

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/findmark_screen_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const PAGE = `<!doctype html><html lang="ko"><head><meta charset="utf-8"><link rel="stylesheet" href="/css/app.css"><style>
body{margin:0;background:var(--bg,#111);color:var(--fg,#ddd);font:14px system-ui} #pg{height:600px;overflow:auto;border:1px solid #555;margin:10px} #pg p{margin:0 0 14px;padding:0 10px}
#memo{display:block;width:400px;height:240px;margin:10px;font:14px/20px system-ui} #list div{padding:4px 10px}</style></head><body>
<div id="pg"></div><textarea id="memo"></textarea><div id="list"><div>축 지름 검토</div><div>베어링 메모</div></div>
<script type="module">
import * as F from "/js/findmark.js"; window.F = F;
const pg = document.getElementById("pg");
pg.innerHTML = Array.from({ length: 120 }, (_, i) => i === 90 ? "<p>비틀림강성 검토 — 비틀림강성이 부족하면 Shaft 공진이 난다.</p>" : "<p>" + i + "번째 문단 — 베어링 하중과 수명 계산 메모. 지어낸 글이다.</p>").join("");
document.getElementById("memo").value = Array.from({ length: 60 }, (_, i) => i === 45 ? "비틀림강성 메모 줄" : i + "번째 줄").join("\\n");
window.__ready = true;
</script></body></html>`;
const route = async (req, res) => {
  if (new URL(req.url, "http://x").pathname !== "/__findmark.html") return false;
  res.writeHead(200, { "content-type": "text/html; charset=utf-8" }); res.end(PAGE); return true;
};
const { A, base, check, results, close } = await launch(chrome, outDir, { only: true, route, profilePrefix: "ergo-hub-findmark-" });
const { send, ev, shot, waitFor } = A;
try {
  await send("Emulation.setDeviceMetricsOverride", { width: 900, height: 1000, deviceScaleFactor: 1, mobile: false });
  await send("Page.navigate", { url: base + "__findmark.html" });
  check("합성 쪽이 뜸", await waitFor("window.__ready === true", 8000));
  for (const theme of ["dark", "light"]) {
    await ev(`(document.documentElement.setAttribute("data-theme", ${JSON.stringify(theme)}), true)`);
    await ev(`(document.getElementById("pg").scrollTop = 0, true)`);
    check(`${theme}: markPage 가 칠함`, await ev(`F.markPage(document.getElementById("pg"), "비틀림강성 shaft")`));
    await sleep(150);
    const m = await ev(`(() => { const now = [...CSS.highlights.get("ergo-find-now")][0], all = [...CSS.highlights.get("ergo-find")]; const b = document.getElementById("pg").getBoundingClientRect(), r = now.getBoundingClientRect(); return { all: all.length, text: now.toString(), y: (r.top + r.height / 2 - b.top) / b.height, top: document.getElementById("pg").scrollTop }; })()`);
    check(`${theme}: 모든 일치(셋)를 칠함`, m.all === 3 && m.text === "비틀림강성", JSON.stringify(m));
    check(`${theme}: 깊은 일치가 가운데 ±15%`, Math.abs(m.y - 0.5) <= 0.15 && m.top > 500, JSON.stringify(m));
    await shot(`hub-find-${theme}.png`);
    await send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    check(`${theme}: Esc 가 칠을 거둠`, await waitFor(`!CSS.highlights.get("ergo-find-now")`, 2000));
    // 메모칸: 글자 칠 대신 첫 일치를 선택하고 칸 안에서 가운데로
    const sel = await ev(`(() => { const t = document.getElementById("memo"); t.scrollTop = 0; const ok = F.selectInField(t, F.termsOf("비틀림강성")); const lh = 20; const y = ((45 * lh + lh / 2) - t.scrollTop) / t.clientHeight; return { ok, sel: t.value.slice(t.selectionStart, t.selectionEnd), y }; })()`);
    check(`${theme}: 메모칸 첫 일치를 선택·가운데 ±15%`, sel.ok && sel.sel === "비틀림강성" && Math.abs(sel.y - 0.5) <= 0.15, JSON.stringify(sel));
    // 목록: 거른 줄 안의 낱말을 칠하고, 일치 없는 검색어는 아무 일도 안 한다
    await ev(`(F.markList(document.getElementById("list"), "지름"), true)`);
    check(`${theme}: 목록 칠(지름)`, await ev(`[...CSS.highlights.get("ergo-find-list")].map((r) => r.toString()).join() === "지름"`));
    // 결함 7: 쪽 칠(markPage)과 목록 칠(markList)이 서로 지우지 않는다
    await ev(`(document.getElementById("pg").scrollTop = 0, F.markPage(document.getElementById("pg"), "shaft"), true)`);
    const both = await ev(`({ page: [...CSS.highlights.get("ergo-find")].map((r) => r.toString()).join(), now: !!CSS.highlights.get("ergo-find-now"), list: [...(CSS.highlights.get("ergo-find-list") || [])].map((r) => r.toString()).join() })`);
    check(`${theme}: 쪽 칠을 해도 목록 칠이 남음`, both.page === "Shaft" && both.list === "지름", JSON.stringify(both));
    await ev(`(F.markList(document.getElementById("list"), "베어링"), true)`);
    const both2 = await ev(`({ page: [...CSS.highlights.get("ergo-find")].map((r) => r.toString()).join(), list: [...CSS.highlights.get("ergo-find-list")].map((r) => r.toString()).join() })`);
    check(`${theme}: 목록 칠을 다시 해도 쪽 칠이 남음`, both2.page === "Shaft" && both2.list === "베어링", JSON.stringify(both2));
    await send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    check(`${theme}: Esc 는 쪽 칠만 거두고 목록 칠은 찾기칸 몫`, await waitFor(`!CSS.highlights.get("ergo-find")`, 2000) && await ev(`!!CSS.highlights.get("ergo-find-list")`));
    await ev(`(F.markList(document.getElementById("list"), ""), true)`);
    check(`${theme}: 빈 검색어는 목록 칠을 거둠`, await ev(`!CSS.highlights.get("ergo-find-list")`));
    check(`${theme}: 일치 없는 검색어는 false·오류 없음`, (await ev(`F.markPage(document.getElementById("pg"), "없는낱말zzz")`)) === false);
  }
} catch (e) { check("시험 중 예외", false, e && e.stack || e); }
const { pass, fail } = results();
console.log(`\n${pass} 통과, ${fail} 실패`);
close();
process.exit(fail ? 1 : 0);
