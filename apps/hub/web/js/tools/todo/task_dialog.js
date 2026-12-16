// 할 일 편집 창 — 원본 ui/tabs/todo.py TaskDialog. 값 검사·저장·충돌 판단은 Rust(`dialog_open`·`save_form`·`check_toggle`·`dialog_hint`·`month_grid`), 여기는 칸을 그리고 값을 모아 보낸다.
import { h, isImeKeyEvent } from "../../dom.js";
import { modal, labelMenu, labelColor, dot } from "./util.js";
import { createPicker } from "./picker.js";
import { embedded, shellInvoke } from "../../host.js";
import { ergoApp, openErgoUri, parseLinkText, linkAppName } from "../../ergolink.js";
import { termsOf, matchRanges, selectInField } from "../../findmark.js";

const DATE_HINT = "날짜: 2026-09-12 · 2026.9.12 · 9/12 · 오늘 · 내일 · 모레 · +3 (3일 뒤) · 빈칸 = 없음";   // 원본 DATE_HINT
const CHECK_TIP = "메모 끝에 체크 줄(- [ ])을 더합니다. 줄 맨 앞에 [ ] 를 써도 체크 줄이 됩니다.\n아래 체크박스를 누르면 체크/해제하고 바로 저장합니다.";
const EVERY_MAX = 999;   // 원본 core.REPEAT_EVERY_MAX 표시 상한 — 실제 한도 검사는 Rust(save_form)

const sel = (opts, value, label) => {
  const s = h("select", { class: "input td-sel", "aria-label": label }, ...opts.map(([v, t]) => h("option", { value: String(v), text: t })));
  s.value = String(value);
  return s;
};

