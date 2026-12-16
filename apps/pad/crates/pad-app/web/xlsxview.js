// xlsx 가져오기·내보내기 화면(P6b): 영역 넣기 메뉴 'xlsx 를 표로…' → 열기 대화상자(dialog_pick, xlsx) → xlsx_to_table, 그 옆 'csv 를 표로…'(W7-6) → 열기 대화상자(csv) → csv_to_table,
// 표 영역 머리줄 'xlsx 로 내보내기'·'csv 로 내보내기' 단추 → 저장 대화상자(dialog_pick, xlsx·csv) → table_to_xlsx·table_to_csv(overwrite=true) — 덮어쓰기 확인은 저장 대화상자(OS)가 한다.
// 경로는 대화상자가 고른 것만 Rust 로 간다(문서 폴더 밖은 Rust 가 거절). 가져오기 응답의 notice(수식 칸 수)는 알림으로 보인다.
(function (root) {
  const FILTER = "Excel 통합 문서(xlsx)";
  const CSV_FILTER = "CSV 파일(csv)";

  // ctx: { getDoc() → {id} | null, call(cmd, args) → 편집 응답(앱이 화면에 반영), flush() → 입력 중인 칸 확정, say(text, isError) }
  function install(document, invoke, ctx) {
    const pop = document.getElementById("add-pop");
    if (!pop || typeof pop.append !== "function" || !invoke) return null;
    const item = (id, label, title) => {
      const b = document.createElement("button");
      b.className = "mi";
      b.id = id;
      b.setAttribute("role", "menuitem");
      b.title = title;
      const lb = document.createElement("span");
      lb.className = "lb";
      lb.textContent = label;
      b.append(lb);
      pop.append(b);
      return b;
    };
    const b = item("xlsx-import", "xlsx 를 표로…", "xlsx 파일의 첫 시트를 새 표 영역으로 넣기 (원본 파일은 읽기만 함, 수식 칸은 저장된 값으로 들어옴)");
    const c = item("csv-import", "csv 를 표로…", "csv 파일을 새 표 영역으로 넣기 (1행 이름, 2행이 모두 글이면 단위 줄, 원본 파일은 읽기만 함)");

    // 열기 대화상자 → `cmd`(xlsx_to_table·csv_to_table). 경로는 대화상자가 고른 것만 간다.
    async function importTable(cmd, filter, ext) {
      try {
        // 폰은 고른 파일을 이 문서의 폴더로 복사해 들인다 — 어느 문서인지(`id`) 알려 준다(저장 안 한 문서는 창을 열기 전에 거절)
        const path = await invoke("dialog_pick", { filter, exts: [ext], saving: false, id: ctx.getDoc()?.id });
        if (!path) return null; // 취소
        const update = await ctx.call(cmd, { path });
        if (update?.notice) ctx.say(update.notice, false);
        return update;
      } catch (e) {
        ctx.say(String(e), true);
        return null;
      }
    }

    // 저장 대화상자 → `cmd`(table_to_xlsx·table_to_csv). 경로는 대화상자가 고른 것만 간다.
    async function exportAs(cmd, filter, ext, region) {
      const doc = ctx.getDoc();
      if (!doc || !region) return null;
      try {
        if ((await ctx.flush?.()) === false) return null; // 확정 실패 — 오류는 확정 길이 이미 보였다
        const path = await invoke("dialog_pick", { filter, exts: [ext], saving: true });
        if (!path) return null;
        // 이미 있는 파일은 저장 대화상자가 덮어쓸지 물었다 — 여기서 또 묻지 않는다.
        const done = await invoke(cmd, { id: doc.id, region, path, overwrite: true });
        ctx.say(`표 ${done.rows}행 ${done.columns}열을 ${ext} 로 내보냈습니다`, false);
        return done;
      } catch (e) {
        ctx.say(String(e), true);
        return null;
      }
    }

    const exportRegion = (region) => exportAs("table_to_xlsx", FILTER, "xlsx", region);
    const exportCsv = (region) => exportAs("table_to_csv", CSV_FILTER, "csv", region);
    const importXlsx = () => importTable("xlsx_to_table", FILTER, "xlsx");
    const importCsv = () => importTable("csv_to_table", CSV_FILTER, "csv");
    b.onclick = importXlsx;
    c.onclick = importCsv;
    return { button: b, importXlsx, importCsv, exportRegion, exportCsv };
  }

  const api = { install };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padXlsx = api;
})(typeof window !== "undefined" ? window : globalThis);
