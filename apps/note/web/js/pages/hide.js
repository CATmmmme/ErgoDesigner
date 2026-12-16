// 페이지 목록에서 숨기기(사용자 2026-10-25 "페이지노트에서 숨기기기능 추가" · "숨긴페이지만 따로 보는 기능도 같이", 고른 방식 '목록에서 숨기기').
// 파일은 그대로 두고 왼쪽 페이지 나무에서만 뺀다 — 링크·찾기·빠른 이동은 그대로. 목록은 볼트 설정 .odyssey/app.json 의 hiddenPages(기기끼리 동기화).
// 순수 함수만(DOM 없음, node 시험).

/** 항목 e 가 경로 p 를 가리나: 같은 경로, 폴더 e 의 안, 페이지 'e.md' 의 하위('e/…') */
export function coveredBy(e, p) {
  if (!e || !p) return false;
  if (p === e || p.startsWith(e + "/")) return true;
  return e.endsWith(".md") && p.startsWith(e.slice(0, -3) + "/");
}

/** 숨긴 목록 list 로 p 가 숨겨지나 */
export function isHiddenPage(list, p) {
  return Array.isArray(list) && list.some((e) => coveredBy(e, p));
}

/** 숨기기(on=true)·풀기(on=false) 한 새 목록. 이미 위에서 가린 경로는 더하지 않고, 새로 더한 것이 가리는 하위 항목은 뺀다. 이름순 */
export function setHiddenPages(list, paths, on) {
  let out = (Array.isArray(list) ? list : []).filter((e) => typeof e === "string" && e);
  for (const p of paths) {
    if (!p) continue;
    if (on) {
      if (out.some((e) => coveredBy(e, p))) continue;
      out = out.filter((e) => !coveredBy(p, e));
      out.push(p);
    } else out = out.filter((e) => e !== p);
  }
  return [...new Set(out)].sort((a, b) => a.localeCompare(b, "ko"));
}

/** 지금 볼트에 있는 숨긴 항목만(지운·옮긴 것은 뺀다) */
export function liveHidden(list, exists) {
  return (Array.isArray(list) ? list : []).filter((e) => typeof e === "string" && e && exists(e));
}

/**
 * 그래프 입력에서 숨긴 노트 빼기(사용자 2026-10-25 "숨긴목록에 포함된 건 그래프뷰에 안 나오게") — 노드와 그 노드로 가는 연결선 모두.
 * input: {notes: Map(path → {links, tags}), files: [path]}. keep: 빼지 않을 경로(지역 그래프의 지금 노트). 새 객체를 돌려준다
 */
export function graphWithoutHidden(input, list, keep = null) {
  if (!Array.isArray(list) || !list.length) return input;
  const hid = (p) => p !== keep && isHiddenPage(list, p);
  const notes = new Map();
  for (const [p, info] of input.notes) {
    if (hid(p)) continue;
    notes.set(p, { ...info, links: (info.links || []).filter((l) => !(l.resolved && hid(l.resolved))) });
  }
  return { ...input, notes, files: (input.files || []).filter((p) => !hid(p)) };
}

// ---------- 경로 따라가기(사용자 2026-10-25 "숨긴 페이지를 이름 바꾸거나 옮겨도 숨김 유지") ----------

const cleanList = (list) => (Array.isArray(list) ? list : []).filter((e) => typeof e === "string" && e);

/** 옮김 pairs [{from,to}] (폴더면 그 안까지, 페이지 'a.md' 의 하위 폴더 'a' 는 따로 한 쌍)에 맞춰 숨김 목록 경로를 고친 새 목록 */
export function remapHidden(list, pairs) {
  const src = cleanList(list);
  const ps = (pairs || []).filter((m) => m && m.from && m.to && m.from !== m.to);
  const moved = src.map((e) => {
    for (const { from, to } of ps) {
      if (e === from) return to;
      if (e.startsWith(from + "/")) return to + e.slice(from.length);
    }
    return e;
  });
  return setHiddenPages([], moved, true);
}

/** 휴지통으로 간 경로들(gone, 그 안까지)을 숨김 목록에서 뺀다. 돌려줌 {list, dropped} — dropped 는 되살리기(Ctrl+Z) 때 다시 넣는다 */
export function dropHidden(list, gone) {
  const src = cleanList(list);
  const g = (gone || []).filter(Boolean);
  const hit = (e) => g.some((p) => e === p || e.startsWith(p + "/"));
  return { list: src.filter((e) => !hit(e)), dropped: src.filter(hit) };
}

/**
 * 바깥에서 바뀐 것(설치형 파일 감시·동기화로 받은 옮김) 따라가기 — 보수적으로만.
 * before·after: 바뀌기 전·뒤 볼트 경로 모음(파일·폴더, Set). 숨긴 항목이 사라졌고 새로 생긴 것 중 같은 이름(마지막 조각)이
 * 딱 하나(휴지통 후보도 없이)면 그리로 옮기고, 휴지통(.trash/) 안에만 있으면 뺀다. 그 밖(이름까지 바뀐 바깥 옮김·애매함)은 그대로 둔다.
 * 돌려줌 {list, changed}
 */
export function followExternal(list, before, after) {
  const src = cleanList(list);
  const gone = src.filter((e) => before.has(e) && !after.has(e));
  if (!gone.length) return { list: src, changed: false };
  const fresh = [...after].filter((p) => !before.has(p));
  const base = (p) => p.slice(p.lastIndexOf("/") + 1);
  const pairs = [], trashed = [];
  for (const e of gone) {
    const same = fresh.filter((p) => base(p) === base(e));
    const live = same.filter((p) => !p.startsWith(".trash/"));
    if (live.length === 1 && same.length === 1) pairs.push({ from: e, to: live[0] }); // 휴지통 후보가 함께 있으면 옮김인지 버림인지 몰라 보류
    else if (!live.length && same.length) trashed.push(e);
  }
  if (!pairs.length && !trashed.length) return { list: src, changed: false };
  const out = remapHidden(dropHidden(src, trashed).list, pairs);
  return { list: out, changed: out.join("\n") !== src.join("\n") };
}
