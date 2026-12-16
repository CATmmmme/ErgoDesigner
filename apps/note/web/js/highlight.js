// 코드 강조 — 주석·글·숫자·예약어만 가른다(직접 짠 가벼운 판).
import { escapeHtml } from "./sanitize.js";

const KW = {
  js: "async await break case catch class const continue debugger default delete do else export extends false finally for from function if import in instanceof let new null of return static super switch this throw true try typeof undefined var void while with yield interface type enum implements private public protected readonly as",
  py: "and as assert async await break class continue def del elif else except False finally for from global if import in is lambda None nonlocal not or pass raise return True try while with yield match case self",
  c: "auto break case char const continue default do double else enum extern float for goto if int long register return short signed sizeof static struct switch typedef union unsigned void volatile while class public private protected virtual template typename namespace using new delete true false null nullptr bool string var fn let mut impl pub use mod match struct trait func package import go defer select chan map range interface type return",
  sh: "if then else elif fi for while do done case esac function in return export local echo exit set unset source",
  sql: "select from where and or not insert into values update set delete create table drop alter index join left right inner outer on group by order having limit as distinct null is in like between union all case when then else end primary key",
  css: "",
};
const ALIAS = { javascript: "js", ts: "js", typescript: "js", jsx: "js", tsx: "js", json: "js", mjs: "js",
  python: "py", py: "py", c: "c", cpp: "c", "c++": "c", h: "c", java: "c", cs: "c", csharp: "c", go: "c", rust: "c", rs: "c", kotlin: "c", swift: "c",
  bash: "sh", sh: "sh", shell: "sh", zsh: "sh", powershell: "sh", ps1: "sh", sql: "sql", css: "css", scss: "css" };

function rules(fam) {
  // 닫히지 않은 /* 는 끝까지 주석 — 시작마다 나머지를 다시 찾는 제곱 시간을 막는다
  const com = fam === "py" || fam === "sh" ? "#[^\\n]*" : fam === "sql" ? "--[^\\n]*|/\\*[\\s\\S]*?(?:\\*/|$)" : "//[^\\n]*|/\\*[\\s\\S]*?(?:\\*/|$)";
  const str = fam === "py" ? `"""[\\s\\S]*?"""|'''[\\s\\S]*?'''|"(?:\\\\.|[^"\\\\\\n])*"|'(?:\\\\.|[^'\\\\\\n])*'`
    : "`(?:\\\\.|[^`\\\\])*`|\"(?:\\\\.|[^\"\\\\\\n])*\"|'(?:\\\\.|[^'\\\\\\n])*'";
  return new RegExp(`(${com})|(${str})|(\\b\\d[\\d_]*(?:\\.\\d+)?(?:e[+-]?\\d+)?\\b|\\b0x[0-9a-f]+\\b)|([A-Za-z_$][\\w$]*)`, "gi");
}

export function highlight(code, lang) {
  const l = String(lang || "").toLowerCase();
  const fam = Object.hasOwn(ALIAS, l) ? ALIAS[l] : Object.hasOwn(KW, l) ? l : undefined; // 자기 키만: constructor 같은 상속 속성은 언어가 아니다
  if (!fam) return escapeHtml(code);
  const kw = new Set(KW[fam].split(" ").filter(Boolean).map((w) => (fam === "sql" ? w.toLowerCase() : w)));
  const re = rules(fam);
  let out = "", last = 0, m;
  while ((m = re.exec(code))) {
    out += escapeHtml(code.slice(last, m.index));
    const t = escapeHtml(m[0]);
    if (m[1]) out += `<span class="hl-com">${t}</span>`;
    else if (m[2]) out += `<span class="hl-str">${t}</span>`;
    else if (m[3]) out += `<span class="hl-num">${t}</span>`;
    else if (kw.has(fam === "sql" ? m[4].toLowerCase() : m[4])) out += `<span class="hl-kw">${t}</span>`;
    else out += t;
    last = m.index + m[0].length;
  }
  return out + escapeHtml(code.slice(last));
}
