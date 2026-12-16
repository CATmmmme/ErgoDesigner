//! DXF 가져오기·내보내기 명령(물결 5 W3 통합): 도면 영역(`drawing`)의 `shapes` ↔ AC1015 ASCII DXF(변환은 `pad_file::dxf`).
//! 파일 경로는 열기·저장 대화상자(`dialog_pick`, 확장자 dxf)가 고른 것만, 한 번만 받는다. 내보내기는 새 파일만 만들고 열린 문서 파일이나 있는 파일은 덮어쓰지 않는다.
//! 응답의 `report` 는 `DxfReport::to_json` — 화면(`dxfview.js`)이 잃은 요소를 그대로 보여 준다.
use crate::{Docs, Resolved, doc_name_ok, each_region, lex_key};
use pad_core::regions::drawing;
use pad_core::{RawSpec, RegionBody};
use pad_file::dxf;
use serde_json::{Map, Value as Json, json};
use std::path::Path;

impl Docs {
    /// 영역 `region`(도면)의 저장 본문.
    fn drawing_spec(&self, id: &str, region: &str) -> Result<RawSpec, String> {
        let doc = self.document(id).ok_or_else(|| format!("열려 있지 않은 문서입니다: {id}"))?;
        let mut found = None;
        each_region(&doc.sections, &mut |_, r| {
            if r.id == region
                && let RegionBody::Drawing(spec) = &r.body
            {
                found = Some(spec.clone());
            }
        });
        found.ok_or_else(|| format!("도면 영역이 아닙니다: {region}"))
    }

    /// 대화상자가 고른 `.dxf` 한 개를 읽어 도면 영역의 `shapes` 뒤에 더한다(편집 op 하나 — 되돌리기 가능). 응답은 편집 응답에 `report` 를 더한 것.
    pub fn dxf_import(&mut self, id: &str, region: &str, path: impl Into<Resolved>) -> Result<Json, String> {
        let path = path.into();
        if !doc_name_ok(Path::new(&path.text), "dxf") {
            return Err(format!("{}: 절대 경로의 .dxf 파일이 아닙니다", path.text));
        }
        let spec = self.drawing_spec(id, region)?;
        if !self.open_ok.remove(&lex_key(&path.real)) {
            return Err(format!("{}: 열기 대화상자에서 고른 경로가 아니라 거절했습니다", path.text));
        }
        let mut object = Map::new();
        for (key, text) in &spec.fields {
            object.insert(key.clone(), serde_json::from_str(text).map_err(|e| format!("{key}: {e}"))?);
        }
        let mut shapes = object.remove("shapes").and_then(|s| if let Json::Array(a) = s { Some(a) } else { None }).unwrap_or_default();
        // 새 도형 id `S<n>` 은 기존 `S<n>` 의 최대 번호 다음부터.
        let next = shapes.iter().filter_map(|s| s["id"].as_str()?.strip_prefix('S')?.parse::<u32>().ok()).max().map_or(1, |n| n.saturating_add(1));
        let imported = dxf::import_file(&path.real, next).map_err(|e| e.to_string())?;
        shapes.extend(imported.shapes);
        object.insert("shapes".into(), Json::Array(shapes));
        let mut update = self.apply(id, &json!({ "op": "kind", "kind": "drawing", "region": region, "spec": Json::Object(object) }))?;
        update["report"] = imported.report.to_json();
        Ok(update)
    }

    /// 도면 영역의 `shapes` 를 대화상자가 고른 새 `.dxf` 파일로 내보낸다. 응답은 `{report}`.
    pub fn dxf_export(&mut self, id: &str, region: &str, path: impl Into<Resolved>) -> Result<Json, String> {
        let path = path.into();
        if !doc_name_ok(Path::new(&path.text), "dxf") {
            return Err(format!("{}: 절대 경로의 .dxf 파일이 아닙니다", path.text));
        }
        let spec = self.drawing_spec(id, region)?;
        if !self.save_ok.remove(&lex_key(&path.real)) {
            return Err(format!("{}: 저장 대화상자에서 고른 경로가 아니라 거절했습니다", path.text));
        }
        let source = self.open.get(id).and_then(|o| o.path.clone());
        // 화면·측정값과 같은 풀린 좌표로 내보낸다(저장 본문 + 성공한 풀이의 좌표, drawing::shapes_with_solution).
        let solved = self.open.get(id).and_then(|o| o.engine.results().regions.get(region)).and_then(|e| drawing::solve_report(&e.value));
        let shapes = Json::Array(drawing::shapes_with_solution(&spec, solved.as_ref())?).to_string();
        let report = dxf::export_file(&path.real, &shapes, source.as_deref()).map_err(|e| e.to_string())?;
        Ok(json!({ "report": report.to_json() }))
    }
}
