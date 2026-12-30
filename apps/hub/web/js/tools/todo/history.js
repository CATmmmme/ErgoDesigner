// 되돌리기·다시 하기 기록 — 원본 ui/undo.py 의 History(공용)를 화면 쪽에 둔다. 규칙(조건부 쓰기 `put_*`: 지금 값이 기대와 다르면 건너뜀)은 Rust 에 있고
// 여기는 "무엇을 되돌릴 인자"를 쥐고 있다가 차례로 부르기만 한다. 원본 `undo_done`(방금 완료 체크 되돌리기)은 이 일반 되돌리기가 대신한다(docs/tools/todo.md).
const MAX = 100;   // 원본 History 상한

export class History {
  constructor() { this.past = []; this.future = []; this.depth = 0; this.buf = null; }

  /** entry: {label, undo: async () => 결과, redo: async () => 결과}. 묶음 안이면 묶음 버퍼에 쌓는다 */
  push(entry) {
    if (this.buf) { this.buf.push(entry); return; }
    this.past.push(entry);
    if (this.past.length > MAX) this.past.shift();
    this.future = [];
  }

  /** 묶음 — fn 안에서 쌓인 기록을 한 번의 되돌리기로(원본 `history.group`) */
  async group(label, fn) {
    if (this.buf) return fn();
    this.buf = [];
    try { return await fn(); } finally {
      const es = this.buf; this.buf = null;
      if (es.length === 1) this.push(es[0]);
      else if (es.length > 1) {
        this.push({ label,
          undo: async () => { const out = []; for (const e of [...es].reverse()) out.push(await e.undo()); return out[out.length - 1]; },
          redo: async () => { const out = []; for (const e of es) out.push(await e.redo()); return out[out.length - 1]; } });
      }
    }
  }

  get canUndo() { return this.past.length > 0; }
  get canRedo() { return this.future.length > 0; }
  labelUndo() { return this.past.length ? this.past[this.past.length - 1].label : ""; }
  labelRedo() { return this.future.length ? this.future[this.future.length - 1].label : ""; }

  /** 하나 되돌림 → 규칙이 돌려준 결과(없으면 null) */
  async undo() { const e = this.past.pop(); if (!e) return null; this.future.push(e); return { label: e.label, result: await e.undo() }; }
  /** 고른 기록 하나만 되돌림(맨 끝이 아니면 다시 하기 목록에는 안 넣는다 — 순서가 어긋난다) */
  async undoEntry(e) {
    const i = this.past.indexOf(e);
    if (i < 0) return null;
    if (i === this.past.length - 1) return this.undo();
    this.past.splice(i, 1);
    return { label: e.label, result: await e.undo() };
  }
  async redo() { const e = this.future.pop(); if (!e) return null; this.past.push(e); return { label: e.label, result: await e.redo() }; }
}

/**
 * 규칙이 돌려준 쓰기 결과 → 되돌리기 기록(없으면 null). 결과 꼴(api.rs):
 *   할 일  `{before:{id:할일|null}, after:{…}, changed}` → put_tasks   · 일정·회의 `{plan:{kind,before,after,fields,changed,label}}` → plan_put
 *   메모   `{changes:[{kind:"note",before,after,fields}]}` → memo_put   · 종류 `{kinds, changes:[[id,want,expect]]}` → kinds_put
 */
export function entryOf(r, call) {
  if (!r || typeof r !== "object") return null;
  if (r.plan && r.plan.changed) {
    const p = r.plan;
    const put = (want, expect, verb) => () => call("plan_put", { kind: p.kind, want, expect, fields: p.fields, verb });
    return { label: p.label || r.msg || "일정", undo: put(p.before, p.after, "되돌림"), redo: put(p.after, p.before, "다시 함") };
  }
  if (r.changed && r.before && r.after && !Array.isArray(r.before)) {
    const ids = [...new Set([...Object.keys(r.before), ...Object.keys(r.after)])];
    const mk = (a, b, verb) => () => call("put_tasks", { items: ids.map((id) => ({ id, want: a[id] ?? null, expect: b[id] ?? null })), verb });
    return { label: r.msg || "할 일", undo: mk(r.before, r.after, "되돌림"), redo: mk(r.after, r.before, "다시 함") };
  }
  if (Array.isArray(r.changes) && r.changes.length && r.changes[0] && !Array.isArray(r.changes[0])) {
    const ch = r.changes.filter((c) => c.kind === "note");
    if (!ch.length) return null;
    const mk = (flip, verb) => () => call("memo_put", { puts: ch.map((c) => ({ want: flip ? c.after : c.before, expect: flip ? c.before : c.after, fields: c.fields })), verb });
    return { label: r.msg || "메모", undo: mk(false, "되돌림"), redo: mk(true, "다시 함") };
  }
  if (Array.isArray(r.changes) && r.changes.length && Array.isArray(r.changes[0])) {
    const swap = (cs) => cs.map(([id, want, expect]) => [id, expect, want]);
    return { label: r.msg || "종류", undo: () => call("kinds_put", { changes: swap(r.changes) }), redo: () => call("kinds_put", { changes: r.changes }) };
  }
  return null;
}
