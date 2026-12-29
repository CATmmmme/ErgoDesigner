// 할 일 우클릭 메뉴·색상 라벨 — 칸반·달력·날짜 목록·휴지통 밖 어디서나 같은 메뉴(원본 TodoTab.task_menu·label_menu)
import { openMenu } from "../../menu.js";
import { labelMenu } from "./util.js";
import { embedded } from "../../host.js";
import { copyHubLink } from "../../ergolink.js";

/** pos: {x,y}|요소. 칸 이동은 메뉴에 작은 제목 아래 줄로 늘어놓는다(원본은 하위 메뉴) */
export async function taskMenu(app, tid, pos) {
  const r = await app.call("task_get", { tid });
  const t = r?.task;
  if (!t) return;
  const k = await app.call("kanban", { show_hidden_done: !!app.showHidden, filter: app.filter.arg() });
  const cols = app.st?.board?.columns || [];
  const cur = t.column;
  let vis = [];
  for (const c of k?.columns || []) if (c.id === cur) vis = c.cards.map((x) => x.id);
  const i = vis.indexOf(tid);
  const mt = await app.call("meeting_of_task", { tid });
  const items = [{ text: "편집", onClick: () => app.editTask(tid) }];
  if (mt?.mid) items.push({ text: "회의 보기", onClick: () => app.gotoMeeting(mt.mid) });
  if (t.pending_confirm && typeof t.pending_confirm === "object") {
    items.push("-", { text: "최종 완료", onClick: () => app.run("finalize_pending", { tid }) }, { text: "확인 대기 풀기 (이전 칸으로)", onClick: () => app.run("revert_pending", { tid }) }, "-");
  }
  items.push({ head: "칸 이동" });
  for (const c of cols) items.push({ text: c.name, mark: c.id === cur, onClick: () => app.run("move_task", { tid, cid: c.id, index: 0 }) });
  items.push("-",
    { text: "위로", disabled: !(i > 0), onClick: () => app.run("nudge", { tid, delta: -1, show_hidden_done: !!app.showHidden, filter: app.filter.arg() }) },
    { text: "아래로", disabled: !(i >= 0 && i < vis.length - 1), onClick: () => app.run("nudge", { tid, delta: 1, show_hidden_done: !!app.showHidden, filter: app.filter.arg() }) },
    "-",
    { text: "오늘 마감", onClick: () => app.run("set_due", { tid, days: 0 }) },
    { text: "내일 마감", onClick: () => app.run("set_due", { tid, days: 1 }) },
    { text: "색상 라벨…", onClick: () => app.labelOf(tid, pos) },
    ...(embedded ? [{ text: "링크 복사", onClick: () => copyHubLink("task", tid, t.title) }] : []),   // ErgoDesigner 안에서만 — 노트·패드에 붙여 이 할 일로 돌아오는 `ergo://hub/task/…`(R0726)
    "-",
    { text: "삭제 (휴지통)", onClick: () => app.run("delete_task", { tid }) });
  openMenu(pos, items);
}

/** 휠 클릭 — 그 할 일의 색상 라벨 고르기 */
export async function taskLabel(app, tid, pos) {
  const r = await app.call("task_get", { tid });
  const t = r?.task;
  if (!t) return;
  labelMenu(pos, t.label || null, (key) => app.run("set_label", { tid, label: key }), `색상 라벨 — ${t.title}`);
}
