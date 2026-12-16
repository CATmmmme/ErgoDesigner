// 판 세션(보드 설계서 15.5 커밋 5): Rust 로 가는 편집을 한 줄로 세우는 순서 가드(enqueue·rust·edit)와 판 자동 저장·바깥 변경 보기.
// app.js 에서 옮겼다 — 동작은 그대로다. 화면 상태(지금 문서·판 화면·질문 수·탭 줄·파일 연결)는 ctx 의 읽기 함수로만 보고,
// 행 그리기(patch·arrange·paintSel·dim·settleJump)와 열기(show)는 ctx 로 되부른다. 시험은 app.js 와 같은 vm 에 이 파일을 먼저 올린다(index.html 순서와 같다).
// 판 파일이 동기화 소유 규칙 셋에 든 것은 시험이 지킨다: tests/board_gate.test.js.
(function (root) {
  "use strict";
  // 5단계(설계서 15.1): 스위치 '판(시험)' 은 없다 — 판이 기본 화면이다. 옛 스위치 키 `odyssey.pad.board` 는 읽지도 지우지도 않는다.
  const isBoardSummary = (s) => !!s && s.board !== null && typeof s.board === "object" && (!s.path || /\.odboard$/i.test(s.path)); // .odpad 는 보드 키가 있어도 판이 아니다(열기도 거절한다)
  const BOARD_SAVE_MS = 1000; // 고친 뒤 이만큼 쉬면 저장 [AI 제안] — 저장 단추 없음(사용자 2026-12-12)
  const BOARD_POLL_MS = 2000; // 깨끗한 판의 파일이 바깥에서 바뀌었나 보는 간격 [AI 제안]
  const BOARD_MISSING = "파일이 없어졌습니다 — 다른 기기에서 지웠을 수 있어요. Ctrl+S 로 다시 저장할 수 있습니다";

  // ctx: { current(), boardUI(), frame(), fileIO(), questions(), busy: Map, invoke, say, toolOf, show, hold, release, paintHeader, flush, pending,
  //        patch, arrange, paintSel, dim, settleJump, readOnly? }  — readOnly() 가 참이면 편집을 Rust 로 보내지 않고 자동 저장을 예약하지 않는다(폰 판). 읽기 함수는 늦게 정해지는 let/const 때문에 부를 때마다 값을 읽는다.
  function create(ctx) {
    const { invoke, say, toolOf, show, hold, release, paintHeader, flush, pending, patch, arrange, paintSel, dim, settleJump, busy } = ctx;
    const cur = ctx.current, ui = ctx.boardUI, frame = ctx.frame, fileIO = ctx.fileIO;
  // Rust 로 가는 문서 변경은 한 줄로 세워 순서를 지킨다.
  let chain = Promise.resolve();
  const enqueue = (job) => {
    const p = chain.then(job);
    chain = p.catch(() => {});
    return p;
  };

  // ack: { row, text } — 이 요청이 그 행의 확정이면 응답(성공·실패)을 반영한 뒤 행의 대기 수를 줄인다.
  // args 는 값이거나, 차례가 왔을 때 부르는 함수(수식칸 LaTeX 변환 뒤에야 op 가 정해진다). 함수가 null 을 주면 보낼 것이 없다.
  // id: 영역이 속한 문서(생략하면 지금 문서). 응답이 온 순간 그 문서가 지금 문서가 아니면 Rust 로는 보냈어도 화면은 갱신하지 않는다
  // (탭 전환의 요약 읽기도 이 대기열을 지나므로, 요약보다 앞선 편집은 요약에 들어 있고 뒤선 편집은 돌아온 화면에 반영된다).
  function rust(cmd, args, ack, id) {
    if (id === undefined) {
      if (!cur()) return Promise.resolve(false);
      id = cur().id;
    }
    if (ctx.readOnly?.()) { // 폰 판(6단계, 설계서 16절)은 보기만 한다 — 편집·고정 어느 길이든 Rust 로 보내지 않는다(화면 막이 뒤의 둘째 겹)
      if (ack && --ack.row.inflight === 0) ack.row.sent = ack.row.lastAck = null;
      return Promise.resolve(false);
    }
    return enqueue(async () => {
      try {
        const a = typeof args === "function" ? await args() : args;
        if (a === null) return true;
        const u = await invoke(cmd, { id, ...a });
        if (cur()?.id === id) {
          patch(u, ack);
          fileIO()?.edited(id, u.changed, u.results);
        }
        if (ack && ack.row.mode === "sel") ack.row.selError = null; // 그 영역이 다시 성공할 때만 영역 오류를 지운다
        return true;
      } catch (e) {
        say(String(e), true);
        if (ack && ack.row.mode === "sel") ack.row.selError = String(e); // 전역 글은 뒤 응답이 지우므로 영역에도 남긴다
        return false;
      } finally {
        if (ack && --ack.row.inflight === 0) ack.row.sent = ack.row.lastAck = null;
        if (ack) arrange(ack.row);
        if (ack && ack.row.mode === "sel") {
          if (!ack.row.inflight && ack.row.painted !== ack.row.result) paintSel(ack.row); // 건너뛴 응답이 있었으면 마지막 결과를 그린다
          dim(ack.row);
          settleJump(ack.row);
        }
      }
    });
  }

  // op 는 값이거나, 차례가 왔을 때 부르는 함수(판 편집 — 앞 응답이 반영된 판으로 만든다, 보드 2단계 결함 찾기 1회차 4). 함수가 null 을 주면 보낼 것이 없다.
  // 판 화면이면 차례가 왔을 때 boardUI.withView 를 지난다(편람 항목을 바꾸면 그 카드의 거르기를 푸는 board_patch 와 한 묶음, 같은 결함 찾기 1).
  const edit = (op, ack) => {
    if (ui()?.pending()) void ui().flushPending(); // 보내지 않은 화살표 옮기기가 이 편집(지우기 등)보다 먼저 기록에 든다(결함 찾기 2회차 2) — flushPending 이 먼저 묶음을 비우므로 다시 들어오지 않는다
    const fixed = typeof op === "function" ? null : boardInsert(op);
    const id = cur()?.id;
    return rust("doc_apply", () => {
      const o = typeof op === "function" ? op() : fixed;
      if (o === null || o === undefined) return null;
      return { op: ui()?.active && cur()?.id === id ? ui().withView(o) : o };
    }, ack);
  };
  // 판 화면에서 영역 넣기(결함 찾기 1회차 4): 행의 ＋·부품·설계북·교재 창·기구 넘기기 어느 길이든 카드와 한 묶음으로 보낸다(board_model.routeInsert) — 카드 밖 상자는 옛 판의 남은 예외만.
  function boardInsert(op) {
    if (op?.op !== "insert_region" || op.card || !cur()?.board || !ui()?.active) return op;
    const wb = window.padWbState;
    const kind = window.padBoardModel.cardKindOf(op, {
      isPick: (tool) => { const t = toolOf(tool); const spec = t && wb?.specOf(t); return !!(spec && wb.isPick(spec)); },
      isBook: (tool) => (window.padWbBook?.PARTS ?? []).some((p) => p.tool === tool),
    });
    return ui().routeInsert(op, kind);
  }
  // ---- 프로젝트 보드(보드 설계서 7.1·7.2·9): 판 화면, 자동 저장, 바깥 변경 다시 읽기 ----
  // 5단계(설계서 15.1): 스위치 '판(시험)' 은 없다 — 판이 기본 화면이다. 옛 스위치 키 `odyssey.pad.board` 는 읽지도 지우지도 않는다.
  // 판 파일이 동기화 소유 규칙 셋에 든 것은 시험이 지킨다: tests/board_gate.test.js.
  // 자동 저장은 문서 id 마다 한다(결함 찾기 1회차 1 — 지금 탭이 아닌 판도): timers = 예약, saving = 저장 중인 약속, stopped = 바깥 변경(changed_on_disk)·파일 없어짐(missing_on_disk)으로
  // 멈춘 판과 그 까닭(손 저장 Ctrl+S 가 묻고 풀면 다시 켠다), notes = 판마다 남긴 알림(바깥 변경 확인 실패 등).
  const boardAuto = { timers: new Map(), saving: new Map(), stopped: new Map(), notes: new Map() };
  // 확정·전송을 기다리는 것이 있다: 판의 화살표 옮기기, 행의 확정 예약·보내는 중·확정 안 된 글.
  const boardWaiting = (doc) => (doc === cur() && !!ui()?.pending()) || [...doc.rows.values()].some((row) => row.inflight || row.timer || pending(row));
  function boardStatus() {
    const c = cur();
    if (!c?.board) return;
    const why = boardAuto.stopped.get(c.id);
    ui().status(why || (!c.path ? "저장 자리 없음 — Ctrl+S 로 자리를 고르세요" : boardAuto.saving.has(c.id) ? "저장 중…" : c.dirty || boardWaiting(c) ? "저장 대기" : boardAuto.notes.get(c.id) || "저장됨"));
  }
  function boardSaveSoon(doc) {
    clearTimeout(boardAuto.timers.get(doc.id));
    boardAuto.timers.delete(doc.id);
    boardStatus();
    if (!doc.dirty || !doc.path || boardAuto.stopped.has(doc.id) || ctx.readOnly?.()) return;
    boardAuto.timers.set(doc.id, setTimeout(() => void boardSave(doc.id), BOARD_SAVE_MS));
  }
  // 예약이 온 때: 지금 판이면 입력 중인 글(확정 전)·질문 중일 때 미룬다 — 확정은 사용자 몫이라 포커스를 건드리지 않는다. 지금 판이 아니면(떠날 때 못 한 저장) 그대로 저장한다.
  async function boardSave(id) {
    boardAuto.timers.delete(id);
    if (boardAuto.stopped.has(id) || boardAuto.saving.has(id)) return;
    const doc = cur()?.id === id ? cur() : null;
    if (doc) {
      if (!doc.board || !doc.dirty || !doc.path) return;
      if (ctx.questions() || busy.has(id) || boardWaiting(doc)) return boardSaveSoon(doc);
    } else if (!frame()?.has(id)) return; // 그 사이 닫았다(탭 없는 화면에서 지금 문서가 아니면 닫힌 문서다)
    await boardWrite(id, doc);
  }
  // 편집 대기열 뒤에 저장한다(앞선 편집이 Rust 에 닿은 뒤). 자동 저장은 지워진 파일을 되살리지 않는다(auto — Rust 가 missing_on_disk 로 거절).
  function boardWrite(id, doc) {
    if (ctx.readOnly?.()) return Promise.resolve(false); // 폰 판(6단계)은 저장하지 않는다 — 어느 길(예약·떠나기·창 숨김)로 와도 파일을 안 쓴다
    hold(id);
    const job = enqueue(() => invoke("doc_save", { id, auto: true })).then(
      (summary) => {
        const d = cur()?.id === id ? cur() : doc;
        if (d) {
          Object.assign(d, { dirty: summary.dirty, can_undo: summary.can_undo, can_redo: summary.can_redo });
          if (summary.seq > d.seq) d.seq = summary.seq;
        }
        if (cur()?.id !== id) frame()?.setDirty?.(id, !!summary.dirty); // 떠난 판의 탭 표시
        boardAuto.notes.delete(id);
        return true;
      },
      (e) => {
        const text = String(e);
        boardAuto.stopped.set(id, /^(?:Error: )?changed_on_disk:/.test(text) ? "다른 곳에서 바뀐 파일 — Ctrl+S 로 저장하면 어떻게 할지 묻습니다"
          : /^(?:Error: )?missing_on_disk:/.test(text) ? BOARD_MISSING : "자동 저장 실패 — Ctrl+S 로 다시 저장하세요");
        say(text, true);
        return false;
      },
    ).finally(() => {
      boardAuto.saving.delete(id);
      release(id);
      paintHeader();
    });
    boardAuto.saving.set(id, job);
    boardStatus();
    return job;
  }
  // 떠나기(탭 전환·스위치·창 숨김·닫기·끝내기) 직전: 확정을 마친 판을 기다리지 않고 지금 저장한다. 깨끗해졌으면 true(멈춘 판·저장 자리 없는 판은 false).
  async function boardSaveNow(doc) {
    if (ctx.readOnly?.()) return false;
    clearTimeout(boardAuto.timers.get(doc.id));
    boardAuto.timers.delete(doc.id);
    await boardAuto.saving.get(doc.id);
    if (!doc.dirty) return true;
    if (!doc.board || !doc.path || boardAuto.stopped.has(doc.id)) return false;
    return boardWrite(doc.id, doc);
  }
  // 확정한 뒤 지금 판이면 저장까지(away·switchTo·스위치·창 숨김·껍데기 끝내기). 확정을 못 했으면 false, 저장 실패는 알림만(떠나기는 막지 않는다 — 편집은 저널에 남는다).
  async function flushBoard() {
    if (!(await flush())) return false;
    if (cur()?.board && cur().dirty && !ctx.readOnly?.()) await boardSaveNow(cur());
    return true;
  }
  // 깨끗한 판을 보는 동안 파일이 바깥(다른 기기 동기화)에서 바뀌었는지 본다(설계서 4.3·7.2 둘째 줄). 다시 읽기는 Rust 가 저장 안 한 편집·잠금이 없을 때만 한다.
  async function boardPoll() {
    const doc = cur();
    if (!doc?.board || !doc.path || doc.dirty || boardAuto.timers.has(doc.id) || boardAuto.saving.has(doc.id) || boardAuto.stopped.has(doc.id) || ctx.questions() || busy.has(doc.id) || document.hidden) return;
    if (boardWaiting(doc)) return;
    try {
      await enqueue(async () => {
        if (cur() !== doc) return;
        const r = await invoke("doc_board_check", { id: doc.id });
        if (r.state === "reloaded" && cur() === doc) show(r);
        else if (r.state === "missing") { boardAuto.stopped.set(doc.id, BOARD_MISSING); boardStatus(); }
        else if (boardAuto.notes.delete(doc.id)) boardStatus();
      });
    } catch (e) {
      boardAuto.notes.set(doc.id, `바깥 변경 확인 실패: ${String(e).slice(0, 80)}`);
      boardStatus();
    }
  }
  // 창을 숨기면(다른 앱·폰 화면 끔) 판을 바로 저장하고, 돌아오면 바깥 변경을 바로 본다(결함 찾기 1회차 1·9).
  document.addEventListener("visibilitychange", () => {
    if (!cur()?.board) return;
    if (document.hidden) void flushBoard().catch((e) => say(String(e), true));
    else void boardPoll();
  });
    return { enqueue, idle: () => chain, rust, edit, boardInsert, boardAuto, boardWaiting, boardStatus, boardSaveSoon, boardSave, boardSaveNow, flushBoard, boardPoll };
  }

  const api = { create, isBoardSummary, BOARD_SAVE_MS, BOARD_POLL_MS, BOARD_MISSING };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padBoardSession = api;
})(typeof window !== "undefined" ? window : globalThis);
