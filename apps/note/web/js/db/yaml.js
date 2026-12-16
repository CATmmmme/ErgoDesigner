// Deliberately small data-only YAML subset shared by odb and frontmatter.
// 읽기 논리는 Rust 크레이트(core/, WASM)가 하고 옛 판과 출력·오류 글이 같다(R0625 3단계). 옛 JS 구현은 tests/js/legacy/yaml.js.
import { core, wtfIn, fromJson, revive, viaCore, YamlError } from './yamlcore.js';

export { YamlError };

export function assertKey(key, line) {
  if (typeof key !== 'string') throw new YamlError('속성 이름은 비어 있지 않은 한 줄 문자열이어야 해요.', line);
  viaCore('yaml_assert_key', wtfIn(key), line);
  return key;
}

// 글이 아닌 값은 옛 정규식 .test() 처럼 글로 바꿔 본다(호출처는 assertKey 를 거친 글만 넘긴다)
export const coreString = s => core.yaml_core_string(wtfIn(typeof s === 'string' ? s : String(s)));
/** 머리말 키 글(무인용으로 다시 읽어도 같은 글일 때만 따옴표 없이) */
export const keyText = k => {
  if (typeof k === 'string') return viaCore('yaml_key_text', wtfIn(k));
  const s = String(k);
  return viaCore('yaml_key_text', wtfIn(s)) === s ? k : JSON.stringify(k); // 옛 판: 맞으면 받은 값 그대로, 아니면 JSON.stringify(받은 값)
};

export function stripComment(text) {
  if (!text.includes('#')) return text; // 주석 표지가 없으면 훑을 것 없음(경계를 건너지 않는다)
  return viaCore('yaml_strip_comment', wtfIn(text));
}

export function splitMapping(text, flow = false) {
  if (!text.includes(':')) return null;
  const r = core.yaml_split_mapping(wtfIn(text), !!flow);
  return r === undefined ? null : fromJson(r);
}

export function parseScalar(raw, line, depth = 0) {
  if (typeof raw !== 'string') throw new TypeError('YAML 값은 글이어야 해요.');
  return revive(JSON.parse(viaCore('yaml_parse_scalar', wtfIn(raw), line, depth)));
}

export function parseYaml(source) {
  if (typeof source !== 'string') throw new YamlError('YAML 문자열이 필요해요.');
  return revive(JSON.parse(viaCore('yaml_parse', wtfIn(source))));
}
