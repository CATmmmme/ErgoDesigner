// 계산기 팩의 계산 파일(R0768, 처음은 R0762: 한 건 = 파일 하나, 그 PC 에만)의 화면 없는 논리: 자동 저장 순서 · 되돌리기.
// 앱은 봉투 {tool, format, name, list, data} 만 안다 — data 는 팩 화면의 상태로 풀이하지 않는다. 파일은 Rust 명령 calcfile_*. 고전 스크립트: window.padCalcFiles.
(function (root) {
  "use strict";
  const SAVE_DELAY_MS = 800;
  const UNNAMED = "이름 없는 계산";
  const UNDO_STEPS = 100;
  const TONES = new Set(["ok", "warn", "error"]);

  /** 파일이 없다는 답인가(Rust calcfile.rs 의 글). */
  const isGone = (why) => String(why).includes("계산 파일이 없습니다");
  /** 칸 순서와 무관한 글 — 문서·파일을 거치며 순서가 바뀐 같은 내용을 같다고 본다. */
  const canon = (v) => JSON.stringify(v, (_, x) => (x && typeof x === "object" && !Array.isArray(x) ? Object.fromEntries(Object.keys(x).sort().map((k) => [k, x[k]])) : x));
  const same = (a, b) => canon(a) === canon(b);
  /** 화면이 준 목록 글을 파일 한도(4칸, 200자)에 맞춘다. 모양이 틀린 칸은 뺀다. */
  const cleanList = (list) => (Array.isArray(list) ? list : []).filter((c) => c && typeof c.label === "string" && typeof c.text === "string").slice(0, 4)
    .map((c) => ({ label: [...c.label].slice(0, 200).join(""), text: [...c.text].slice(0, 200).join(""), ...(TONES.has(c.tone) ? { tone: c.tone } : {}) }));

  /**
   * 계산 한 건의 저장. write({id, tool, format, name, list, data, baseRev}) → {id, rev}. 바뀐 뒤 SAVE_DELAY_MS 에 한 번, 쓰기는 한 번에 하나(새 파일의 id 를 받은 뒤 다음 쓰기).
   * record: 연 파일(없으면 새 계산). freeName(base) → 겹치지 않는 이름: 이름을 안 고친 새 계산의 첫 저장 이름.
   * 화면이 '손대지 않음'(blank)이라 하고 이름도 안 고친 새 계산은 파일을 만들지 않는다. "changed:" 오류(다른 곳에서 바뀜)면 더 쓰지 않고 status "conflict".
   * status: "clean"|"pending"|"saving"|"saved"|"error"|"conflict".
   */
  function createEntry({ write, tool, format, record = null, data = record?.data ?? null, list = record?.list ?? null, blank = !record && !list, name = record?.name ?? "새 계산", freeName = null, delay = SAVE_DELAY_MS, timers = root, onStatus = () => {} }) {
    // version·saved: 내용(data·이름)의 판. refresh: 내용은 그대로이고 파일의 목록 글만 지금 답과 다르다.
    let version = 0, saved = 0, refresh = false, timer = null, writing = null, dead = false, named = false;
    // listFor: e.list 가 답인 내용. stored: 파일에 적힌 목록 글. 답을 못 받은 내용을 쓸 때는 목록 글을 비운다.
    let listFor = list ? canon(data) : null;
    let stored = JSON.stringify(record?.list ?? null);
    const e = {
      id: record?.id ?? null, rev: record?.rev ?? null, name, tool, format: record?.format ?? format, data, list, blank,
      status: record ? "saved" : "clean", error: "",
      get dirty() { return version > saved; },
      /** 내용이 바뀐 횟수(끝내기 경고 뒤 더 고쳤는지 본다). */
      get version() { return version; },
      /** 계산 파일이 없어진 충돌인가(다시 읽을 것이 없다). */
      get missing() { return e.status === "conflict" && isGone(e.error); },
      /** 지금 내용의 답인 목록 글, 아니면 null. */
      get current() { return listFor === canon(e.data) ? e.list : null; },
      /** 새 계산의 첫 내용(화면이 정한 빈 상태)을 받는다 — 고친 것이 아니다. */
      seed(first, by = e.format) { e.data = first; e.format = by; },
      /** format: 이 내용을 쓴 화면의 자료 판. 내용이 그대로면 옛 번호를 지킨다 — 옛 모양에 새 번호가 붙으면 다시 못 읽는다. */
      edit(change) {
        const { data: next = e.data, name: nextName = e.name, format: by = e.format } = change;
        if ("blank" in change) e.blank = change.blank === true;
        if (nextName === e.name && same(next, e.data)) return;
        if (nextName !== e.name) named = true;
        if (!same(next, e.data)) e.format = by;
        e.data = next;
        e.name = nextName;
        version += 1;
        schedule();
      },
      /** 화면이 forData 의 목록 글을 냈다. 지금 내용의 것이면 바꾸고, 파일에 적힌 것과 다르면 다시 쓴다. 손대지 않은 새 계산은 파일을 만들지 않는다. */
      result(forData, next) {
        if (!same(forData, e.data)) return;
        listFor = canon(e.data);
        e.list = cleanList(next);
        if (JSON.stringify(e.list) !== stored && (version > 0 || e.id !== null)) {
          refresh = true;
          schedule();
        }
      },
      /** 파일이 다른 곳에서 바뀐 것을 알았다: 더 쓰지 않고 '다시 읽기 / 사본으로 저장' 을 묻게 한다. */
      conflict(why) {
        timers.clearTimeout(timer);
        e.error = why;
        set("conflict");
      },
      /** 아직 파일이 없고 이름을 안 고쳤으면 저장해 둔 계산과 겹치지 않는 이름으로. */
      async suggest() {
        if (!freeName) return;
        const free = await freeName(name);
        if (e.id !== null || named || e.name === free) return;
        e.name = free;
        onStatus(e);
      },
      /** 남은 것을 지금 쓴다. force 는 손대지 않은 것도 파일로. 참 = 잃을 것이 없다(목록 글만 고쳐 쓰다 못 한 것은 잃는 것이 아니다 — '저장 실패' 로 치지 않고 다음 답·저장 때 함께 간다). */
      async flush({ force = false, now = false } = {}) {
        timers.clearTimeout(timer);
        while (writing) await writing;
        if (dead) return true;
        if (e.status === "conflict") return false;
        if (!force && version === saved && !refresh) return true;
        if (!force && e.id === null && !named && e.blank) { saved = version; refresh = false; set("clean"); return true; }
        const at = version;
        const listOnly = !force && version === saved;
        refresh = false;
        const sent = e.current ?? [];
        const { data, format: by } = e; // 이름을 정하는 동안 더 고쳐도 at 때의 내용을 쓴다
        set("saving");
        writing = (async () => {
          if (e.id === null && !named && !now) await e.suggest(); // now: 화면이 사라지는 중 — 기다리지 않고 쓴다
          return write({ id: e.id, tool, format: by, name: e.name.trim() || UNNAMED, list: sent, data, baseRev: e.rev });
        })().then(
          (r) => {
            e.id = r.id; e.rev = r.rev; saved = at; stored = JSON.stringify(sent); e.error = "";
            if (e.current && JSON.stringify(e.current) === stored) refresh = false;
            set(version === saved && !refresh ? "saved" : "pending");
            return true;
          },
          (err) => {
            if (listOnly) { set(version === saved ? "saved" : "pending"); return true; }
            e.error = String(err?.message || err);
            set(/(^|\s)changed:/.test(e.error) ? "conflict" : "error");
            return false;
          },
        ).finally(() => { writing = null; });
        const ok = await writing;
        return ok && (version > saved || refresh) ? e.flush() : ok;
      },
      /** 충돌 뒤 "사본으로 저장": 원본은 두고 새 파일로. 파일이 없어진 것이면 suffix "" 로 지금 이름 그대로 새로 저장한다. */
      saveCopy(suffix = " 사본") {
        e.id = null;
        e.rev = null;
        e.name = `${e.name}${suffix}`;
        named = true;
        set("pending");
        return e.flush({ force: true });
      },
      /** 버린다(지우기·다시 읽기): 더 쓰지 않는다. 쓰는 중이면 끝난 뒤 풀린다. */
      async discard() {
        dead = true;
        timers.clearTimeout(timer);
        while (writing) await writing;
      },
    };
    function set(status) { e.status = status; onStatus(e); }
    function schedule() {
      if (dead) return;
      timers.clearTimeout(timer);
      if (e.status !== "conflict") {
        timer = timers.setTimeout(() => e.flush(), delay);
        if (!writing) set("pending");
      }
    }
    return e;
  }

  /** 되돌리기 쌓기. 상태는 통째로 쥔다. group 이 앞과 같은 바뀜은 한 단계로 묶는다(끌기·한 칸에 이어 치기). */
  function createHistory(state, limit = UNDO_STEPS) {
    const past = [], future = [];
    let last = canon(state), open = null;
    return {
      record(next, group = null) {
        const now = canon(next);
        if (now === last) return;
        if (!group || group !== open) {
          past.push(last);
          if (past.length > limit) past.shift();
          open = group;
        } else if (now === past.at(-1)) { // 치다가 제자리로 돌아오면 단계가 없다
          past.pop();
          open = null;
        }
        future.length = 0;
        last = now;
      },
      end() { open = null; },
      /** 한 단계 옮긴 상태. 더 없으면 undefined. */
      step(back) {
        const from = back ? past : future;
        if (!from.length) return undefined;
        (back ? future : past).push(last);
        last = from.pop();
        open = null;
        return JSON.parse(last);
      },
    };
  }

  const api = { SAVE_DELAY_MS, UNNAMED, isGone, same, cleanList, createEntry, createHistory };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padCalcFiles = api;
})(typeof window !== "undefined" ? window : globalThis);
