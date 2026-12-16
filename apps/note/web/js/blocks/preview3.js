// 읽기 화면·끼움·내보내기 공용(3차 B): renderMarkdown 이 낸 자리에 목차·진행도·도식·수식을 그리고 파일 크기·페이지 아이콘을 채운다.
// 원문(nb-src)은 지우지 않고 숨김 클래스만 단다 — 내보내기는 SVG·MathML 을 빼므로 거기선 원문이 보인다.
import { tocEntries, taskProgress } from "./notion.js";
import { renderMath } from "./tex.js"; // 4차: KaTeX
import { renderDiagram } from "./diagram.js";
import { blockHost } from "./host.js";
import { snippetOf } from "../pages/core.js";
import { dirname, parseFrontmatter } from "../links.js";
import { coverColorOf } from "../pages/homespec.js";
import { el } from "../dom.js";


/** 할 일 진행도 막대(<progress> — 인라인 스타일 없음) */
export function progressDom(done, total) {
  const wrap = el("div", "nb-progress");
  const bar = el("progress", "nb-progress-bar");
  bar.max = Math.max(1, total);
  bar.value = done;
  bar.setAttribute("aria-label", "할 일 진행도");
  const pct = total ? Math.round((done / total) * 100) : 0;
  wrap.append(bar, el("span", "nb-progress-text", total ? `${done}/${total} 끝 (${pct}%)` : "할 일이 아직 없어요"));
  return wrap;
}

/**
 * 페이지 카드 속(사용자 2026-10-24 "홈 최근 본 페이지 카드처럼"): 아이콘 · 제목 · 첫 줄 · 위치.
 * box 안을 textContent 로만 채운다. 없는 노트는 is-unresolved(점선).
 */
export function fillPageCard(box, { target, alias = "", icon = "" }, path = "") {
  const host = blockHost();
  const info = host.pageInfo ? host.pageInfo(target, path) : null;
  const top = el("span", "nb-pc-top");
  top.append(el("span", "nb-pc-icon", icon || (info && info.icon) || "📄"));
  const cc = info && info.text ? coverColorOf(parseFrontmatter(info.text).data.cover) : null; // 표지 색(사용자 2026-10-25)
  if (cc) top.classList.add("cover-color", "cover-" + cc);
  const body = el("span", "nb-pc-body");
  body.append(el("span", "nb-pc-title", alias || (info && info.title) || target));
  if (info) {
    body.append(el("span", "nb-pc-snip", snippetOf(info.text || "", 70)), el("span", "nb-pc-meta", dirname(info.path) || "맨 위"));
  } else body.append(el("span", "nb-pc-meta", host.pageInfo ? "없는 노트" : target));
  box.replaceChildren(top, body);
  box.classList.toggle("is-unresolved", !info && !!host.pageInfo);
  box.title = info ? info.path : target;
  return box;
}

/** root 안의 3차 B 자리를 그린다. text: 이 화면이 그린 md 원문 */
export function enhancePreview(root, { path = "", text = "" } = {}) {
  const host = blockHost();
  for (const w of root.querySelectorAll(".nb-widget[data-nb]:not(.nb-rendered)")) {
    const kind = w.dataset.nb;
    const src = w.querySelector(":scope > .nb-src")?.textContent ?? "";
    let out = null;
    if (kind === "toc") {
      out = el("nav", "nb-toc");
      out.setAttribute("aria-label", "목차");
      const list = tocEntries(text);
      if (!list.length) out.append(el("div", "nb-toc-empty", "제목이 없어요."));
      for (const t of list) {
        const target = root.querySelector(`[data-line="${t.line}"]`);
        const a = el("a", "nb-toc-item nb-toc-l" + t.level, t.text || "(제목 없음)");
        a.href = target && target.id ? "#" + target.id : "#";
        a.addEventListener("click", (e) => { e.preventDefault(); (root.querySelector(`[data-line="${t.line}"]`) || target)?.scrollIntoView({ block: "start" }); });
        out.append(a);
      }
    } else if (kind === "progress") {
      const p = taskProgress(text);
      out = progressDom(p.done, p.total);
    } else if (kind === "mermaid" || kind === "diagram") {
      out = el("div", "nb-diagram-box");
      renderDiagram(out, src);
    }
    if (out) { w.prepend(out); w.classList.add("nb-rendered"); }
  }
  for (const pre of root.querySelectorAll("pre.math-block:not(.nb-rendered)")) {
    const src = pre.textContent;
    const box = el("span", "nb-math");
    renderMath(box, src, true);
    pre.replaceChildren(box, el("span", "nb-src", src));
    pre.classList.add("nb-rendered");
  }
  for (const sp of root.querySelectorAll("span.math-inline:not(.nb-rendered)")) {
    const src = sp.textContent;
    const box = el("span", "nb-math");
    renderMath(box, src, false);
    sp.replaceChildren(box, el("span", "nb-src", src));
    sp.classList.add("nb-rendered");
  }
  if (host.fileInfo) {
    for (const s of root.querySelectorAll(".nb-file-size[data-vault-file]:not(.nb-filled)")) {
      s.classList.add("nb-filled");
      const card = s.closest(".nb-file-card");
      Promise.resolve(host.fileInfo(card ? card.dataset.href : s.dataset.vaultFile, path)).then((f) => { s.textContent = f ? f.sizeText || "" : "없는 파일"; }, () => {});
    }
  }
  if (host.pageInfo) {
    for (const a of root.querySelectorAll(".nb-page-card:not(.nb-filled)")) {
      a.classList.add("nb-filled");
      const info = host.pageInfo(a.dataset.href, path);
      if (info && info.icon) a.querySelector(".nb-page-icon").textContent = info.icon;
    }
  }
  // 페이지 카드 콜아웃(> [!card-page] [[노트]]) — markdown.js 가 a.nb-pagecard 자리를 낸다
  for (const a of root.querySelectorAll("a.nb-pagecard:not(.nb-filled)")) {
    a.classList.add("nb-filled");
    fillPageCard(a, { target: a.dataset.href || "", alias: a.dataset.alias || "", icon: a.dataset.icon || "" }, path);
  }
  return root;
}