export async function openTaskDialog(app, { tid = null, defaults = {}, find = "" } = {}) {
  const o = await app.call("dialog_open", tid ? { tid } : { defaults });
  if (!o) return null;
  if (o.missing) { app.say("그 할 일을 찾을 수 없습니다(지워졌거나 읽을 수 없음)", "warn"); return null; }
  app.busy++;
  let base = o.task, sig = o.sig, f = o.fields, saving = false;
  let links = [];   // 앱 사이 링크 붙임(R0726 2단계) — 저장 때 form.links 로 보낸다(Rust `link::clean_list` 가 다듬는다)
  const isNew = o.is_new;

  const title = h("input", { class: "input", type: "text", "aria-label": "제목", maxlength: "200" });
  const note = h("textarea", { class: "td-area td-path", rows: "5", "aria-label": "메모", spellcheck: "false", oninput: () => fillChecks() });
  const checksBox = h("div", { class: "td-checks", hidden: true });
  const col = sel(o.columns.map((c) => [c.id, c.name]), f.cid, "칸");
  const pri = sel(o.priorities.map((p) => [p.key, p.label]), f.priority, "우선순위");
  const start = h("input", { class: "input td-date", type: "text", "aria-label": "시작일", inputmode: "text" });
  const due = h("input", { class: "input td-date", type: "text", "aria-label": "마감일", inputmode: "text" });
  const rep = sel(o.repeat_labels.map((r) => [r.key, r.label]), f.rep_freq, "반복");
  const every = h("input", { class: "input td-num", type: "number", min: "1", max: String(EVERY_MAX), "aria-label": "반복 간격" });
  const repHint = h("span", { class: "faint td-hint" });
  const labBtn = h("button", { type: "button", class: "btn", "aria-label": "색상 라벨" });
  const mby = sel(o.monthly_by.map((m) => [m.key, m.label]), f.rep_by, "매월 방식");
  const mday = h("input", { class: "input td-num", type: "number", min: "1", max: "31", "aria-label": "매월 일" });
  const mweek = sel(o.week_ordinals.map((w) => [w.key, w.label]), f.rep_week, "몇 번째");
  const mwd = sel(o.weekday_names.map((n, i) => [i, `${n}요일`]), f.rep_weekday, "요일");
  const mdayTx = h("span", { text: "일" });
  const repMonth = h("div", { class: "td-row", hidden: true }, mby, mday, mdayTx, mweek, mwd);
  const alarmOn = h("input", { type: "checkbox", "aria-label": "알람" });
  const adate = h("input", { class: "input td-date", type: "text", placeholder: "비우면 시작·마감일", "aria-label": "알람 날짜" });
  const atime = h("input", { class: "input td-time", type: "text", placeholder: "09:00", "aria-label": "알람 시간" });
  const alarmHint = h("span", { class: "faint td-hint" });
  const msg = h("div", { class: "td-err", role: "alert" });
  const conflict = h("div", { class: "td-row", hidden: true },
    h("button", { type: "button", class: "btn", text: "내 편집으로 덮어쓰기", onclick: () => save("overwrite") }),
    h("button", { type: "button", class: "btn", text: "바뀐 내용 다시 불러오기", onclick: () => save("reload") }),
    h("button", { type: "button", class: "btn ghost", text: "돌아가기", onclick: () => { conflict.hidden = true; } }));
  const calBtn = (target, label) => h("button", { type: "button", class: "btn", text: "달력", "aria-label": `${label} 달력`, onclick: () => togglePicker(target) });

  let labelKey = "";
  const setLabel = (key) => {
    labelKey = key || "";
    labBtn.replaceChildren(dot(labelColor(labelKey) || "transparent"), h("span", { text: labelKey ? "라벨" : "색상 없음" }));
  };
  labBtn.onclick = () => labelMenu(labBtn, labelKey || null, (k) => setLabel(k), "색상 라벨");

  const fill = (v) => {
    title.value = v.title; note.value = v.note; col.value = v.cid; pri.value = v.priority; start.value = v.start; due.value = v.due;
    rep.value = v.rep_freq; every.value = v.rep_every; mby.value = v.rep_by; mday.value = v.rep_day; mweek.value = String(v.rep_week); mwd.value = String(v.rep_weekday);
    alarmOn.checked = !!v.alarm_on; adate.value = v.alarm_date; atime.value = v.alarm_time;
    setLabel(v.label);
    links = Array.isArray(base.links) ? base.links.map((l) => ({ ...l })) : [];
    paintLinks();
    fillChecks(); repChanged(false); alarmChanged();
  };
  const form = () => ({ title: title.value, note: note.value, cid: col.value, priority: pri.value, start: start.value, due: due.value,
    rep_freq: rep.value, rep_every: Number(every.value) || 1, rep_by: mby.value, rep_day: Number(mday.value) || 1, rep_week: Number(mweek.value), rep_weekday: Number(mwd.value),
    label: labelKey, alarm_on: alarmOn.checked, alarm_date: adate.value, alarm_time: atime.value, links });

  async function hints() {
    const r = await app.call("dialog_hint", { form: form() });
    if (r) { repHint.textContent = r.rep_hint || ""; alarmHint.textContent = r.alarm_hint || ""; }
  }
  function repChanged(hint = true) {
    const mo = rep.value === "monthly";
    repMonth.hidden = !mo;
    const byDay = mby.value === "day";
    mday.hidden = mdayTx.hidden = !byDay; mweek.hidden = mwd.hidden = byDay;
    if (hint) hints(); else hints();
  }
  const alarmChanged = () => { adate.disabled = atime.disabled = !alarmOn.checked; hints(); };
  rep.onchange = every.oninput = mby.onchange = mday.oninput = mweek.onchange = mwd.onchange = () => repChanged();
  alarmOn.onchange = alarmChanged;

  // ── 체크 줄: 메모의 `- [ ]` 줄을 체크박스로(눌러서 바로 저장 — 새 할 일은 [저장] 때) ──
  async function fillChecks() {
    const r = await app.call("note_checks", { note: note.value });
    const checks = r?.checks || [];
    checksBox.hidden = !checks.length;
    if (!checks.length) { checksBox.replaceChildren(); return; }
    const done = checks.filter((c) => c[1]).length;
    checksBox.replaceChildren(h("div", { class: "faint", text: `체크 ${done}/${checks.length} — 눌러서 체크/해제${isNew ? "" : "(바로 저장)"}` }),
      ...checks.map(([no, d, text]) => h("label", { class: "chk" }, h("input", { type: "checkbox", checked: d, onchange: (e) => setCheck(no, e.target.checked) }), h("span", { text: text || " " }))));
    for (const c of checksBox.querySelectorAll("input")) c.checked = checks[[...checksBox.querySelectorAll("input")].indexOf(c)][1];
  }
  async function setCheck(no, done) {
    const cur = isNew ? null : await app.call("task_get", { tid: base.id });
    const same = isNew || (cur && cur.sig === sig);
    const r = await app.call("check_toggle", { tid: isNew ? null : base.id, note: note.value, line_no: no, done });
    if (!r) return;
    note.value = r.note; fillChecks();
    if (r.saved === false) msg.textContent = r.error || "체크를 저장하지 못했습니다";
    else if (r.saved) { base.note = r.note; if (same) sig = r.sig; await app.commit(r, { refresh: true }); }
  }

  // ── 앱 사이 링크 붙임(R0726 연동 2단계): 이 할 일에 노트·패드·허브 링크를 붙이고, 누르면 껍데기가 그 탭의 원래 자리로 건너간다(`ergo_open`). ErgoDesigner 밖에서는 목록만 보이고 건너가지 못한다 ──
  const linksBox = h("div", { class: "td-links", "aria-label": "붙임" });
  const linkIn = h("input", { class: "input td-grow", type: "text", placeholder: "링크 붙여넣기 — ergo://… 또는 [이름](ergo://…)", "aria-label": "링크 붙여넣기", maxlength: "2200",
    onkeydown: (e) => { if (isImeKeyEvent(e)) return; if (e.key === "Enter") { e.preventDefault(); e.stopPropagation(); addLink(); } } });
  const linkAdd = h("button", { type: "button", class: "btn", text: "붙이기", onclick: () => addLink() });
  // [고르기](R0746 나6): 껍데기 찾기 탭이 '고르기 모드'로 열리고, 결과를 누르면 껍데기가 `__ergoPicked(uri, title)` 로 이 탭에 돌려 준다(docs/연동.md §18)
  const linkPick = h("button", { type: "button", class: "btn", text: "고르기", title: "찾기에서 골라 붙이기", onclick: () => shellInvoke("ergo_pick_start").catch((e) => { msg.textContent = `고르지 못했습니다 — ${(e && e.message) || e}`; }) });
  const linkRow = h("div", { class: "td-row", hidden: !embedded }, h("span", { class: "td-lab-t", text: "붙임" }), linkIn, linkPick, linkAdd);
  function paintLinks() {
    linksBox.hidden = !links.length;
    linksBox.replaceChildren(...links.map((l, i) => h("div", { class: "td-link" },
      h(embedded ? "button" : "span", { class: "td-link-open", type: "button", "data-ergo": l.uri, "data-ergo-app": ergoApp(l.uri) || "", title: embedded ? "눌러서 건너가기" : l.uri,
        ...(embedded ? { onclick: () => openErgoUri(l.uri) } : {}) }, h("span", { class: "td-link-app", text: linkAppName(l.uri) }), h("span", { class: "td-link-title", text: l.title || l.uri })),
      h("button", { type: "button", class: "btn sm ghost", text: "떼기", "aria-label": `붙임 떼기 — ${l.title || l.uri}`, onclick: () => { links.splice(i, 1); paintLinks(); } }))));
  }
  function addLink() { attach(parseLinkText(linkIn.value)); }
  function attach(got) {
    if (!got) { msg.textContent = "ergo:// 링크가 아닙니다 — 노트·패드·허브의 [링크 복사] 로 복사한 글을 붙이세요"; return; }
    if (links.some((l) => l.uri === got.uri)) { msg.textContent = "이미 붙인 링크입니다"; return; }
    if (links.length >= 20) { msg.textContent = "붙임은 20개까지입니다"; return; }
    msg.textContent = ""; links.push({ uri: got.uri, title: got.title }); linkIn.value = ""; paintLinks();
  }
  if (embedded) window.__ergoPicked = (uri, title) => { const g = parseLinkText(uri); attach(g && { uri: g.uri, title: String(title || "").slice(0, 200) || g.title }); };

  // ── 달력으로 날짜 고르기(작은 달력 — 주 시작 요일은 보드 설정) ──
  const picker = createPicker(app, "single");
  const togglePicker = (target) => picker.toggle(target === "start" ? start : due);

  // ── 저장 ──
  async function save(choice = "") {
    if (saving) return;
    saving = true; msg.textContent = "";
    try {
      const r = await app.call("save_form", { tid: isNew ? null : base.id, base, form: form(), sig, choice });
      if (!r) return;
      if (r.conflict) { conflict.hidden = false; msg.textContent = r.error; return; }
      if (r.reloaded) { base = r.task; sig = r.sig; f = r.fields; conflict.hidden = true; fill(f); msg.textContent = r.error; return; }
      if (r.ok === false) { msg.textContent = r.error || "저장하지 못했습니다"; return; }
      if (r.saved_id) app.selected = r.saved_id; else if (!isNew) app.selected = base.id;
      m.close();
      await app.commit(r);
    } finally { saving = false; }
  }

  const buttons = [
    { text: "저장", pri: true, onClick: () => save() },
    { text: "취소", onClick: (c) => c() },
  ];
  if (!isNew && o.linked && !app.mobile) buttons.push({ text: "회의 보기", onClick: (c) => { c(); app.gotoMeeting(o.meeting_id); } });
  if (!isNew) buttons.push({ text: "휴지통으로", onClick: async (c) => { c(); await app.run("delete_task", { tid: base.id }); } });

  const row = (...kids) => h("div", { class: "td-row" }, ...kids);
  const lab = (text, el) => h("label", { class: "td-lab" }, h("span", { text }), el);
  const body = h("div", { class: "td-form" },
    lab("제목", title),
    row(h("span", { class: "td-lab-t", text: "메모" }), h("button", { type: "button", class: "btn sm", text: "☐ 체크 줄", title: CHECK_TIP, onclick: () => { app.call("add_check_line", { note: note.value, text: "" }).then((r) => { if (r) { note.value = r.note; fillChecks(); note.focus(); } }); } })),
    note, checksBox,
    linksBox, linkRow,
    row(lab("칸", col), lab("우선순위", pri)),
    row(lab("시작일", start), calBtn("start", "시작일"), lab("마감일", due), calBtn("due", "마감일")),
    row(lab("반복", rep), lab("간격", every), repHint, h("span", { class: "td-grow" }), h("span", { class: "td-lab-t", text: "색상" }), labBtn),
    repMonth,
    // 폰 판은 알람이 울리지 않는다(떠 있는 창·알림이 없음, R0688) — 칸은 숨기되 값은 그대로 두어 저장해도 PC 에서 정한 알람이 지워지지 않는다
    (() => { const r = row(h("label", { class: "chk" }, alarmOn, h("span", { text: "알람" })), lab("날짜", adate), lab("시간", atime), alarmHint); r.hidden = !!app.mobile; return r; })(),
    picker.el,
    h("div", { class: "faint td-hint", text: DATE_HINT }), msg, conflict);
  const m = modal({ title: isNew ? "새 할 일" : "할 일 편집", body, buttons, wide: true, cls: "td-task-dlg", onCancel: (c) => c(), onClose: () => { app.busy = Math.max(0, app.busy - 1); if (window.__ergoPicked) delete window.__ergoPicked; } });
  fill(f);
  title.focus();
  // 찾기 탭에서 온 검색어(R0745): 제목·메모 중 낱말이 든 첫 칸의 첫 일치를 선택(선택 색이 강조)하고 메모칸이면 세로 가운데로 굴린다
  if (find) { const terms = termsOf(find); const hit = [title, note].find((x) => matchRanges(x.value, terms).length); if (hit) selectInField(hit, terms); }
  return m;
}
