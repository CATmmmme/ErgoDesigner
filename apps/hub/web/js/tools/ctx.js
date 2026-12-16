// 도구에 넘기는 ctx — 탭(인스턴스) 하나의 창구. 원본 `TabContext`(ui/app.py)와 같은 약속이고, 도구는 api.js 의 공통 함수를 따로 얻지 않고 여기로 쓴다.
//   ctx.id · ctx.tool({key,name,desc,icon}) · ctx.num            탭 id · 도구 정보 · 같은 도구 몇 번째
//   ctx.say(text, level)                                        알림(토스트·상태 줄, status.js) — 이 탭이 보일 때만 내고, 뒤에 있으면 기억해 두었다가 이 탭이 앞에 올 때 한 번 낸다
//   ctx.sectionName(name?) · ctx.section(name?) · ctx.save(values, name?) · ctx.replace(values, name?)   이 인스턴스 설정 섹션(1번 `todo`, 2번부터 `todo#2`)
//   ctx.uiKey(name) · ctx.mem.get(kind, name) · ctx.mem.set(kind, name, value)                     경계 비율·열 너비 기억(`ui.splits`·`ui.columns`, 키 `<탭 id>.<name>`)
//   ctx.addExit(name, fn, {auto}?)                              종료 훅 — 창을 닫을 때 fn(저장)을 부른다. 실패하면 throw → [그래도 종료] 확인. 탭을 닫으면 자동으로 풀린다.
//                                                               auto:true = 저장만 하는 훅(여러 번 불러도 안전·도는 일을 멈추지 않음) — 입력이 멎으면 자동 저장도 부른다(껍데기 탭은 종료 때 이 화면을 기다려 주지 않아, R0714)
//   ctx.onDispose(fn)                                           탭을 닫을 때 부를 정리 함수
//   ctx.setFold({ hidden: () => 접혔나, set: (hidden) => … })   위쪽 메뉴 접기를 틀에 등록(원본 `MenuFold`) — 탭 우클릭 [메뉴 숨기기/보이기]·Ctrl+H 가 이것을 부른다(도구는 Ctrl+H 를 따로 듣지 않는다).
//                                                               도구 안의 [▴]·[≡ 메뉴] 단추는 도구가 그대로 둔다. 저장(`menu_hidden`)은 set 이 한다
import { S } from "../state.js";
import { modalOpen } from "../dom.js";
import { invoke, settingsGet, settingsSave, settingsReplace, notify } from "../api.js";
import { addExitHook } from "../exit.js";

const live = new Map(); // 탭 id → ctx (앞에 온 탭의 기억한 알림을 보이려고)

/** 인스턴스 설정 섹션 이름 — 1번은 도구 key 그대로(0.3.x 호환), n 번은 `key#n` (원본 workspace.section_name) */
const sectionNameOf = (base, num) => (num <= 1 ? base : `${base}#${num}`);

export function makeCtx(id, tool, num) {
  let last = null;       // 보이지 않을 때 받은 마지막 알림 [text, level] — 앞에 오면 한 번 내고 비운다(토스트는 남아 있는 줄이 아니라 같은 알림을 탭마다 되풀이하지 않게)
  let fold = null;       // 도구가 등록한 메뉴 접기
  const cleanups = [];
  const ctx = {
    id, tool, num,
    say(text, level = "") {
      if (ctx.visible()) { last = null; notify(text, level); } else last = [text, level];
    },
    /** 지금 앞(포커스 칸의 활성 탭)에 보이는가 */
    visible() { const ws = S.view?.ws; return !!ws && ws.active[ws.focus] === id; },
    sectionName: (name) => sectionNameOf(name || tool.key, num),
    section: (name) => settingsGet(sectionNameOf(name || tool.key, num)),
    save: (values, name) => settingsSave(sectionNameOf(name || tool.key, num), values),
    replace: (values, name) => settingsReplace(sectionNameOf(name || tool.key, num), values),
    uiKey: (name) => `${id}.${name}`,
    mem: {
      get(kind, name, fallback = null) { const v = S.info.mem?.[kind]?.[`${id}.${name}`]; return v === undefined ? fallback : v; },
      /** 기억 한 칸을 저장한다(화면 사본도 바로 고친다) — 저장이 실패하면 상태 줄에 알리고 false */
      async set(kind, name, value) {
        const key = `${id}.${name}`;
        try { await invoke("ui_mem_set", { kind, key, value }); } catch (e) { notify(`화면 크기 기억을 저장하지 못했습니다 — ${e}`, "error"); return false; }
        ((S.info.mem ||= {})[kind] ||= {})[key] = value;
        return true;
      },
    },
    addExit(name, fn, opts) { cleanups.push(addExitHook(`${id}:${name}`, `${tool.name} ${name}`.trim(), fn, opts)); },
    onDispose(fn) { cleanups.push(fn); },
    setFold(f) { fold = f && typeof f.set === "function" && typeof f.hidden === "function" ? f : null; },
    /** 틀(탭 메뉴·Ctrl+H)이 읽는다 — 등록된 접기 또는 null */
    getFold() { return fold; },
    /** 틀이 탭을 닫을 때 부른다(도구가 부르지 않는다) */
    dispose() { live.delete(id); fold = null; for (const fn of cleanups.splice(0)) { try { fn(); } catch (e) { console.error(e); } } },
    /** 틀이 이 탭이 앞에 올 때 부른다 */
    shown() { if (last) { const [text, level] = last; last = null; notify(text, level); } },
  };
  live.set(id, ctx);
  return ctx;
}

/** 앞에 온 탭의 기억한 알림을 보인다 */
export const showStatusOf = (id) => live.get(id)?.shown();

/** 그 탭이 등록한 메뉴 접기 `{hidden(), set(hidden)}` 또는 null — 탭 우클릭 메뉴가 항목을 보일지 정한다 */
export const foldOf = (id) => live.get(id)?.getFold() ?? null;

/** Ctrl+H — 앞에 보이는 탭(포커스 칸의 활성 탭)이 접기를 등록했으면 접고 편다(원본 `MenuFold._key`: 탭이 앞에 있고 대화 상자가 없을 때). 한 번만 부른다 */
export function installFoldKey() {
  document.addEventListener("keydown", (e) => {
    if (!e.ctrlKey || e.altKey || e.shiftKey || e.metaKey || e.isComposing || e.key.toLowerCase() !== "h") return;
    if (modalOpen()) return;     // 대화 상자가 떠 있으면 건드리지 않는다
    const ws = S.view?.ws, id = ws && ws.active[ws.focus], f = id ? foldOf(id) : null;
    if (!f) return;
    e.preventDefault();
    f.set(!f.hidden());
  });
}
