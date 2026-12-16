// 마크다운 표 모형·그림 줄·끼운 블록 바꾸기(사용자 2026-10-24) — 순수 함수 시험
import { parseTable, writeTable, setCell, addRow, addCol, deleteRow, deleteCol, duplicateRow, moveRow, moveCol, cellShow } from "../../web/js/blocks/mdtable.js";
import { rewriteImageLine, imageAlias, lineDeleteRange } from "../../web/js/blocks/imagecard.js";
import { replaceBlock } from "../../web/js/blocks/embededit.js";
import { attachmentDir, pastedName, saveImage } from "../../web/js/pasteimage.js";
import { blockText } from "../../web/js/blockref.js";

let pass = 0, fail = 0;
const eq = (name, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (ok) pass++; else fail++;
  console.log((ok ? "ok - " : "not ok - ") + name + (ok ? "" : ` — ${JSON.stringify(got)} ≠ ${JSON.stringify(want)}`));
};

const T = "| 이름 | 값 |\n| --- | :-: |\n| 가 | x\\|y |\n| 나 | 2 |";
const t = parseTable(T);
eq("표 읽기", t, { head: ["이름", "값"], align: ["", "center"], rows: [["가", "x\\|y"], ["나", "2"]] });
eq("\\| 는 보일 때 |", cellShow(t.rows[0][1]), "x|y");
eq("다시 쓰기(구분 줄만 정리)", writeTable(t), T.replace(":-:", ":---:"));
eq("칸 고치기(| 는 \\| 로)", writeTable(setCell(t, 1, 1, "a|b")).split("\n")[3], "| 나 | a\\|b |");
// 사용자가 친 역슬래시+파이프도 저장·다시 보기에서 그대로(이미 이스케이프된 원문으로 보지 않음)
const bs = "a\\|b";
eq("칸 고치기: 친 \\| 왕복", cellShow(parseTable(writeTable(setCell(t, 1, 1, bs))).rows[1][1]), bs);
eq("칸 고치기: 원문 \\| 는 다시 쓰기에서 안 겹침", writeTable(setCell(t, 1, 0, "z")).split("\n")[2], "| 가 | x\\|y |");
eq("행 더하기", addRow(t).rows.length, 3);
eq("열 더하기", addCol(t, 1, "새").head, ["이름", "새", "값"]);
eq("행 지우기", deleteRow(t, 0).rows, [["나", "2"]]);
eq("열 지우기", deleteCol(t, 0).head, ["값"]);
eq("마지막 열은 못 지움", deleteCol(deleteCol(t, 0), 0).head, ["값"]);
eq("행 복제", duplicateRow(t, 0).rows.map((r) => r[0]), ["가", "가", "나"]);
eq("행 옮기기", moveRow(t, 1, 0).rows.map((r) => r[0]), ["나", "가"]);
eq("열 옮기기(정렬도 같이)", [moveCol(t, 1, 0).head, moveCol(t, 1, 0).align], [["값", "이름"], ["center", ""]]);
eq("모자란 칸 채움", parseTable("| a | b |\n|---|---|\n| 1 |").rows, [["1", ""]]);
// 결함 찾기 2026-11-19: 칸 나누기는 읽기 화면(markdown.js)과 같이 — [[노트|별칭]]·`a|b` 안 | 는 칸 안 글자
const W = parseTable("| 노트 | 값 |\n|---|---|\n| [[노트|별칭]] | `a|b` |");
eq("위키 링크·코드 안 | 는 칸을 안 나눔", W.rows, [["[[노트|별칭]]", "`a|b`"]]);
eq("다른 칸 고쳐도 위키 링크 칸 그대로", writeTable(setCell(W, 0, 1, "z")).split("\n")[2], "| [[노트|별칭]] | z |");
// 머리보다 칸이 많은 행: 다른 칸을 고쳐도 넘친 칸은 파일에 남는다(보이는 것은 머리 칸 수만)
const O = parseTable("| a | b |\n|---|---|\n| 1 | 2 | 3 |");
eq("넘친 칸 보존", writeTable(setCell(O, 0, 0, "x")).split("\n")[2], "| x | 2 | 3 |");
// 칸 편집 상자: type=text 입력은 값의 줄바꿈을 지운다(HTML 명세 값 정리) — <br> 칸이 열었다 나가기만 해도 바뀌지 않게 textarea
{
  const { readFileSync } = await import("node:fs");
  const src = readFileSync(new URL("../../web/js/blocks/tablewidget.js", import.meta.url), "utf8");
  eq("칸 편집은 textarea", [/el\("textarea", "nb-table-input"\)/.test(src), /el\("input", "nb-table-input"\)/.test(src)], [true, false]);
}

