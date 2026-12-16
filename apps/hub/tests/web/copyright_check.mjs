// 저작권 표시 화면 시험(R0670) — 버전 단추로 여는 정보 창(업데이트 내역 창)에 `© 2026 <이름>. 무상 사용 허락, 보증 없음.` 한 줄과 그 아래 남의 코드 고지 자리 한 줄(R0670 뒤이음)이 그 글자 그대로 있고,
// 어둡게·밝게 둘 다 읽히며(보조 글 토큰·명암비 4.5:1) 좁은 폭·글자 160% 에서도 안 잘리고 단추와 겹치지 않는다. 캡처는 `hub-<테마>.png`·`hub-notice-<테마>.png`.
// 저장소 정적 점검: LICENSE 첫 저작권자 줄 · `contributors`/`기여자` 표기 없음 · tauri.conf.json bundle.copyright · THIRD_PARTY_NOTICES.txt 머리 글.
// 사용: node tests/web/copyright_check.mjs <크롬 경로> <캡처 폴더>
import { readFileSync } from "node:fs";
import { join, dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { launch } from "./harness.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "../..");
const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/copyright_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const NOTICE = "© 2026 Moon. 무상 사용 허락, 보증 없음.";
const NOTICES_NOTE = "남의 코드 고지: 설치 폴더의 THIRD_PARTY_NOTICES.txt";
const BOOT_THEME = `(() => { const t = new URLSearchParams(location.search).get("theme"); if (!t) return; const set = () => document.documentElement && document.documentElement.setAttribute("data-theme", t); set(); new MutationObserver(set).observe(document, { childList: true }); })()`;
const T = await launch(chrome, outDir, { mocks: [] });
const { A, check, sleep } = T;
const { ev, shot, size } = A;
await A.send("Page.addScriptToEvaluateOnNewDocument", { source: BOOT_THEME });

/** 정보 창의 표시 글 줄(i 번째 .copy-note: 0 저작권, 1 고지 자리) — 글자·잘림·겹침·명암비를 한 번에 잰다 */
const probe = (i = 0) => ev(`(() => {
  const dlg = document.querySelector(".dialog"); const n = dlg && dlg.querySelectorAll(".copy-note")[${i}];
  if (!n) return null;
  const r = n.getBoundingClientRect(), d = dlg.getBoundingClientRect();
  const btn = dlg.querySelector(".df .btn").getBoundingClientRect();
  const hex = (v) => { const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(v.trim()); return m.slice(1).map((x) => parseInt(x, 16)); };
  const lum = (c) => { const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); }; return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]); };
  const fg = getComputedStyle(n).color.match(/[\\d.]+/g).map(Number);
  const root = getComputedStyle(document.documentElement);   // 판은 두 끝 색(--plate-a·--plate-b)의 그림 줄 — 둘 중 나쁜 쪽으로 잰다
  const a = lum(fg), ratio = Math.min(...["--plate-a", "--plate-b"].map((k) => { const b = lum(hex(root.getPropertyValue(k))); return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05); }));
  return { text: n.textContent, inside: r.left >= d.left - 0.5 && r.right <= d.right + 0.5 && r.top >= d.top - 0.5 && r.bottom <= d.bottom + 0.5,
    clipped: n.scrollWidth > n.clientWidth + 1, overlapBtn: r.bottom > btn.top + 0.5 && r.top < btn.bottom - 0.5,
    ratio, below: ${i} === 0 ? null : n.getBoundingClientRect().top >= dlg.querySelector(".copy-note").getBoundingClientRect().bottom - 0.5 };
})()`);
const close = async () => { await ev("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })), true"); await sleep(150); };

try {
  // ───────── 정적 점검
  const lic = readFileSync(join(root, "LICENSE"), "utf8");
  check("LICENSE: 첫 저작권자 줄이 `Copyright (c) 2026 Moon`", /^Copyright \(c\) 2026 Moon$/m.test(lic) && lic.startsWith("MIT License\n"), lic.split("\n").slice(0, 3).join("|"));
  check("LICENSE: 'contributors'·'기여자' 없음", !/contributors|기여자/i.test(lic));
  // 단독판 exe 버전 자원(src-tauri/tauri.conf.json bundle.copyright)은 걷었다(R0748). 지금 exe 는 디자이너 하나 — 껍데기 쪽은 저장소 루트 LICENSE 의 같은 저작권자 줄이 맡는다
  const rootLic = readFileSync(join(root, "../../LICENSE"), "utf8");
  check("저장소 루트 LICENSE: 첫 저작권자 줄이 `Copyright (c) 2026 Moon`(디자이너 exe 의 표시)", /^Copyright \(c\) 2026 Moon$/m.test(rootLic), rootLic.split("\n").slice(0, 3).join("|"));
  const tpn = readFileSync(join(root, "../../THIRD_PARTY_NOTICES.txt"), "utf8");
  check("THIRD_PARTY_NOTICES.txt: 머리에 표시 글이 그 글자 그대로", tpn.split("\n").slice(0, 5).includes(NOTICE), tpn.split("\n").slice(0, 3).join("|"));

  for (const theme of ["dark", "light"]) {
    const Q = theme === "light" ? "?theme=light" : "";
    await T.open(Q);
    // ───────── 머리 줄 버전 단추 → 업데이트 내역 창(conf_changelog 모의가 있으면 그 창이 열린다)
    const vbtn = await ev("(() => { const b = [...document.querySelectorAll('.head button')].find((x) => /^v\\d/.test(x.textContent)); if (b) b.click(); return !!b; })()");
    check(`${theme}: 머리 줄에 버전 단추가 있고 누르면 창이 열림`, vbtn && (await ev("!!document.querySelector('.dialog')")));
    await sleep(300);
    const p = await probe();
    check(`${theme}: 정보 창에 표시 글이 그 글자 그대로`, p && p.text === NOTICE, p && p.text);
    check(`${theme}: 표시 글이 창 안에 있고 잘리지 않으며 단추와 겹치지 않음`, p && p.inside && !p.clipped && !p.overlapBtn, JSON.stringify(p));
    check(`${theme}: 보조 글 명암비 4.5:1 이상(실측 ${p && p.ratio.toFixed(2)})`, p && p.ratio >= 4.5, p && p.ratio);
    await shot(`hub-${theme}`);
    const p2 = await probe(1);
    check(`${theme}: 정보 창에 고지 자리 글이 그 글자 그대로, 저작권 줄 아래에 있음`, p2 && p2.text === NOTICES_NOTE && p2.below, p2 && p2.text);
    check(`${theme}: 고지 자리 글이 창 안에 있고 잘리지 않으며 단추와 겹치지 않음`, p2 && p2.inside && !p2.clipped && !p2.overlapBtn, JSON.stringify(p2));
    check(`${theme}: 고지 자리 글 명암비 4.5:1 이상(실측 ${p2 && p2.ratio.toFixed(2)})`, p2 && p2.ratio >= 4.5, p2 && p2.ratio);
    await shot(`hub-notice-${theme}`);
    await close();

    // ───────── 좁은 폭·글자 160%
    await size(900, 600, 1);
    await T.fontScale(160);
    await ev("(() => { const b = [...document.querySelectorAll('.head button')].find((x) => /^v\\d/.test(x.textContent)); if (b) b.click(); })()");
    await sleep(300);
    const q = await probe();
    check(`${theme}: 900×600·글자 160% 에서도 표시 글이 안 잘리고 안 겹침`, q && q.text === NOTICE && q.inside && !q.clipped && !q.overlapBtn, JSON.stringify(q));
    const q2 = await probe(1);
    check(`${theme}: 900×600·글자 160% 에서도 고지 자리 글이 안 잘리고 안 겹침`, q2 && q2.text === NOTICES_NOTE && q2.inside && !q2.clipped && !q2.overlapBtn && q2.below, JSON.stringify(q2));
    await shot(`hub-${theme}-narrow`);
    await close();
    await size(1360, 860, 1);
  }
  const bad = await ev("(() => { const t = document.documentElement.outerHTML; return /contributors|기여자/i.test(t); })()");
  check("화면에 'contributors'·'기여자' 표기 없음", bad === false);
} catch (e) {
  check("시험이 예외 없이 끝남", false, e && e.stack || e);
} finally {
  await T.finish();
}
