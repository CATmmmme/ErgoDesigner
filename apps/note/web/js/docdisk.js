// 볼트 세션: 열린 문서의 디스크 일(저장·다시 읽기·동기화 받기 훅·모두 저장)을 한 곳에 모은다(볼트마다 하나 — 볼트를 바꾸면 close() 하고 새로 연다).
// 규칙 ① 열린 문서 경로의 디스크 일은 run(경로 줄) 안에서만 ② 쓸지는 writeDoc 의 한 곳에서 ③ 기다린 뒤엔 stale() 로 다시 본다.
import { basename } from "./links.js";
import { vaultKey } from "./sync.js";

import { errText } from "./errtext.js";
const lanes = new Map(); // 줄 키(vaultKey+경로) → 그 줄 디스크 작업의 끝. 같은 폴더를 새 볼트 객체로 다시 열어도 옛 일과 새 일이 한 파일에 같이 쓰지 않게(R31)
const COPY_LANE = "\0copy";
const SAVE_DELAY = 700; // 입력 뒤 자동 저장 디바운스(ms)

/**
 * 한 볼트의 열린 문서 디스크 일. docs·index 는 앱의 S.docs·S.index(같은 객체), ui 는 화면 쪽 고리, lib 는 순수 도구.
 * ui: toast paneDocSync paneMarkDirty updateStatus scheduleAutoSync afterNoteSaved addSnapshot renderSide show redraw liveIndex indexSaved flushLayout deviceName
 * lib: mergeText isBig copyNamed decodeText
 */
