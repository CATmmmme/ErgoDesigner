// 파일 함수의 화면 연결. 파일 읽기·승인·실제 쓰기는 Rust 명령이 맡는다.
(function (root) {
  "use strict";
  const usesFiles = (view) => view?.kind === "math" && /\b(readcsv|readtext|readjson|readwav|readimage|writecsv|writetext|lib|wasm_call|py_call)\s*\(/.test(view.source || "");

  function create({ document, invoke, getDoc, land, say }) {
    const documents = new Map();
    const bands = new WeakMap();
    const stateOf = (id) => {
      if (!documents.has(id)) documents.set(id, { running: null, again: false, writes: new Map(), conflicts: new Set(), approving: new Set(), errors: new Map() });
      return documents.get(id);
    };
    const element = (tag, text) => {
      const node = document.createElement(tag);
      if (text !== undefined) node.textContent = text;
      return node;
    };
    const button = (text, action) => {
      const node = element("button", text);
      node.type = "button";
      node.className = "btn";
      node.addEventListener("click", action);
      return node;
    };
    function paint(id) {
      const doc = getDoc();
      if (doc?.id === id) for (const row of doc.rows.values()) draw(row, id);
    }
    async function approve(id, region, path) {
      if (getDoc()?.id !== id) return;
      const state = stateOf(id);
      if (state.approving.has(path)) return;
      state.approving.add(path);
      state.errors.delete(region);
      paint(id);
      try {
        const picked = await invoke("files_approve_write", { id, path });
        if (getDoc()?.id !== id) return;
        if (typeof picked === "string") await sync(getDoc());
      } catch (e) {
        if (getDoc()?.id === id) {
          state.errors.set(region, String(e));
          say(String(e), true);
        }
      } finally {
        state.approving.delete(path);
        paint(id);
      }
    }
    function draw(row, id = row.docId) {
      if (row.materialized === false || !row.body) return;
      let band = bands.get(row);
      if (!usesFiles(row.view)) {
        if (band) band.box.hidden = true;
        return;
      }
      if (!band || band.body !== row.body) {
        const box = element("div");
        box.className = "band fileio";
        const refresh = button("파일 다시 읽기", () => sync(getDoc()?.id === id ? getDoc() : null));
        const status = element("div");
        status.setAttribute("role", "status");
        box.append(refresh, status);
        row.el.append(box); // 편집기 전환(go)이 본문을 비워도 상태 줄은 남는다.
        band = { body: row.body, box, status };
        bands.set(row, band);
      }
      band.box.hidden = false;
      const state = stateOf(id);
      const lines = [];
      for (const write of state.writes.get(row.view.id) || []) {
        const line = element("p");
        if (state.conflicts.has(write.path)) {
          line.textContent = `같은 경로를 두 영역이 씁니다 — 한 영역만 쓰게 고치세요: ${write.path}`;
        } else if (write.status === "approval_needed") {
          line.append(element("span", `쓰기 승인 필요: ${write.path} `));
          const allow = button("쓰기 승인…", () => approve(id, row.view.id, write.path));
          allow.setAttribute("aria-label", `${write.path} 쓰기 승인…`);
          allow.disabled = state.approving.has(write.path);
          line.append(allow);
        } else if (write.status === "written") line.textContent = `파일에 썼습니다: ${write.path}`;
        else if (write.status === "error") line.textContent = write.message || "파일에 쓰지 못했습니다";
        lines.push(line);
      }
      if (state.errors.has(row.view.id)) lines.push(element("p", state.errors.get(row.view.id)));
      band.status.replaceChildren(...lines);
    }
    function sync(doc) {
      if (!doc || getDoc()?.id !== doc.id || ![...doc.rows.values()].some((row) => usesFiles(row.view))) return Promise.resolve();
      const id = doc.id;
      const state = stateOf(id);
      if (state.running) { state.again = true; return state.running; }
      // 다음 마이크로태스크에서 시작해 진행 약속을 먼저 기록한다. 겹친 요청은 뒤 한 번으로 합친다.
      state.running = Promise.resolve().then(async () => {
        do {
          state.again = false;
          if (getDoc()?.id !== id || ![...getDoc().rows.values()].some((row) => usesFiles(row.view))) break;
          try {
            const reply = await invoke("files_sync", { id });
            if (getDoc()?.id !== id) break;
            if (reply?.status === "untrusted") continue;
            if (reply?.status !== "ok") throw Error(reply?.message || "파일 함수 응답을 읽지 못했습니다");
            for (const update of reply.updates || []) {
              if (getDoc()?.id !== id) break;
              await land(id, update);
            }
            if (getDoc()?.id !== id) break;
            state.writes = new Map();
            state.conflicts.clear();
            state.errors.clear();
            const owners = new Map();
            for (const write of reply.writes || []) {
              if (!state.writes.has(write.region)) state.writes.set(write.region, []);
              state.writes.get(write.region).push(write);
              if (owners.has(write.path) && owners.get(write.path) !== write.region) state.conflicts.add(write.path);
              owners.set(write.path, write.region);
            }
            paint(id);
          } catch (e) {
            if (getDoc()?.id === id) say(String(e), true);
          }
        } while (state.again);
      }).finally(() => { state.running = null; });
      return state.running;
    }
    function edited(id, changed = [], results = {}) {
      if (getDoc()?.id !== id) return;
      const state = stateOf(id);
      // 쓰는 값만 바뀐 편집도 쓰기 영역이 응답에 들어 있으면 상태를 다시 읽는다.
      const touched = [...changed.map((view) => view.id), ...Object.keys(results)];
      const writingChanged = touched.some((region) => state.writes.get(region)?.some((write) =>
        ["written", "approval_needed", "error"].includes(write.status)));
      if (changed.some(usesFiles) || writingChanged) void sync(getDoc());
    }
    return { draw, sync, edited };
  }
  const api = { create, usesFiles };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padFileIO = api;
})(typeof window !== "undefined" ? window : globalThis);
