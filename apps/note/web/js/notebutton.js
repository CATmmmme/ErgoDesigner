// 템플릿 단추(SPEC 5절): ```odyssey-button 펜스 안 YAML(label, template, target, name) → 눌러 템플릿으로 새 노트.
// 순수 함수만(node 시험). 파일은 그대로 md — 다른 앱에선 코드 블록으로 보인다.
import { parseYaml, YamlError } from "./db/yaml.js";
import { normalizeFolder } from "./db/dbspec.js";
import { ymd, hm } from "./datefmt.js";

const KEYS = ["label", "template", "target", "name"];

function cleanPath(p, label) {
  const s = typeof p === "string" ? p.trim().replace(/^!?\[\[/, "").replace(/\]\]$/, "").split("|")[0].trim() : "";
  if (!s) throw new YamlError(`${label}에는 볼트 안 경로를 써 주세요.`); // [[]] 처럼 벗긴 뒤 빈 것도
  return normalizeFolder(s); // .. ·절대 경로·: 를 거절(폴더 규칙과 같음)
}

/** 펜스 본문 → {label, template, target|null, name|null}. 틀리면 한국어 오류 */
export function parseButtonSpec(source) {
  const v = parseYaml(String(source ?? ""));
  if (v === null || typeof v !== "object" || Array.isArray(v)) throw new YamlError("단추 설정은 이름: 값 형식이어야 해요.");
  for (const k of Object.keys(v)) if (!KEYS.includes(k)) throw new YamlError(`단추에 알 수 없는 설정이 있어요: ${k}`);
  const label = v.label === undefined || v.label === null ? "" : String(v.label).trim();
  const template = cleanPath(v.template, "template");
  const target = v.target === undefined || v.target === null || v.target === "" ? null : normalizeFolder(String(v.target).trim());
  const name = v.name === undefined || v.name === null ? null : String(v.name).replace(/[\\/:*?"<>|#^[\]]/g, " ").trim() || null;
  return { label: label || "새 노트 만들기", template, target, name };
}

/** 템플릿 글의 {{title}}·{{date}}·{{time}} 바꾸기(Obsidian·여러 앱이 쓰는 공개 관례). 나머지는 그대로 */
export function fillTemplate(text, { title = "", now = new Date() } = {}) {
  const date = ymd(now);
  const time = hm(now);
  return String(text).replace(/\{\{\s*(title|date|time)\s*\}\}/g, (_, k) => ({ title, date, time })[k]);
}

/** 새 노트 이름: name 이 있으면 그것 + 날짜, 없으면 템플릿 이름 + 날짜 */
export function buttonNoteName(spec, now = new Date()) {
  const base = spec.name || spec.template.split("/").pop().replace(/\.md$/i, "");
  return `${base} ${ymd(now)}`;
}
