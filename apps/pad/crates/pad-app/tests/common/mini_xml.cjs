// 시험용 작은 엄격 XML 읽개 — 진짜 DOMParser("image/svg+xml") 대역. 노드가 없는 환경(node 시험)에서 sanitizeSvg 를 돌리려는 것이라 브라우저처럼 거절해야 한다:
// 짝 안 맞는 태그·뿌리 둘·따옴표 없는 속성 값·값 없는 속성·같은 속성 두 번·속성 값 안 `<`·모르는 `&` 참조는 모두 parsererror 가 된다(진짜 크롬 판정은 books_screen.mjs 가 같은 표본으로 다시 본다).
// 지원: 요소 이름 공간(xmlns·xmlns:접두어)·속성 값 공백 정규화·글자 참조. 주석·CDATA·처리 지시는 Rust 쪽과 같이 이 읽개가 다루지 않고 parsererror 로 본다(표본에서 정화 앞단이 어차피 허용 요소 아님으로 거른다).
const SVG_NS = "http://www.w3.org/2000/svg";
const ENT = { lt: "<", gt: ">", amp: "&", quot: '"', apos: "'" };

function decode(s) {
  return s.replace(/&([^;&\s]{1,10});|&/g, (m, e) => {
    if (e === undefined) throw new Error("bare &");
    if (ENT[e] !== undefined) return ENT[e];
    const num = /^#x([0-9a-fA-F]+)$/.exec(e) || /^#([0-9]+)$/.exec(e);
    if (!num) throw new Error("unknown entity " + e);
    const cp = parseInt(num[1], e[1] === "x" ? 16 : 10);
    if (!cp || cp > 0x10ffff) throw new Error("bad char ref");
    return String.fromCodePoint(cp);
  });
}

function parse(text) {
  const root = { nodeType: 9, childNodes: [] };
  const stack = [{ node: root, ns: { "": null, xml: "http://www.w3.org/XML/1998/namespace" } }];
  let i = 0;
  while (i < text.length) {
    if (text[i] !== "<") {
      const j = text.indexOf("<", i);
      const raw = text.slice(i, j < 0 ? text.length : j);
      i = j < 0 ? text.length : j;
      const top = stack.at(-1);
      if (top.node === root) { if (raw.trim()) throw new Error("text outside root"); continue; }
      top.node.childNodes.push({ nodeType: 3, nodeValue: decode(raw) });
      continue;
    }
    if (text[i + 1] === "/") {
      const e = text.indexOf(">", i);
      const name = text.slice(i + 2, e).trim();
      const top = stack.pop();
      if (stack.length === 0 || top.node.qname !== name) throw new Error("mismatched close");
      i = e + 1;
      continue;
    }
    const m = /^<([A-Za-z_][\w:.-]*)/.exec(text.slice(i));
    if (!m) throw new Error("bad tag");
    const qname = m[1];
    let k = i + m[0].length;
    const attrs = [];
    let selfClose = false;
    for (;;) {
      while (/\s/.test(text[k] || "")) k++;
      if (k >= text.length) throw new Error("unterminated tag");
      if (text[k] === ">") { k++; break; }
      if (text[k] === "/" && text[k + 1] === ">") { selfClose = true; k += 2; break; }
      const am = /^([^\s=>/"']+)\s*=\s*("([^"<]*)"|'([^'<]*)')/.exec(text.slice(k));
      if (!am) throw new Error("bad attribute");
      if (attrs.some((a) => a.name === am[1])) throw new Error("duplicate attribute");
      const val = decode((am[3] ?? am[4]).replace(/[\t\n\r]/g, " "));
      attrs.push({ name: am[1], value: val });
      k += am[0].length;
    }
    const parent = stack.at(-1);
    if (parent.node === root && root.childNodes.length) throw new Error("two roots");
    const ns = { ...parent.ns };
    for (const a of attrs) {
      if (a.name === "xmlns") ns[""] = a.value;
      else if (a.name.startsWith("xmlns:")) ns[a.name.slice(6)] = a.value;
    }
    const [pre, local] = qname.includes(":") ? qname.split(":") : ["", qname];
    if (pre && !(pre in ns)) throw new Error("undeclared prefix");
    for (const a of attrs) { const p = a.name.includes(":") ? a.name.split(":")[0] : ""; if (p && p !== "xmlns" && !(p in ns)) throw new Error("undeclared attr prefix"); }
    const node = { nodeType: 1, qname, localName: local, namespaceURI: ns[pre], attributes: attrs, childNodes: [] };
    parent.node.childNodes.push(node);
    if (!selfClose) stack.push({ node, ns });
    i = k;
  }
  if (stack.length !== 1 || !root.childNodes.length) throw new Error("no root or unclosed");
  return root.childNodes[0];
}

/** DOMParser 대역: 못 읽으면 `<parsererror>` 를 가진 문서를 돌려준다(브라우저 모양). */
class MiniDOMParser {
  parseFromString(text) {
    try { return { documentElement: parse(text), getElementsByTagName: () => [] }; } catch {
      const bad = { nodeType: 1, localName: "parsererror", namespaceURI: "x", attributes: [], childNodes: [] };
      return { documentElement: bad, getElementsByTagName: (n) => (n === "parsererror" ? [bad] : []) };
    }
  }
}
module.exports = { MiniDOMParser, SVG_NS };
