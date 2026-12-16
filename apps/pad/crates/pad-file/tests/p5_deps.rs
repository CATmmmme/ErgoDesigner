//! P5 의존성(W6-11 P5-D9) 연결 확인: zip 왕복, xlsx 한 칸 쓰기→읽기, wasmi 로 상수 함수 실행.
//! 쓰는 코드는 뒤 갈래(내보내기·가져오기·플러그인)에 온다 — 여기는 의존성이 이 작업공간에서 빌드·동작함만 본다.
use std::io::{Cursor, Read, Write};

use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
use rust_xlsxwriter::Workbook;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

#[test]
fn zip_deflate_round_trip() {
    let body = "ErgoPad ".repeat(200);
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    w.start_file("a.txt", SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
    w.write_all(body.as_bytes()).unwrap();
    let bytes = w.finish().unwrap().into_inner();
    assert!(bytes.len() < body.len(), "deflate 로 줄어야 한다");

    let mut r = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut back = String::new();
    r.by_name("a.txt").unwrap().read_to_string(&mut back).unwrap();
    assert_eq!(back, body);
}

#[test]
fn xlsx_one_cell_round_trip() {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    ws.write_number(0, 0, 12.5).unwrap();
    ws.write_string(1, 0, "패드").unwrap();
    let bytes = wb.save_to_buffer().unwrap();

    let mut rd: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes)).unwrap();
    let range = rd.worksheet_range("Sheet1").unwrap();
    assert_eq!(range.get_value((0, 0)), Some(&Data::Float(12.5)));
    assert_eq!(range.get_value((1, 0)), Some(&Data::String("패드".into())));
}

#[test]
fn wasmi_runs_constant_function() {
    // (module (func (export "answer") (result i32) i32.const 42)) 를 손으로 조립한 바이너리 — wat 파서 기능은 끈다.
    let wasm: &[u8] = &[
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, // 머리글·판 1
        0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7f, // 형식: () -> i32
        0x03, 0x02, 0x01, 0x00, // 함수 1개
        0x07, 0x0a, 0x01, 0x06, b'a', b'n', b's', b'w', b'e', b'r', 0x00, 0x00, // 내보내기 "answer"
        0x0a, 0x06, 0x01, 0x04, 0x00, 0x41, 0x2a, 0x0b, // 코드: i32.const 42
    ];
    let engine = wasmi::Engine::default();
    let module = wasmi::Module::new(&engine, wasm).unwrap();
    let mut store = wasmi::Store::new(&engine, ());
    let instance = wasmi::Linker::<()>::new(&engine).instantiate_and_start(&mut store, &module).unwrap();
    let answer = instance.get_typed_func::<(), i32>(&store, "answer").unwrap();
    assert_eq!(answer.call(&mut store, ()).unwrap(), 42);
}
