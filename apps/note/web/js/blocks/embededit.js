// 끼운 블록(![[노트#^id]]) 그 자리 고치기(사용자 2026-10-24): 원본 노트의 그 블록 줄만 바꿔 원본 파일에 저장한다.
// 저장은 사용자가 고쳐서 '저장'(또는 Ctrl+Enter·칸 밖으로)할 때만, 글이 그대로면 쓰지 않는다.
import { isImeKeyEvent } from "../ime.js";
import { blockText, findBlockLine } from "../blockref.js";

const ID_LINE = /^\s*\^([A-Za-z0-9-]+)\s*$/;
const ID_END = /[ \t]+\^([A-Za-z0-9-]+)[ \t]*$/;

/**
 * 파일 글에서 id 블록을 next 로 바꾼 글. 원본 줄을 그대로 찾을 수 없으면(목록 항목 들여쓰기 등) null.
 * 표시 ` ^id` 는 지킨다(줄 끝 표시는 새 글 마지막 줄 끝에, 따로 선 표시 줄은 그대로).
 */
export function replaceBlock(text, id, next) {
  const eol = String(text).includes("\r\n") ? "\r\n" : "\n"; // CRLF 노트는 LF 로 비교하고 원래 줄바꿈으로 저장
  text = String(text).replace(/\r\n/g, "\n");
  const bt = blockText(text, id);
  if (bt === null) return null;
  const lines = String(text).split("\n");
  const at = findBlockLine(text, id);
  if (at < 0) return null;
  const want = bt.split("\n");
  const k = want.length;
  const nl = String(next).replace(/\r/g, "").replace(/\n+$/, "").split("\n");
  const own = ID_LINE.test(lines[at]);
  const strip = (i) => (i === at && !own ? lines[i].replace(ID_END, "") : lines[i]);
  const same = (s) => { for (let j = 0; j < k; j++) if (s + j >= lines.length || strip(s + j) !== want[j]) return false; return true; };
  if (!own) {
    for (let s = Math.max(0, at - k + 1); s <= at; s++) {
      if (s + k - 1 < at || !same(s)) continue;
      const mark = ID_END.exec(lines[at])[0];
      const repl = nl.slice();
      repl[repl.length - 1] = repl[repl.length - 1].replace(/[ \t]+$/, "") + mark;
      return [...lines.slice(0, s), ...repl, ...lines.slice(s + k)].join(eol);
    }
    return null;
  }
  for (let s = at - k; s >= 0; s--) {
    if (!same(s)) continue;
    if (lines.slice(s + k, at).some((l) => l.trim())) return null;
    return [...lines.slice(0, s), ...nl, ...lines.slice(s + k)].join(eol);
  }
  return null;
}

/**
 * 끼움 카드 몸통을 더블클릭하면 그 자리 고치기 칸. host: {readNote(target, from) → {path, text}|null, writeNote(path, text), toast(msg, kind)}
 */
export function enableEmbedEdit(wrap, body, card, fromPath, host) {
  if (!card.sub || !card.sub.startsWith("^") || !host.readNote || !host.writeNote) return;
  const id = card.sub.slice(1);
  body.title = "더블클릭해 원본 블록 고치기";
  body.addEventListener("dblclick", async (e) => {
    if (e.target.closest && e.target.closest("a, button, textarea")) return;
    e.preventDefault(); e.stopPropagation();
    const src = await host.readNote(card.target, fromPath);
    const cur = src ? blockText(src.text, id) : null;
    if (cur === null) { host.toast && host.toast("원본 블록을 찾지 못했어요.", "warn"); return; }
    const box = document.createElement("div");
    box.className = "nb-embed-edit";
    const ta = document.createElement("textarea");
    ta.className = "nb-embed-input";
    ta.value = cur;
    ta.rows = Math.min(12, Math.max(2, cur.split("\n").length + 1));
    ta.setAttribute("aria-label", "끼운 블록 고치기(원본 노트에 저장)");
    const save = document.createElement("button");
    save.type = "button"; save.className = "nb-embed-save"; save.textContent = "저장";
    const cancel = document.createElement("button");
    cancel.type = "button"; cancel.className = "nb-embed-cancel"; cancel.textContent = "취소";
    const note = document.createElement("span");
    note.className = "nb-embed-note"; note.textContent = "원본: " + src.path;
    const foot = document.createElement("div");
    foot.className = "nb-embed-foot";
    foot.append(note, cancel, save);
    box.append(ta, foot);
    const shown = [...body.childNodes];
    body.replaceChildren(box);
    ta.focus();
    let done = false;
    const close = () => { body.replaceChildren(...shown); };
    const commit = async (keep) => {
      if (done) return;
      done = true;
      if (!keep || ta.value === cur) { close(); return; }
      const fresh = await host.readNote(card.target, fromPath);
      const out = fresh ? replaceBlock(fresh.text, id, ta.value) : null;
      if (out === null) { host.toast && host.toast("원본 블록 자리를 찾지 못해 저장하지 않았어요. 원본 노트에서 고쳐 주세요.", "warn"); close(); return; }
      await host.writeNote(fresh.path, out);
      if (wrap.isConnected) close();
    };
    for (const b of [save, cancel]) b.addEventListener("mousedown", (ev) => ev.preventDefault());
    save.addEventListener("click", (ev) => { ev.preventDefault(); ev.stopPropagation(); commit(true); });
    cancel.addEventListener("click", (ev) => { ev.preventDefault(); ev.stopPropagation(); commit(false); });
    ta.addEventListener("keydown", (ev) => {
      if (isImeKeyEvent(ev)) return;
      ev.stopPropagation();
      if (ev.key === "Escape") { ev.preventDefault(); commit(false); }
      else if (ev.key === "Enter" && (ev.ctrlKey || ev.metaKey)) { ev.preventDefault(); commit(true); }
    });
    ta.addEventListener("blur", () => setTimeout(() => { if (!box.contains(document.activeElement)) commit(true); }, 0));
  });
}
