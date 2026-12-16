//! 할 일 앱 사이 링크 붙임(`links`, R0726 연동 2단계) — 화면 저장 길(`save_form`)이 붙임을 지우지 않고, 고치는 길이 하나만 바꾸고, 같이 고친 두 사람의 붙임이 둘 다 남는지 본다.
//! 환경변수(`ERGOHUB_TODO_DIR`)는 프로세스 하나라 시험 하나(`flow`)가 순서대로 모두 본다. 값은 모두 지어낸 것, 폴더는 임시 폴더.

use chrono::{NaiveDate, NaiveDateTime};
use drawbom_core::tools::todo::api::call_at;
use drawbom_core::tools::todo::link;
use drawbom_core::tools::todo::store::Store;
use serde_json::{json, Value};

fn now() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, 5).unwrap().and_hms_opt(9, 30, 0).unwrap()
}

fn c(name: &str, args: Value) -> Value {
    call_at(name, &args, now()).unwrap_or_else(|e| panic!("{name} 실패: {e}"))
}

fn file(id: &str) -> Value {
    let p = Store::open().task_path(id);
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

fn row(id: &str, what: &str) -> Value {
    json!({"id": id, "uri": format!("ergo://note/{what}.md"), "title": what, "added": "2026-12-04T10:00:00"})
}

#[test]
fn flow() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("ERGOHUB_TODO_DIR", dir.path());
    let store = Store::open();
    let cols: Vec<String> = c("kanban", json!({}))["columns"].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap().to_string()).collect();

    // ── 노트·패드가 만든 할 일(껍데기 `ergo_task_new` 가 부르는 길) ──
    let id = link::task_new_now(&store, "베어링 발주", "- [ ] 견적", &[("ergo://pad/축/a.odpad#r3".into(), "d = 42 mm".into()), ("ergo://note/설계/축.md".into(), "축".into())]).unwrap();
    let made = file(&id);
    assert_eq!(made["column"], cols[0].as_str(), "보드 첫 칸");
    assert_eq!(made["links"].as_array().unwrap().len(), 2);
    let (l0, l1) = (made["links"][0]["id"].as_str().unwrap().to_string(), made["links"][1]["id"].as_str().unwrap().to_string());
    assert!(l0.starts_with('l') && l0.len() == 9 && l0 != l1, "{l0} {l1}");
    assert_eq!(c("kanban", json!({}))["columns"][0]["cards"][0]["id"], id.as_str(), "허브 화면이 읽는 칸반의 맨 위");

    // ── ① 화면 저장 길이 붙임을 지우지 않는다: 폼에 `links` 가 없어도, 다른 칸·우선순위로 옮겨도 ──
    let o = c("dialog_open", json!({"tid": id}));
    assert_eq!(o["task"]["links"].as_array().unwrap().len(), 2);
    let form = |extra: Value| {
        let mut f = json!({"title": "베어링 발주(고침)", "cid": cols[0], "priority": "high", "start": "", "due": "2026-12-20", "note": "- [ ] 견적", "label": ""});
        f.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        f
    };
    let r = c("save_form", json!({"tid": id, "base": o["task"], "sig": o["sig"], "form": form(json!({}))}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(file(&id)["links"], made["links"], "폼에 links 가 없으면 그대로");
    let o2 = c("dialog_open", json!({"tid": id}));
    let r = c("save_form", json!({"tid": id, "base": o2["task"], "sig": o2["sig"], "form": form(json!({"cid": cols[1]}))}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(file(&id)["links"], made["links"], "칸을 옮겨도 그대로");
    assert_eq!(file(&id)["column"], cols[1].as_str());
    // 다른 쓰기 길들도 붙임을 건드리지 않는다
    for (name, args) in [("move_task", json!({"tid": id, "cid": cols[0], "index": 0})), ("set_label", json!({"tid": id, "label": "red"})), ("set_due", json!({"tid": id, "days": 3}))] {
        c(name, args);
        assert_eq!(file(&id)["links"], made["links"], "{name}");
    }

    // ── ② 폼으로 붙이고 떼기 ──
    let o3 = c("dialog_open", json!({"tid": id}));
    let mut list = o3["task"]["links"].as_array().unwrap().clone();
    list.remove(0); // 패드 링크를 뗀다
    list.push(json!({"uri": "ergo://hub/task/t20261204-100000-abcdef", "title": "  남의   할 일 "})); // 새로 붙인다 — id·added 는 여기서 매긴다
    let r = c("save_form", json!({"tid": id, "base": o3["task"], "sig": o3["sig"], "form": form(json!({"links": list}))}));
    assert_eq!(r["ok"], true, "{r}");
    let got = file(&id)["links"].as_array().unwrap().clone();
    assert_eq!(got.len(), 2, "{got:?}");
    // 새로 붙이는 줄의 모양이 틀리면 저장하지 않고 오류(말없이 버리지 않는다)
    let o3b = c("dialog_open", json!({"tid": id}));
    let mut bad = o3b["task"]["links"].as_array().unwrap().clone();
    bad.push(json!({"uri": "https://evil.example/x", "title": "http 는 안 됨"}));
    let r = call_at("save_form", &json!({"tid": id, "base": o3b["task"], "sig": o3b["sig"], "form": form(json!({"links": bad}))}), now());
    assert!(r.is_err() || r.as_ref().is_ok_and(|v| v["ok"] == false), "{r:?}");
    assert_eq!(got[0]["id"], l1.as_str());
    assert_eq!(got[1]["title"], "남의 할 일");
    assert!(got[1]["id"].as_str().unwrap().starts_with('l') && got[1]["added"].as_str().unwrap().len() == 19, "{}", got[1]);
    assert_eq!(file(&id)["links"].as_array().unwrap().len(), 2, "거절한 저장은 파일을 바꾸지 않는다");
    // 모두 떼면 키는 남고 빈 목록(`[]`)이 된다 — 동기화 합치기가 줄 id 별로 합치게
    let o4 = c("dialog_open", json!({"tid": id}));
    let r = c("save_form", json!({"tid": id, "base": o4["task"], "sig": o4["sig"], "form": form(json!({"links": []}))}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(file(&id)["links"], json!([]));
    // 21개는 거절하고 저장하지 않는다
    let o5 = c("dialog_open", json!({"tid": id}));
    let many: Vec<Value> = (0..21).map(|i| json!({"uri": format!("ergo://note/{i}.md")})).collect();
    let r = call_at("save_form", &json!({"tid": id, "base": o5["task"], "sig": o5["sig"], "form": form(json!({"links": many}))}), now());
    assert!(r.is_err() || r.as_ref().is_ok_and(|v| v["ok"] == false), "{r:?}");
    assert_eq!(file(&id)["links"], json!([]));

    // ── ③ 편집창을 연 뒤 다른 곳(다른 기기·노트)에서 붙임이 늘면, 내 편집으로 덮어써도 그 줄은 산다 ──
    let seed = link::task_new_now(&store, "겹치기", "", &[("ergo://note/a.md".into(), "A".into()), ("ergo://note/b.md".into(), "B".into())]).unwrap();
    let base = c("dialog_open", json!({"tid": seed}));
    let (la, lb) = (base["task"]["links"][0]["id"].as_str().unwrap().to_string(), base["task"]["links"][1]["id"].as_str().unwrap().to_string());
    let mut remote = file(&seed);
    remote["links"].as_array_mut().unwrap().push(row("lremote01", "원격"));
    remote["title"] = json!("원격에서 고침");
    let path = store.task_path(&seed);
    std::fs::write(&path, serde_json::to_vec(&remote).unwrap()).unwrap();
    let mine: Vec<Value> = base["task"]["links"].as_array().unwrap().iter().filter(|l| l["id"] == la.as_str()).cloned().collect(); // 나는 B 를 뗐다
    let r = c("save_form", json!({"tid": seed, "base": base["task"], "sig": base["sig"], "form": form(json!({"title": "내 제목", "links": mine}))}));
    assert_eq!(r["conflict"], true, "{r}");
    let r = c("save_form", json!({"tid": seed, "base": base["task"], "sig": base["sig"], "form": form(json!({"title": "내 제목", "links": mine})), "choice": "overwrite"}));
    assert_eq!(r["ok"], true, "{r}");
    let ids: Vec<String> = file(&seed)["links"].as_array().unwrap().iter().map(|l| l["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(ids, [la.clone(), "lremote01".to_string()], "B({lb})는 내가 뗐고 원격 줄은 산다");
    assert_eq!(file(&seed)["title"], "내 제목");

    // ── ③b 합치기로 20개를 넘은 할 일도 저장된다(새로 붙이는 것만 막는다) · 덮어쓰기 합치기도 22개를 받는다 ──
    let seed2 = link::task_new_now(&store, "많은 붙임", "", &[]).unwrap();
    let mut big = file(&seed2);
    let rows: Vec<Value> = (0..22).map(|i| row(&format!("lbig{i:05}"), &format!("n{i}"))).collect();
    big["links"] = Value::Array(rows.clone());
    big["future_key"] = json!({"keep": true});
    std::fs::write(store.task_path(&seed2), serde_json::to_vec(&big).unwrap()).unwrap();
    let ob = c("dialog_open", json!({"tid": seed2}));
    let r = c("save_form", json!({"tid": seed2, "base": ob["task"], "sig": ob["sig"], "form": form(json!({"title": "제목만 고침", "links": rows.clone()}))}));
    assert_eq!(r["ok"], true, "22개를 그대로 둔 저장은 거절하지 않는다: {r}");
    assert_eq!(file(&seed2)["links"].as_array().unwrap().len(), 22);
    assert_eq!(file(&seed2)["future_key"], json!({"keep": true}));
    let ob = c("dialog_open", json!({"tid": seed2}));
    let mut plus = rows.clone();
    plus.push(json!({"uri": "ergo://note/새.md"}));
    let r = call_at("save_form", &json!({"tid": seed2, "base": ob["task"], "sig": ob["sig"], "form": form(json!({"links": plus}))}), now());
    assert!(r.is_err() || r.as_ref().is_ok_and(|v| v["ok"] == false), "새 줄을 더해 넘기면 거절: {r:?}");
    // 덮어쓰기: 20개를 보던 편집창, 그사이 다른 곳에서 둘이 붙어 22개 — 내 20개(그대로)로 덮어써도 22개가 산다
    let seed3 = link::task_new_now(&store, "덮어쓰기 22", "", &[]).unwrap();
    let mut t3 = file(&seed3);
    t3["links"] = Value::Array((0..20).map(|i| row(&format!("lov{i:06}"), &format!("o{i}"))).collect());
    std::fs::write(store.task_path(&seed3), serde_json::to_vec(&t3).unwrap()).unwrap();
    let o3c = c("dialog_open", json!({"tid": seed3}));
    let mut t3r = file(&seed3);
    t3r["links"].as_array_mut().unwrap().extend([row("lovremote1", "r1"), row("lovremote2", "r2")]);
    t3r["title"] = json!("원격 제목");
    std::fs::write(store.task_path(&seed3), serde_json::to_vec(&t3r).unwrap()).unwrap();
    let mine20: Vec<Value> = o3c["task"]["links"].as_array().unwrap().clone();
    let r = c("save_form", json!({"tid": seed3, "base": o3c["task"], "sig": o3c["sig"], "form": form(json!({"title": "내 제목", "links": mine20})), "choice": "overwrite"}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(file(&seed3)["links"].as_array().unwrap().len(), 22);

    // ── ④ 새 할 일 창에서 붙임을 넣어 저장 ──
    let r = c("save_form", json!({"form": form(json!({"title": "새로 붙임", "links": [row("lnew00001", "새")]}))}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(file(r["saved_id"].as_str().unwrap())["links"][0]["id"], "lnew00001");

    // ── ⑤ 카드가 묻는 상태 ──
    let p = link::peek(&store, "task", &id).unwrap();
    assert_eq!(p["found"], true);
    assert_eq!(p["due"], "2026-12-20", "② 폼의 마감일");
    assert_eq!(p["title"], "베어링 발주(고침)");
}