export function openSession({ vault, id, docs, index, ui, timers, lib }) {
  const { mergeText, isBig, copyNamed, decodeText } = lib;
  const pendingSave = new Map(); // 경로 → 타이머
  const lk = vaultKey(vault);
  const laneKey = (path) => lk + "\0" + path;
  let closed = false;
  const noticed = new WeakMap(); // 열린 문서 → notice() 를 받은 횟수
  const reading = new WeakMap(); // 열린 문서 → 아직 saw() 하지 않은 바깥 판 읽기들(reload 가 기다린다)
  const holds = new Set(); // hold() 가 돌려준 '풀기' 표를 아직 안 푼 보류들
  const mine = () => [...lanes].filter(([k]) => k.startsWith(lk + "\0")).map(([, tail]) => tail);
  const V = {
    vault, id, docs, index,
    /** 볼트를 바꾸며 close() 된 세션 — 이 뒤로 저장·다시 읽기·알림을 하지 않는다 */
    get closed() { return closed; },
    /** 동기화가 받기·지우기를 디스크에 쓰는 중인가 — 그동안 자동 저장·flush 는 미룬다(hold() 로 건 것만) */
    get held() { return holds.size > 0; },
    /** 보류를 건다. 돌려주는 함수를 부르면 풀린다(여러 번 불러도 한 번만) */
    hold(reason) { const h = { reason }; holds.add(h); return () => { holds.delete(h); }; },
    /** 앱 저장소(kv)에서 이 볼트의 키 — 볼트를 바꿔도 이 세션은 자기 id 로만 쓴다 */
    key: (suffix) => `${id}:${suffix}`,
    /** 볼트를 떠난다: 예약된 저장을 끄고 닫힘 표시 */
    close() { closed = true; for (const t of pendingSave.values()) timers.clearTimeout(t); pendingSave.clear(); },
    /** 경로 줄: 저장·다시 읽기는 run(경로, 일) 로만 차례대로 돈다(유효성 검사는 일 안 쓰기 직전). 충돌 사본 이름 확인+쓰기는 COPY_LANE 한 줄 — 겹친 다시 읽기가 같은 사본 이름을 덮지 않게, 사본을 쓰는 동안 그 노트의 저장은 막지 않게 */
    run(path, job) {
      const key = laneKey(path);
      const run = (lanes.get(key) || Promise.resolve()).then(job);
      const tail = run.catch(() => {});
      lanes.set(key, tail);
      tail.then(() => { if (lanes.get(key) === tail) lanes.delete(key); });
      return run;
    },
    /** 시험·하네스가 보는 창(읽기용): 예약된 저장 타이머와 도는 줄 */
    idle: () => ({ pendingSave, savingDocs: { has: (path) => lanes.has(laneKey(path)) } }),
    /** 바깥 변경을 본 순간(감시·동기화 뒤 목록) 그 열린 문서의 저장을 멈추고(d.hold 'unread'), 읽은 바깥 판을 남기는 saw(text, bytes) 를 돌려준다(열린 문서가 아니면 null). 읽는 일은 줄 밖에서 일찍 해도 된다 — reload 가 진행 중이던 저장에 덮였는지 본다 */
    notice(path) {
      const d = docs.get(path);
      if (!d || closed) return null;
      if (!d.hold) d.hold = { why: "unread", outer: null, busy: null };
      noticed.set(d, (noticed.get(d) || 0) + 1);
      let settle;
      const read = new Promise((r) => { settle = r; });
      if (!reading.has(d)) reading.set(d, new Set());
      reading.get(d).add(read);
      read.then(() => reading.get(d).delete(read));
      // text 없이 부르면 읽지 못했다는 뜻 — 기다리는 reload 를 풀어 준다(읽기가 끝나면 반드시 한 번 부른다)
      return (text, bytes) => {
        if (text !== undefined && !closed && docs.get(path) === d && d.hold) d.hold.seen = bytes ? { text, saved: d.saved, bytes } : { text, saved: d.saved };
        settle();
      };
    },
    /** 글을 충돌 사본 파일로 남기고 그 경로를 돌려준다(바깥 변경과 겹칠 때 등) */
    copy: keepCopy,
    edit, save, reload, flush,
  };

  function edit(path, text) {
    const d = docs.get(path);
    if (!d) return;
    d.text = text;
    d.dirty = text !== d.saved;
    ui.paneDocSync(path, text, d.dirty); // 저장 표시 + 같은 노트를 연 다른 칸 편집기도 같게
    timers.clearTimeout(pendingSave.get(path));
    pendingSave.set(path, timers.setTimeout(() => autoSave(path), SAVE_DELAY));
    ui.liveIndex(path, text);
    ui.updateStatus();
  }
  /** 입력 뒤 자동 저장 — 동기화가 도는 동안은 미룬다(받은 판·지움을 쓰는 사이 편집본이 디스크를 덮거나 파일을 되살리지 않게, 끝난 뒤 reload 가 합친다) */
  function autoSave(path) {
    const d = docs.get(path);
    if (d?.hold?.busy) { pendingSave.set(path, timers.setTimeout(() => autoSave(path), SAVE_DELAY)); return; } // 바깥 판의 사본을 만드는 중에는 미룬다
    if (d?.hold) return reload(path).then(() => save(path)); // 멈춘 저장 — 먼저 다시 읽어(사본 재시도) 풀린 뒤에만 저장
    return save(path); // 동기화 보류는 writeDoc 이 지킨다
  }

  /** 쓸지 정하는 한 곳. false: 쓰지 않는다(저장할 것 없음 · bad: UTF-8 아닌 파일은 깨짐 막기로 안 씀 · hold: 바깥 판을 사본으로 지키기 전·실패한 채로는 덮지 않음, reload 가 푼 뒤 저장한다) · "later": 동기화 보류 중이라 미룬다(force 면 쓴다) · true: 쓴다 */
  const writable = (d, force) => (!d || !d.dirty || d.bad || d.hold) ? false : (force || !V.held) ? true : "later";
  /** force: 동기화 중이어도 쓴다(닫기·종료 — 받은 판은 이미 훅이 메모리에서 합쳤다) */
  function save(path, { force = false } = {}) {
    return V.run(path, () => writeDoc(path, force));
  }
  async function writeDoc(path, force = false) {
    timers.clearTimeout(pendingSave.get(path));
    pendingSave.delete(path);
    if (V.closed) return;
    const d = docs.get(path);
    const w = writable(d, force);
    if (w === "later") { pendingSave.set(path, timers.setTimeout(() => autoSave(path), SAVE_DELAY)); return; } // 동기화가 받기·지우기를 쓰는 중 — 누가 불렀든 동기화 뒤로 미룬다
    if (!w) return;
    const text = d.text;
    try {
      await vault.writeText(path, d.bom ? "\uFEFF" + text : text);
      d.saved = text;
      d.dirty = d.text !== text;
      const st = await vault.stat(path);
      if (st) index.addFile({ path, kind: "file", mtime: st.mtime, size: st.size });
      ui.indexSaved(path, text);
      ui.addSnapshot(id, path, text).catch(() => {});
      ui.paneMarkDirty(path, d.dirty);
      ui.updateStatus();
      ui.scheduleAutoSync();
      ui.afterNoteSaved(path);
    } catch (e) {
      ui.toast(`'${basename(path)}' 을(를) 저장하지 못했어요: ${errText(e)}`, "err", 8000);
    }
  }

  /** force: 동기화 중이어도 저장(닫기·종료 — 받은 판과 합치기를 기다릴 수 없을 때). 아니면 동기화가 끝나고 reload 가 합친 뒤 저장한다 */
  async function flush({ force = false } = {}) {
    const hold = !force && V.held;
    if (!hold) { for (const timer of pendingSave.values()) timers.clearTimeout(timer); pendingSave.clear(); }
    await Promise.all(mine());
    if (!hold) {
      await Promise.all([...docs.values()].map((d) => d.hold?.busy)); // 사본을 만드는 중이면 끝나길 기다린다(끝에서 저장한다)
      for (const [p, d] of [...docs]) if (d.hold && !d.hold.busy) await reload(p); // 사본 만들기·읽기가 실패해 멈춘 저장을 다시 시도
    }
    const tried = new Map();
    // 저장 도중 새로 입력한 판도 처리한다. 같은 판의 지속 실패는 무한 반복하지 않는다.
    const fresh = () => (hold ? [] : [...docs].filter(([p, d]) => d.dirty && (!tried.has(p) || tried.get(p) !== d.text)));
    const saveFresh = async () => { for (let paths; (paths = fresh()).length;) for (const [p, d] of paths) { tried.set(p, d.text); await save(p, { force }); } };
    await saveFresh();
    await Promise.all(mine());
    // 저장하는 사이 알려진 바깥 변경(보류)은 닫기 전에 마저 읽어 푼다
    for (let i = 0; i < 3 && !hold && [...docs.values()].some((d) => d.hold && !d.hold.busy); i++) {
      await Promise.all([...docs.values()].flatMap((d) => [...(reading.get(d) || [])])); // 바깥 판을 읽는 중이면 다 읽은 뒤에(seen)
      for (const [p, d] of [...docs]) if (d.hold && !d.hold.busy) await reload(p);
      for (const [p, d] of [...docs]) if (d.dirty) await save(p, { force });
      await Promise.all(mine());
    }
    let layoutSaved = await ui.flushLayout();
    // 배치를 쓰는 사이 친 글도 마저 저장한다 — 저장 실패로 잘못 보고 확인 창을 띄우던 것(새 노트 제목을 치고 바로 본문을 칠 때)
    while (layoutSaved && fresh().length) { await saveFresh(); layoutSaved = await ui.flushLayout(); }
    return layoutSaved && ![...docs.values()].some((d) => d.dirty);
  }

  /** 글을 충돌 사본 파일로 남긴다(COPY_LANE 한 줄 안에서만). at 이 있으면 그 사본을 덮어쓴다. 이름은 동기화와 같은 공용 할당기(copyNamed)로 — 기다리는 사이 볼트가 바뀌었으면 사본은 옛 볼트에만 쓰고 지금 색인·화면은 건드리지 않는다. bytes: 비 UTF-8 원본은 읽은 바이트 그대로 */
  function keepCopy(path, text, bom, at, bytes) {
    return V.run(COPY_LANE, async () => {
      const body = bom ? String.fromCharCode(0xFEFF) + text : text;
      const put = (c) => (bytes ? vault.write(c, bytes) : vault.writeText(c, body));
      let cpath = at;
      if (cpath) await put(cpath);
      else cpath = await copyNamed(vault, path, ui.deviceName() || "이 기기", new Date(), (p) => index.files.has(p), put);
      const st = await vault.stat(cpath);
      if (!V.closed) {
        if (st) index.addFile({ path: cpath, kind: "file", mtime: st.mtime, size: st.size });
        index.setNote(cpath, text);
        ui.renderSide();
      }
      return cpath;
    });
  }

  /** 바깥(동기화·런처가 쓴 파일 등)에서 파일이 바뀐 뒤 열린 문서에 반영.
   *  given({bytes, check, write}) 가 있으면 동기화 받기 훅(SyncClient.onPull)이다: 받은 판을 디스크에 쓰는 일(write)까지 이 경로 큐 안에서 하고, 같은 자리에서 메모리 편집과 합친다.
   *  돌려주는 값(given 일 때만): true 맡아 씀 · "defer" 그사이 로컬이 바뀌어 안 씀 · false 맡지 않음(비 UTF-8 이거나 열린 문서가 아님 — 호출한 쪽이 쓴다) */
  async function reload(path, given) {
    const d = docs.get(path);
    if (!d) return given ? false : undefined;
    let savedAt, notices0, status = false, size = 0;
    // 줄 안 쓰기 직전·뒤처리 직전의 유효성: 볼트·문서가 바뀌었거나 저장·다른 읽기로 기준(d.saved)이 바뀌었으면 늦은 결과로 덮지 않는다
    const stale = () => V.closed || docs.get(path) !== d || d.saved !== savedAt;
    const show = (text) => ui.show(path, text, d.dirty);
    // bad 가 바뀐 노트는 같은 노트를 연 모든 칸을 다시 그린다(읽기 전용 ↔ 편집기)
    const redraw = () => ui.redraw(path);
    const copyOf = (text, bom, at, bytes) => V.copy(path, text, bom, at, bytes);
    // 바깥 판을 아직 사본·병합으로 지키지 못한 표시(d.hold {why, seen?, outer?, busy?}): 있는 동안 저장은 멈춘다(바깥 판을 덮지 않게). 사본이 만들어지면 풀고, 실패하면 남겨 다음 동기화·다시 읽기·닫기가 다시 시도한다
    const claim = (outer) => { const m = { why: "copy", outer, busy: null, finish: null }; m.busy = new Promise((r) => { m.finish = r; }); d.hold = m; return m; };
    const release = (m) => {
      if (!m || d.hold !== m) return;
      if ((noticed.get(d) || 0) > notices0 || reading.get(d)?.size) return; // 이 읽기가 시작된 뒤에 또 바깥 변경이 알려졌거나 알린 바깥 판을 읽는 중이다 — 읽은 것이 그 변경 전 판일 수 있고 seen 도 아직이니 풀지 않는다(그 알림의 다시 읽기가 풀 때까지 저장이 덮지 못하게)
      d.hold = null;
      if (d.dirty && !pendingSave.has(path)) pendingSave.set(path, timers.setTimeout(() => autoSave(path), SAVE_DELAY)); // 멈춰 둔 저장을 다시 예약
    };
    const guard = (m, work) => async () => { try { await work(); } finally { m.busy = null; m.finish(); } };
    // 읽고 판단하는 일은 경로 줄 안에서. 사본 쓰기는 줄 밖(COPY_LANE)에서 하고 결과만 다시 줄로 들어와 반영한다(돌려주는 함수가 그 뒤처리)
    const decide = async () => {
      savedAt = d.saved; notices0 = noticed.get(d) || 0;
      if (stale()) return;
      let r;
      if (given) {
        // 지우기(del)는 메모리를 건드리지 않는다 — 쓰기 직전 검사 뒤 휴지통으로만(syncNow 가 탭·문서를 정리). 큰 글(big)은 메모리에 모아 합치지 않고 디스크에 쓴 뒤 아래에서 읽어 사본 길로
        if (!given.del && !given.big) r = decodeText(given.bytes);
        if (!given.big && !(await given.check())) { status = "defer"; return; }
        if ((await given.write()) === false) { status = "defer"; return; } // 큰 글은 write 가 검사까지 한다. 실패하면 받기가 실패로 끝나 다음 동기화가 다시 받는다(메모리는 그대로). 비 UTF-8 판도 여기서 받고 아래에서 bad 로 바꾼다
        status = true;
        if (given.del || stale()) return;
      }
      // 읽지 못하면 디스크 상태를 모르므로 저장을 멈추고(d.hold) 다음 다시 읽기·자동 저장·닫기가 다시 읽는다. 바깥에서 지워졌으면 지킬 바깥 판이 없어 멈춘 저장을 푼다(입력은 저장이 그 이름으로 다시 만든다)
      const readFailed = async (e) => {
        if (stale()) return;
        const gone = !(await vault.exists(path).catch(() => true));
        if (stale()) return;
        if (gone) { const wasBad = d.bad; d.bad = false; release(d.hold); if (wasBad) redraw(); } // 지킬 바깥 판이 없으니 읽기 전용(bad)도 함께 푼다 — 입력이 원래 이름에 저장된다
        else if (!d.hold) d.hold = { why: "unread", outer: null, busy: null };
        ui.toast(`'${basename(path)}' 을(를) 다시 읽지 못해 화면의 글을 그대로 두었어요${gone ? "" : "(저장은 다시 읽을 때까지 보류)"}: ${errText(e)}`, "warn", 8000);
      };
      try {
        if (!given || given.big) {
          try { const bytes = await vault.read(path); size = bytes.length; r = decodeText(bytes); } catch (e) { return await readFailed(e); }
        } else if (r) size = given.bytes.length;
        if (stale()) return;
        const theirs = r.text;
        // 감시가 먼저 읽은 바깥 판(seen)이 진행 중이던 내 저장에 덮여 디스크에서 사라졌으면 사본으로 남긴다(덮는 쪽을 막을 수는 없어 잃을 수 있는 순간에 사본)
        const seen = d.hold?.seen;
        if (seen && seen.text !== seen.saved && seen.text !== theirs && seen.text !== d.text && theirs === d.saved) {
          let cpath;
          try { cpath = await copyOf(seen.text, d.bom, undefined, seen.bytes); } catch (e) { if (!V.closed) ui.toast(`'${basename(path)}' 의 바깥 판을 사본으로 남기지 못해 저장을 보류했어요(다시 읽으면 다시 시도해요): ${errText(e)}`, "err", 10000); return; }
          if (d.hold) d.hold.seen = null;
          if (!V.closed) ui.toast(`'${basename(path)}' 이(가) 저장 중에 바깥에서도 바뀌었어요. 바깥 판은 '${basename(cpath)}' 에 남겼어요.`, "warn", 12000);
          if (stale()) return;
        }
        if (r.bad) {
          // 바깥에서 UTF-8 이 아닌 글로 바뀜 — 사본 성공 여부와 무관하게 먼저 읽기 전용(bad)으로 막는다. 저장 안 된 편집은 사본으로
          const msg = `'${basename(path)}' 이(가) 바깥에서 UTF-8 이 아닌 글로 바뀌어 읽기만 해요.`;
          if (d.bad && !d.dirty) release(d.hold);
          if (d.bad && (!d.dirty || d.hold?.busy)) return; // 남길 편집이 없거나 사본을 만드는 중. 사본이 실패해 dirty 로 남았으면 아래에서 다시 시도
          if (!d.bad) {
            d.bad = true;
            timers.clearTimeout(pendingSave.get(path)); pendingSave.delete(path);
            if (!d.dirty) {
              d.text = theirs; d.saved = theirs; release(d.hold);
              ui.paneMarkDirty(path, false); ui.updateStatus(); redraw();
              ui.toast(msg, "warn", 10000);
              return;
            }
            redraw();
          }
          const m = claim(null), badSaved = d.saved;
          return guard(m, async () => {
            try {
              let kept, done;
              for (;;) {
                while (done !== d.text) { done = d.text; kept = await copyOf(done, d.bom, kept); } // 사본 쓰는 사이 더 친 글까지
                const fin = await V.run(path, async () => {
                  if (V.closed || docs.get(path) !== d) return "gone";
                  if (!d.bad || d.saved !== badSaved) { release(m); return "moved"; } // 그 사이 UTF-8 로 돌아왔거나 다른 읽기가 기준을 바꿨다 — 사본은 남기고 본문은 건드리지 않는다
                  if (d.text !== done) return "again";
                  d.text = theirs; d.saved = theirs; d.dirty = false;
                  release(m);
                  ui.paneMarkDirty(path, false); ui.updateStatus(); redraw();
                  return "ok";
                });
                if (fin !== "again") break;
              }
              if (!V.closed) ui.toast(msg + ` 저장 안 된 편집은 '${basename(kept)}' 에 남겼어요.`, "warn", 12000);
            } catch (e) { if (!V.closed) ui.toast(msg + ` 저장 안 된 편집을 사본으로 남기지 못해 저장을 보류했어요(화면에는 그대로 있어요, 다시 읽으면 다시 시도해요): ${errText(e)}`, "err", 12000); }
          });
        }
        const wasBad = d.bad;
        if (wasBad) d.bad = false; // 바깥에서 UTF-8 로 돌아옴 — 다시 편집할 수 있다
        d.bom = r.bom;
        if (theirs === d.saved && !wasBad) { release(d.hold); return; } // 바깥에서 바뀐 게 없다(내 저장의 메아리 포함)
        if (theirs === d.text) { d.saved = theirs; d.dirty = false; release(d.hold); ui.paneMarkDirty(path, false); ui.updateStatus(); if (wasBad) redraw(); return; }
        if (!d.dirty) { d.text = theirs; d.saved = theirs; release(d.hold); if (wasBad) redraw(); else show(theirs); return; }
        // 저장 안 된 편집이 있는데 바깥 판이 달라졌다: 세 방향으로 합치고, 겹치면 화면의 편집은 그대로 두고 바깥 판을 충돌 사본으로 남긴다
        const merged = given?.big || [size, d.saved.length, d.text.length].some(isBig) ? null : mergeText(path, d.saved, d.text, theirs); // 큰 글은(받은 큰 파일·읽은 글 같은 기준) 메모리에서 합치지 않는다 — 두 판을 사본으로 모두 남긴다
        if (merged !== null) {
          d.saved = theirs;
          release(d.hold);
          show(merged);
          edit(path, merged); // 합친 글 저장 예약
          ui.toast(`'${basename(path)}' 의 바깥 변경을 내 편집과 합쳤어요.`, "info", 6000);
          return;
        }
        if (d.hold?.busy && d.hold.outer === theirs) return; // 같은 바깥 판의 사본을 이미 만드는 중
        const m = claim(theirs);
        return guard(m, async () => {
          try {
            const cpath = await copyOf(theirs, d.bom);
            await V.run(path, async () => {
              if (stale()) { // 사본을 만드는 사이 다른 읽기가 기준을 바꾸었거나 볼트가 바뀌었다 — 디스크 기준을 건드리지 않는다
                release(m);
                if (!V.closed) ui.toast(`'${basename(path)}' 이(가) 바깥에서도 바뀌어 겹쳤어요. 바깥 판은 '${basename(cpath)}' 에 남겼어요.`, "warn", 12000);
                return;
              }
              d.saved = theirs; // 디스크 기준을 바깥 판으로 — 다음 저장은 이 이름을 내 편집으로 덮고, 같은 바깥 판으로 사본이 또 생기지 않게
              d.dirty = d.text !== d.saved; // 사본을 만드는 사이 실행 취소로 옛 저장판까지 돌아갔어도 그 글을 저장해야 한다
              release(m);
              ui.paneMarkDirty(path, d.dirty); ui.updateStatus();
              if (d.dirty) await writeDoc(path); // 사본을 만드는 동안 막아 둔 저장(명시적 저장 포함)을 바로 한다
              ui.toast(`'${basename(path)}' 이(가) 바깥에서도 바뀌어 겹쳐요. 바깥 판은 '${basename(cpath)}' 에 남겼고, 화면의 편집을 저장하면 이 노트는 내 편집이 돼요.`, "warn", 12000);
            });
          } catch (e) { if (!V.closed) ui.toast(`'${basename(path)}' 의 바깥 판을 사본으로 남기지 못해 저장을 보류했어요(다시 읽으면 다시 시도해요): ${errText(e)}`, "err", 10000); }
        });
      } catch (e) { if (!stale()) ui.toast(`'${basename(path)}' 을(를) 다시 읽지 못해 화면의 글을 그대로 두었어요: ${errText(e)}`, "warn", 8000); }
    };
    const after = await V.run(path, decide);
    if (after) await after();
    return given ? status : undefined;
  }

  return V;
}
