// 색상 라벨 — 기본 8색과 사용자 태그 색(원본 labeltags). 목록·말풍선은 Rust(`labels_get`)가 만들고 여기는 보관·색 찾기만 한다.
import { labelsGet } from "./api.js";

const cache = new Map(); // scope → { choices, map: Map(key → hex) }

function put(scope, v) {
  cache.set(scope ?? "", { choices: v.choices, map: new Map(v.choices.map((c) => [c.key, c.hex])) });
  return cache.get(scope ?? "");
}

/** 라벨 목록을 새로 읽는다(태그가 바뀌었을 수 있으니 메뉴를 열 때 부른다) → { choices:[{key,hex,text,group,tip}], map } */
export async function loadLabels(scope = null) {
  return put(scope, await labelsGet(scope));
}

/** 색 키 → #rrggbb(점·견본을 그릴 때 — 비동기 없이). 읽어 둔 목록에 있으면 그 값, 없으면 키가 #rrggbb 일 때 그 자체(저장된 데이터에 남은 옛 사용자 색), 아니면 null */
export function labelHex(key, scope = null) {
  if (!key) return null;
  const hit = cache.get(scope ?? "")?.map.get(key);
  if (hit) return hit;
  return /^#[0-9a-fA-F]{6}$/.test(key) ? key.toLowerCase() : null;
}