eq("그림 alias 읽기", [imageAlias("300"), imageAlias("캡션|240"), imageAlias("캡션")], [{ caption: "", width: 300 }, { caption: "캡션", width: 240 }, { caption: "캡션", width: 0 }]);
eq("그림 크기 쓰기", rewriteImageLine("![[a.png]]", { width: 300.4 }), "![[a.png|300]]");
eq("그림 캡션 쓰기(크기 유지)", rewriteImageLine("![[a.png|300]]", { caption: "고양이" }), "![[a.png|고양이|300]]");
eq("그림 줄 지우기 범위(가운데·마지막·하나뿐)", [lineDeleteRange(10, 3, 5), lineDeleteRange(10, 6, 10), lineDeleteRange(4, 0, 4)], [{ from: 3, to: 6 }, { from: 5, to: 10 }, { from: 0, to: 4 }]);
eq("그림 정렬 쓰기", rewriteImageLine("![[a.png|300]]", { align: "center" }), "![[a.png|300]] {.center}");
eq("그림 정렬 바꾸기(다른 표시 유지)", rewriteImageLine("![[a.png]] {.red .left}", { align: "right" }), "![[a.png]] {.red .right}");
eq("그림 정렬 끄기", rewriteImageLine("![[a.png]] {.center}", { align: "" }), "![[a.png]]");

const N = "앞\n\n원래 문단\n둘째 ^abc123\n\n뒤";
eq("끼운 블록 바꾸기(줄 끝 표시 유지)", replaceBlock(N, "abc123", "새 문단"), "앞\n\n새 문단 ^abc123\n\n뒤");
eq("끼운 블록 바꾸기(따로 선 표시)", replaceBlock("가\n\n문단 하나\n\n^q1w2e3\n", "q1w2e3", "고친 문단"), "가\n\n고친 문단\n\n^q1w2e3\n");
eq("없는 id 는 null", replaceBlock(N, "zzzzzz", "x"), null);

eq("첨부 폴더: 기본은 노트 옆 attachments", attachmentDir("일/노트.md"), "일/attachments");
eq("첨부 폴더: 맨 위 노트", attachmentDir("노트.md"), "attachments");
eq("첨부 폴더: ./ 규칙", attachmentDir("일/노트.md", "./"), "일");
eq("첨부 폴더: ./그림 규칙", attachmentDir("일/노트.md", "./그림"), "일/그림");
eq("첨부 폴더: 볼트 기준", attachmentDir("일/노트.md", "첨부"), "첨부");
eq("첨부 폴더: /", attachmentDir("일/노트.md", "/"), "");
eq("붙여넣은 그림 이름", pastedName(new Date(2026, 9, 24, 9, 5, 7), "image/png"), "붙여넣은 그림 20261024090507.png");
{
  const files = new Map();
  const vault = { exists: async (p) => files.has(p), mkdir: async () => {}, write: async (p, b) => { files.set(p, [...b]); } };
  const env = { vault, notePath: "n.md", rule: "/", now: () => new Date(0) };
  const f = (n) => ({ type: "image/png", arrayBuffer: async () => Uint8Array.of(n).buffer });
  const r = await Promise.all([saveImage(f(1), env), saveImage(f(2), env)]);
  eq("같은 초 동시 저장은 다른 이름·둘 다 남음", [r[0].path !== r[1].path, files.size, [...files.values()].flat().sort()], [true, 2, [1, 2]]);
}
eq("CRLF 노트의 블록 바꾸기(줄바꿈 유지)", replaceBlock("one ^a\r\n\r\ntwo", "a", "new"), "new ^a\r\n\r\ntwo");
eq("인용 게으른 이어 쓰기까지 한 블록", blockText("> quote\ncontinued\n\n^a", "a"), "> quote\ncontinued");
eq("인용 게으른 이어 쓰기 바꾸기", replaceBlock("> quote\ncontinued\n\n^a", "a", "new"), "new\n\n^a");
eq("인용 위 문단은 따로", blockText("para\n> q ^b", "b"), "> q");

console.log(`PASS ${pass} FAIL ${fail}`);
process.exit(fail ? 1 : 0);
