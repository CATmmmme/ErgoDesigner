// 도면 수정 모의 — 화면 시험용으로 `dwg_edit_*` 명령만 같은 모양으로 흉내 낸다. 규칙(도면 판정·AutoCAD 로 고치기·결과 엑셀·규칙 파일·표 줄 글)은 Rust(drawbom-core)가 진짜고
// 여기는 폴더 이름에서 정한 가짜 도면 넷과 가장 단순한 요약·거르기만 만든다. 진짜와의 일치는 Rust 시험(원본 기대값 이식)과 윈도 실기 시험이 본다.
(() => {
  const H = window.__mock.handlers;
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const RESULTS = ["통과", "수정됨", "사람 확인 필요", "오류"];
  const PREVIEW = ["바꿈", "그대로", "새 형식", "오류"];
  const BAD = ["오류", "사람 확인 필요"];
  const COLUMNS = { 레이어: [["레이어 이름", "이름"], ["새 이름", "새_이름"], ["색 번호", "색"], ["선 종류", "선_종류"]], 글자: [["찾을 글자", "찾기"], ["바꿀 글자", "바꾸기"], ["일치", "일치"]] };
  const KINDS = [{ name: "저장 형식 바꾸기", section: "" }, { name: "레이어 정리", section: "레이어" }, { name: "글자 찾아 바꾸기", section: "글자" }];
  window.__rules = { 레이어: [["OLD-A", "NEW-A", "3", "Continuous"]], 글자: [["가", "나", "완전"], ["다", "라", "부분"]] };   // 규칙 파일 내용(구역 → 표 줄)
  window.__rules_unreadable = false;   // 시험이 켠다 — 규칙 파일을 못 읽음
  window.__acad = true;                // 시험이 끈다 — AutoCAD 없음
  window.__delay = 0;                  // 미리 보기·실행 지연(ms) — 진행 막대·잠금·중지 시험
  window.__dwg = [];                   // 호출 기록
  window.__opened = [];                // shell_open 한 경로
  window.__clip = window.__clip ?? null;
  const stops = new Set();
  const open0 = H.shell_open;
  H.shell_open = (a) => { window.__opened.push(a.path); return open0(a); };

  H.dwg_edit_meta = () => ({
    kinds: KINDS,
    rules: { 레이어: { columns: COLUMNS.레이어, info: "레이어 이름마다 새 이름·색 번호(1~255)·선 종류를 적습니다. 비운 칸은 바꾸지 않습니다. 새 이름의 레이어가 이미 있으면 그 레이어로 합칩니다." }, 글자: { columns: COLUMNS.글자, info: "완전 일치는 글자 전체가 찾을 글자와 같을 때, 부분 일치는 글자 안의 찾을 글자만 바꿉니다. 영문 대소문자는 구분하지 않습니다." } },
    paste_info: "엑셀에서 칸들을 복사해 [붙여넣기]하면 표 끝에 줄로 더합니다(열 순서는 표와 같게).",
    modes: ["완전", "부분"],
    help_title: "도면 수정 사용법",
    help: "1. ① 도면 폴더와 ② 결과 폴더를 [찾아보기]로 고르거나 줄에 끌어놓습니다.\n2. 작업 칸에서 할 일을 고릅니다.\n3. [규칙 편집…].\n4. [미리 보기].\n5. [실행].",
    bad: BAD,
  });

  const names = ["A동/배관.dwg", "A동/전기.dwg", "B동/기계.dwg", "B동/옛도면.dwg"];
  /** 지연 동안 진행을 알리고 중지를 본다 → 중지됐으면 true */
  async function work(tab) {
    const steps = 5;
    for (let i = 1; i <= steps; i++) {
      if (window.__delay) { window.__emit("dwg_edit:progress", { tab, frac: i / steps, text: `도면 ${i}/${steps}` }); await sleep(window.__delay / steps); }
      if (stops.has(tab)) { await sleep(400); return true; }   // 하던 도면까지 끝내고 멈춘다
    }
    return false;
  }

  H.dwg_edit_preview = async ({ tab, src, kind }) => {
    window.__dwg.push({ kind: "preview", tab, src, work: kind });
    if (src.includes("없는폴더")) throw `도면 폴더가 없습니다: ${src}`;
    if (KINDS.find((k) => k.name === kind).section && window.__rules_unreadable) throw "규칙 파일을 읽지 못했습니다: rules.yaml";
    stops.delete(tab);
    const stopped = await work(tab);
    stops.delete(tab);
    if (stopped) return { cancelled: true };
    if (src.includes("빈폴더")) return { rows: [] };
    const todo = ["바꿈", "바꿈", "그대로", "오류"];
    return { rows: names.map((n, i) => ({ 도면: n, "바꿀 것": todo[i], 결과: todo[i], "원래 형식": i === 3 ? "" : "R2018", 이유: i === 3 ? "도면을 읽지 못했습니다" : i === 2 ? "이미 R2000" : "R2018 → R2000" })) };
  };

  H.dwg_edit_run = async ({ tab, src, out, kind }) => {
    window.__dwg.push({ kind: "run", tab, src, out, work: kind });
    if (src.includes("없는폴더")) throw `도면 폴더가 없습니다: ${src}`;
    if (out.startsWith(src)) throw `결과 폴더가 도면 폴더와 같거나 그 안에 있습니다. 도면 폴더에는 아무것도 쓰지 않으므로 다른 폴더를 고르세요: ${out}`;
    if (!window.__acad) throw "AutoCAD 를 찾지 못했습니다 — 도면을 고치려면 AutoCAD 가 필요합니다";
    if (KINDS.find((k) => k.name === kind).section && window.__rules_unreadable) throw "규칙 파일을 읽지 못했습니다: rules.yaml";
    stops.delete(tab);
    const stopped = await work(tab);
    stops.delete(tab);
    const done = stopped ? 2 : 4;
    const res = ["수정됨", "통과", "오류", "사람 확인 필요"];
    const 기록 = {};
    names.slice(0, done).forEach((n, i) => { 기록[n] = { 결과: res[i], 도면: n, "원래 형식": "R2018", 이유: res[i] === "오류" ? "같은 이름의 다른 파일이 있습니다" : "" }; });
    const 요약 = {}; for (const r of RESULTS) 요약[r] = Object.values(기록).filter((x) => x.결과 === r).length;
    const result = { 기록, 순서: Object.keys(기록), 요약, 남음: names.length - done, 엑셀: window.__no_excel ? null : `${out}/결과.xlsx`, 실패: [] };
    return { rows: Object.values(기록), result, status: status(result) };
  };

  const summaryText = (r) => {
    let t = Object.entries(r.요약).filter(([, n]) => n).map(([k, n]) => `${k} ${n}`).join(" · ");
    if (r.남음) t += (t ? " · " : "") + `남은 도면 ${r.남음} — 다시 [실행]하면 이어서`;
    return t;
  };
  const status = (r) => {
    if (!r.엑셀) return { text: "결과 엑셀을 만들지 못했습니다 — 실행 기록을 보세요", level: "warn" };
    const bad = r.남음 || BAD.some((k) => r.요약[k]);
    return { text: summaryText(r), level: bad ? "warn" : "ok" };
  };

  H.dwg_edit_stop = ({ tab }) => { window.__dwg.push({ kind: "stop", tab }); stops.add(tab); return null; };
  H.dwg_edit_drop_folder = ({ paths }) => (paths.length === 1 && !/\.[A-Za-z0-9]{2,4}$/.test(paths[0]) ? paths[0] : null);

  H.dwg_edit_view = ({ rows, preview, filter, result, folder }) => {
    const items = ["전체", ...(preview ? PREVIEW : RESULTS)];
    if (!items.includes(filter)) filter = "전체";
    const counts = (names) => names.map((n) => [n, rows.filter((r) => r.결과 === n).length]).filter(([, c]) => c).map(([n, c]) => `${n} ${c}`).join(" · ");
    const where = folder ? `${preview ? "도면 폴더" : "결과 폴더"}: ${folder.replace(/[\\/]+$/, "").split(/[\\/]/).pop()}` : "";
    const front = preview ? `미리 보기 · ${rows.length ? counts(PREVIEW) : "DWG 0"}` : result ? summaryText(result) : "";
    return {
      items, filter,
      rows: rows.map((r, i) => ({ r, i })).filter(({ r }) => filter === "전체" || r.결과 === filter).map(({ r, i }) => ({ i, values: [r.결과, r.도면, r["원래 형식"] || "", r.이유 || ""], bad: BAD.includes(r.결과) })),
      summary: [front, where].filter(Boolean).join(" · "),
    };
  };

  H.dwg_edit_rules_load = ({ kind }) => {
    const sec = KINDS.find((k) => k.name === kind).section;
    if (window.__rules_unreadable) throw "규칙 파일을 읽지 못했습니다: rules.yaml";
    return window.__rules[sec].map((r) => r.slice());
  };
  const blank = (sec, row) => row.every((c, i) => COLUMNS[sec][i][1] === "일치" || !String(c).trim());
  H.dwg_edit_rules_paste = ({ section }) => {
    const n = COLUMNS[section].length;
    return String(window.__clip || "").split(/\r?\n/).map((l) => l.split("\t")).map((c) => { const r = c.slice(0, n).map((x) => (section === "글자" && x !== c[2] ? x : x.trim())); while (r.length < n) r.push(""); return r; }).filter((r) => !blank(section, r));
  };
  H.dwg_edit_rules_save = ({ section, rows }) => {
    window.__dwg.push({ kind: "rules_save", section, rows });
    const kept = rows.filter((r) => !blank(section, r));
    const bad = section === "레이어" ? kept.findIndex((r) => r[2] && !/^\d+$/.test(r[2])) : -1;
    if (bad >= 0) return { ok: false, count: 0, error: `레이어 규칙 ${bad + 1}번째 줄: 색 번호는 1~255 정수여야 합니다`, rows: kept };
    window.__rules[section] = kept.map((r) => r.slice());
    return { ok: true, count: kept.length, error: "", rows: kept };
  };
})();
