; ErgoDesigner 설치 파일 (R0651, 이름 R0656, 'ErgoDesigner 설치' 로 이름 바꿈 R0714) — ErgoDesigner(통합 앱) 하나만 깐다(사용자 2026-12-01 "개별앱은 사용 안 할게").
; 설치 폴더(Programs\Ergo)·제거 등록 키(Uninstall\Ergo)·연결 이름은 옛 판 그대로라 덮어 설치와 제거가 이어진다. 덮어 설치하면 지난 설치의 files.lst 로
; 예전 단독판(노트·패드·뷰어·허브)·런처 파일을 지우고(지우기는 어디서나 그 목록으로만), 시작 메뉴·바탕 화면의 옛 바로 가기를 치우고, .odpad 연결을 ErgoDesigner 로 옮긴다.
; 이 파일은 installer/build_suite.py 가 makensis 로 돌린다(-DOUTFILE -DSUITE_NSH -DNOTICE_FILE -DICON_FILE -DVERSION -DVI_VERSION -DEST_KB).
; 파일 목록은 만들 때마다 달라 suite.nsh(생성물)에 있다. 직접 makensis 를 부르지 않는다.
; 인코딩: 한글이 들어 있어 UTF-8 BOM 이 필요하다(makensis 는 BOM 없는 파일을 ANSI 로 읽는다) — 고칠 때 BOM 을 지우지 않는다.
Unicode true
!ifndef OUTFILE
  !error "build_suite.py 로 만든다(-DOUTFILE 이 없음)"
!endif

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "x64.nsh"
!insertmacro GetParameters
!insertmacro GetOptions
!insertmacro GetParent
Var Out      ; 함수 결과(잠긴 파일 경로·못 지운 파일 경로 — 비면 없음)
Var Safe     ; IsSafeRel 결과 1/0
Var Ours     ; OurFolder 결과 1/0
Var Cnt      ; 겹치는 파일 수(AddConflict)
Var WebView2Missing
Var NewDir   ; 옛 묶음 폴더를 다루는 동안 $INSTDIR 를 잠깐 그 폴더로 바꿔 쓴다 — 원래 값(새 설치 폴더)을 여기 둔다
Var OldDir   ; 옛 '오디세이' 묶음 설치 폴더(우리 files.lst 가 있는 곳, FindOldSuite 결과) — 없으면 빈 값
!include "${SUITE_NSH}"

!define APP_NAME "ErgoDesigner"
; 시작 메뉴 하위 폴더 — 지난 판(단독판 함께 설치)이 런처 바로 가기를 둔 곳. 이제 안 만들고 덮어 설치 때 치운다(R0714, 2026-12-01).
!define SM_FOLDER "Ergo 단독판"
; 저작권자(R0670, 사용자 2026-11-24) — installer/build_suite.py 의 HOLDER 와 같은 글자.
!define PUBLISHER "Moon"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Ergo"
; 옛 이름 '오디세이' 묶음(R0651 판)의 제거 목록 키·설치 폴더·바로 가기 — 새 묶음을 깔면 넘겨받아 없앤다(옛 묶음 넘겨받기, R0656).
!define OLD_UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\오디세이"
!define OLD_DEFAULT_DIR "$LOCALAPPDATA\Programs\Odyssey"
!define OLD_LNK "오디세이런처.lnk"
; 파일 연결 이름은 우리 것으로 따로 둔다 — 옛 패드 설치본의 OdysseyPadDocument 와 한 키를 같이 쓰다 한쪽을 지우면 다른 쪽 연결이 깨진다.
; 옛 이름 — 기존 연결 호환(R0656): 옛 묶음이 등록한 연결과 같은 글자여야 새 묶음이 그 연결을 이어받는다(이름 바꿈 때 바꾸지 않는다).
!define PAD_CLASS "OdysseySuite.PadDocument"
; 직전 판(2026-12-04 이전)이 .dwg·.dxf 연결 프로그램 목록에 올린 이름 — 지우는 데만 쓴다.
!define DWG_CLASS "Ergo.Drawing"
; 옛 이름 — 파일 형식 표지(R0656): 옛 묶음이 깐 files.lst 를 새 설치 파일이 알아보려면 첫 줄 글자가 같아야 한다.
!define LST_HEADER "odyssey-suite-files 1"
!define WEBVIEW2_GUID "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

Name "${APP_NAME}"
OutFile "${OUTFILE}"
; 사용자 단위 설치 — 관리자 권한을 묻지 않는다. 기본 자리는 이것이고 /D= 로 바꿀 수 있지만, 비어 있지 않은 폴더는 우리 files.lst 가 있을 때만 받는다(CheckTarget).
; 지우기는 어디서나 설치 폴더의 files.lst 에 적힌 파일만 한다 — 폴더째 지우는 명령(재귀 RMDir)은 쓰지 않는다. 단 하나, ErgoDesigner 자기 업데이트가 남긴 이전 판 폴더(designer.bak_<시각> 꼴)만 DeleteUpdated 가 지운다(R0714).
InstallDir "$LOCALAPPDATA\Programs\Ergo"
RequestExecutionLevel user
ManifestDPIAware true
SetCompressor /SOLID lzma
SetCompressorDictSize 32
ShowInstDetails show
ShowUninstDetails show
BrandingText "${APP_NAME} ${VERSION}"

!define MUI_ICON "${ICON_FILE}"
!define MUI_UNICON "${ICON_FILE}"
!define MUI_ABORTWARNING
; 라이선스 화면은 알림이다 — 동의해야 설치되는 화면이 아니다동의가 조건이 아니다. 단추 글을 '다음' 으로 바꾼다.
!define MUI_LICENSEPAGE_BUTTON "$(^NextBtn)"
!define MUI_LICENSEPAGE_TEXT_BOTTOM "이 안내는 알림입니다. 동의를 묻지 않습니다. 다음을 누르면 설치 항목을 고릅니다."
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\designer\ergo-designer.exe"
!define MUI_FINISHPAGE_RUN_TEXT "ErgoDesigner 실행"
!define MUI_UNCONFIRMPAGE_TEXT_TOP "설치 폴더($INSTDIR)에 깐 프로그램 파일만 지웁니다. 노트·패드·허브가 만든 자료와 설정(앱 데이터 폴더), 설치 폴더에 직접 둔 파일은 지우지 않습니다."

!insertmacro MUI_PAGE_LICENSE "${NOTICE_FILE}"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Korean"

VIProductVersion "${VI_VERSION}"
VIAddVersionKey /LANG=${LANG_KOREAN} "ProductName" "${APP_NAME}"
VIAddVersionKey /LANG=${LANG_KOREAN} "FileDescription" "ErgoDesigner 설치 파일"
VIAddVersionKey /LANG=${LANG_KOREAN} "LegalCopyright" "© 2026 ${PUBLISHER}"
VIAddVersionKey /LANG=${LANG_KOREAN} "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_KOREAN} "ProductVersion" "${VERSION}"

; ---------------------------------------------------------------------------------------------------------------------
; 공용 함수: 파일이 다른 프로그램에 잡혀(켜져) 있는지 — 쓰기로 열어 본다(켜져 있는 exe 는 쓰기로 못 연다).
!macro DEFINE_PROBE UN
Function ${UN}ProbeLocked
  Exch $R0
  Push $R1
  Push $R2
  StrCpy $R1 0
  IfFileExists "$R0" 0 probe_done
  ClearErrors
  FileOpen $R2 "$R0" a
  IfErrors probe_locked
  FileClose $R2
  Goto probe_done
  probe_locked:
  StrCpy $R1 1
  probe_done:
  StrCpy $R0 $R1
  Pop $R2
  Pop $R1
  Exch $R0
FunctionEnd

; 설치·제거할 exe 가 하나라도 켜져 있으면 닫으라고 하고 다시 시도/취소. 조용한 실행은 물어볼 수 없어 중단한다.
; 지금 깔린 판의 목록(files.lst)에 있는 exe 와, 설치할 새 판의 exe(FindLockedNew, 생성물) 둘 다 본다.
Function ${UN}WaitUnlocked
  wait_retry:
  Call ${UN}FindLockedLst
  StrCmp $Out "" 0 wait_found
  !if "${UN}" == ""
    Call FindLockedNew
    StrCmp $Out "" wait_ok wait_found
  !else
    Goto wait_ok
  !endif
  wait_found:
  IfSilent wait_silent
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "다음 프로그램이 켜져 있습니다. 창이 안 보여도 트레이(작업 표시줄 오른쪽 아래)에 숨어 있을 수 있습니다 - 트레이의 ErgoDesigner, 그리고 예전 단독판(ErgoLauncher·ErgoNote·ErgoPad·ErgoViewer·ErgoHub)이 깔려 있었다면 그 앱도 끝낸 뒤 [다시 시도]를 누르세요. 예전 단독판·런처는 이 설치가 지웁니다(자료·설정은 그대로).$\r$\n$\r$\n$Out" IDRETRY wait_retry
  SetErrorLevel 5
  Abort "프로그램이 켜져 있어 중단했습니다."
  wait_silent:
  SetErrorLevel 5
  Abort "프로그램이 켜져 있어 중단했습니다: $Out"
  wait_ok:
FunctionEnd
!macroend
!insertmacro DEFINE_PROBE ""
!insertmacro DEFINE_PROBE "un."
!insertmacro DEFINE_FINDLOCKED

; ---------------------------------------------------------------------------------------------------------------------
; 설치 폴더의 files.lst — UTF-16LE(BOM 없음), 첫 줄 ${LST_HEADER}, 그다음 한 줄에 상대 경로 하나(자기 자신·uninstall.exe 는 없음).
; 다시 설치·제거는 이 목록에 있는 파일만 지운다(사용자가 둔 파일은 건드리지 않는다).
!macro DEFINE_LST UN
; 스택: 문자열 → 끝의 줄바꿈을 뗀 문자열
Function ${UN}Chomp
  Exch $R0
  Push $R1
  chomp_loop:
  StrCpy $R1 $R0 1 -1
  StrCmp $R1 "$\n" chomp_cut
  StrCmp $R1 "$\r" chomp_cut
  Goto chomp_end
  chomp_cut:
  StrCpy $R0 $R0 -1
  Goto chomp_loop
  chomp_end:
  Pop $R1
  Exch $R0
FunctionEnd

; 스택: 상대 경로 → $Safe(1 = 설치 폴더 안의 상대 경로). 빈 값·절대 경로·드라이브·".." 는 안전하지 않다.
Function ${UN}IsSafeRel
  Exch $R0
  Push $R1
  Push $R2
  Push $R3
  StrCpy $Safe 0
  StrCmp $R0 "" safe_end
  StrCpy $R1 $R0 1
  StrCmp $R1 "\" safe_end
  StrCpy $R2 0
  sf_loop:
  StrCpy $R1 $R0 1 $R2
  StrCmp $R1 "" sf_ok
  ; 패턴·경로·장치 글자는 이름에 없다(Delete 는 패턴으로 지운다): / * ? < > " | :
  StrCmp $R1 "/" safe_end
  StrCmp $R1 "*" safe_end
  StrCmp $R1 "?" safe_end
  StrCmp $R1 "<" safe_end
  StrCmp $R1 ">" safe_end
  StrCmp $R1 '"' safe_end
  StrCmp $R1 "|" safe_end
  StrCmp $R1 ":" safe_end
  ; ".." 는 경로 조각 하나가 통째로 ".." 일 때만 위험하다(a..b.txt 는 정상 이름)
  StrCmp $R1 "." 0 sf_next
  StrCpy $R3 $R0 2 $R2
  StrCmp $R3 ".." 0 sf_next
  StrCmp $R2 0 sf_prev_ok
  IntOp $R3 $R2 - 1
  StrCpy $R3 $R0 1 $R3
  StrCmp $R3 "\" sf_prev_ok sf_next
  sf_prev_ok:
  IntOp $R3 $R2 + 2
  StrCpy $R3 $R0 1 $R3
  StrCmp $R3 "" safe_end
  StrCmp $R3 "\" safe_end
  sf_next:
  IntOp $R2 $R2 + 1
  Goto sf_loop
  sf_ok:
  StrCpy $Safe 1
  safe_end:
  Pop $R3
  Pop $R2
  Pop $R1
  Pop $R0
FunctionEnd

; 스택: 상대 경로 → 그 윗 폴더의 상대 경로(없으면 빈 값)
Function ${UN}ParentRel
  Exch $R0
  Push $R1
  Push $R2
  StrLen $R2 $R0
  pr_loop:
  IntCmp $R2 0 pr_none pr_none 0
  IntOp $R2 $R2 - 1
  StrCpy $R1 $R0 1 $R2
  StrCmp $R1 "\" pr_cut pr_loop
  pr_cut:
  StrCpy $R0 $R0 $R2
  Goto pr_end
  pr_none:
  StrCpy $R0 ""
  pr_end:
  Pop $R2
  Pop $R1
  Exch $R0
FunctionEnd

; $INSTDIR\files.lst 가 우리 것이면 $Ours = 1
Function ${UN}OurFolder
  Push $R0
  Push $R1
  StrCpy $Ours 0
  ClearErrors
  FileOpen $R0 "$INSTDIR\files.lst" r
  IfErrors our_end
  FileReadUTF16LE $R0 $R1
  FileClose $R0
  Push $R1
  Call ${UN}Chomp
  Pop $R1
  StrCmp $R1 "${LST_HEADER}" 0 our_end
  StrCpy $Ours 1
  our_end:
  Pop $R1
  Pop $R0
FunctionEnd

; files.lst 의 파일(exe 만이 아니라 전부) 가운데 다른 프로그램이 잡고 있는 것이 있으면 $Out 에 그 경로, 없으면 빈 값. 지우기 전에 미리 다 본다.
Function ${UN}FindLockedLst
  Push $R0
  Push $R1
  Push $R2
  StrCpy $Out ""
  ClearErrors
  FileOpen $R0 "$INSTDIR\files.lst" r
  IfErrors fl_end
  FileReadUTF16LE $R0 $R1
  fl_loop:
  ClearErrors
  FileReadUTF16LE $R0 $R1
  IfErrors fl_close
  Push $R1
  Call ${UN}Chomp
  Pop $R1
  Push $R1
  Call ${UN}IsSafeRel
  StrCmp $Safe 1 0 fl_loop
  SetFileAttributes "$INSTDIR\$R1" NORMAL
  Push "$INSTDIR\$R1"
  Call ${UN}ProbeLocked
  Pop $R2
  StrCmp $R2 1 0 fl_loop
  StrCpy $Out "$INSTDIR\$R1"
  fl_close:
  FileClose $R0
  fl_end:
  Pop $R2
  Pop $R1
  Pop $R0
FunctionEnd

; files.lst 의 파일을 지운다(manifest.json·files.lst 는 마지막에 따로). 못 지운 첫 파일에서 멈추고 그 경로가 $Out(없으면 빈 값). 목록에 없는 파일은 건드리지 않는다.
Function ${UN}DeleteListed
  Push $R0
  Push $R1
  StrCpy $Out ""
  ClearErrors
  FileOpen $R0 "$INSTDIR\files.lst" r
  IfErrors dl_end
  FileReadUTF16LE $R0 $R1
  dl_loop:
  ClearErrors
  FileReadUTF16LE $R0 $R1
  IfErrors dl_close
  Push $R1
  Call ${UN}Chomp
  Pop $R1
  Push $R1
  Call ${UN}IsSafeRel
  StrCmp $Safe 1 dl_safe
  DetailPrint "목록의 안전하지 않은 경로는 건너뜁니다: $R1"
  Goto dl_loop
  dl_safe:
  StrCmp $R1 "manifest.json" dl_loop
  StrCmp $R1 "files.lst" dl_loop
  ClearErrors
  Delete "$INSTDIR\$R1"
  IfErrors 0 dl_loop
  StrCpy $Out "$INSTDIR\$R1"
  dl_close:
  FileClose $R0
  dl_end:
  Pop $R1
  Pop $R0
FunctionEnd

; files.lst 의 파일이 있던 폴더를 아래에서 위로 정리한다 — 비어 있는 폴더만 지워진다(RMDir 는 비재귀).
Function ${UN}PruneDirs
  Push $R0
  Push $R1
  Push $R2
  ClearErrors
  FileOpen $R0 "$INSTDIR\files.lst" r
  IfErrors pd_end
  FileReadUTF16LE $R0 $R1
  pd_loop:
  ClearErrors
  FileReadUTF16LE $R0 $R1
  IfErrors pd_close
  Push $R1
  Call ${UN}Chomp
  Pop $R1
  Push $R1
  Call ${UN}IsSafeRel
  StrCmp $Safe 1 0 pd_loop
  StrCpy $R2 $R1
  pd_up:
  Push $R2
  Call ${UN}ParentRel
  Pop $R2
  StrCmp $R2 "" pd_loop
  RMDir "$INSTDIR\$R2"
  Goto pd_up
  pd_close:
  FileClose $R0
  pd_end:
  Pop $R2
  Pop $R1
  Pop $R0
FunctionEnd

; ErgoDesigner 자기 업데이트가 남긴 것을 지운다(R0714). 업데이트는 designer\ 를 통째로 바꾼다 — 새 폴더에는 목록(files.lst)에 없는 update.json 이 생기고,
; 옛 폴더는 이 설치 폴더 옆에 designer.bak_<yyyymmdd-HHMMSS>(실패한 새 폴더는 designer.failed_…, 되돌리기 때는 designer.rollback_…)로 남는다.
; 이 스크립트에서 폴더째 지우는 명령(RMDir /r)은 여기 한 곳뿐이다: 이름이 접두 + 시각 15글자(가운데 '-')이고 안에 ergo-designer.exe 가 있는 폴더에만 쓴다.
; 우리 설치 폴더(files.lst 가 우리 것)일 때만 부른다. 못 지운 것은 남기고 넘어간다(설치·제거를 막지 않는다).
Function ${UN}DeleteUpdated
  Push $R0   ; FindFirst 핸들
  Push $R1   ; 폴더 이름
  Push $R2   ; 접두 길이
  Push $R3   ; 시각 부분
  Push $R4
  Delete "$INSTDIR\designer\update.json"
  FindFirst $R0 $R1 "$INSTDIR\designer.*"
  du_loop:
  StrCmp $R1 "" du_end
  StrCpy $R2 13
  StrCpy $R3 $R1 $R2
  StrCmp $R3 "designer.bak_" du_stamp
  StrCpy $R2 16
  StrCpy $R3 $R1 $R2
  StrCmp $R3 "designer.failed_" du_stamp
  StrCpy $R2 18
  StrCpy $R3 $R1 $R2
  StrCmp $R3 "designer.rollback_" du_stamp
  Goto du_next
  du_stamp:
  StrCpy $R3 $R1 "" $R2
  StrLen $R4 $R3
  IntCmp $R4 15 0 du_next du_next
  StrCpy $R4 $R3 1 8
  StrCmp $R4 "-" 0 du_next
  IfFileExists "$INSTDIR\$R1\ergo-designer.exe" 0 du_next
  DetailPrint "업데이트가 남긴 이전 판 폴더를 지웁니다: $INSTDIR\$R1"
  RMDir /r "$INSTDIR\$R1"
  du_next:
  FindNext $R0 $R1
  IfErrors du_end du_loop
  du_end:
  FindClose $R0
  Pop $R4
  Pop $R3
  Pop $R2
  Pop $R1
  Pop $R0
FunctionEnd
!macroend
!insertmacro DEFINE_LST ""
!insertmacro DEFINE_LST "un."

; 뜻으로 찾기 모델(R0740 결함 찾기 2회차 7): 설치 파일이 깐 models\blink-v1 은 files.lst 에 있어 DeleteListed 가 지운다. 업데이트만 받은 설치에서는 앱이 자기 업데이트 때 이 폴더를 놓는다(목록에 없다) —
; 그 모델 파일도 제거 때 지운다(사용자 자료가 아니다). 이름은 정해진 세 파일(shell/embed-model.json)과 앱이 놓다 끊긴 임시 폴더(.blink-v1.part·.old)의 같은 세 파일만이고,
; 폴더는 비어 있을 때만 지워진다(RMDir 비재귀) — 사용자가 models\ 나 models\blink-v1\ 에 둔 파일과 그 폴더는 남는다. 제거에서만 부른다(다시 설치는 앱이 놓은 모델을 건드리지 않는다).
Function un.DeleteModel
  Delete "$INSTDIR\models\blink-v1\config.json"
  Delete "$INSTDIR\models\blink-v1\model.safetensors"
  Delete "$INSTDIR\models\blink-v1\tokenizer.json"
  RMDir "$INSTDIR\models\blink-v1"
  Delete "$INSTDIR\models\.blink-v1.part\config.json"
  Delete "$INSTDIR\models\.blink-v1.part\model.safetensors"
  Delete "$INSTDIR\models\.blink-v1.part\tokenizer.json"
  RMDir "$INSTDIR\models\.blink-v1.part"
  Delete "$INSTDIR\models\.blink-v1.old\config.json"
  Delete "$INSTDIR\models\.blink-v1.old\model.safetensors"
  Delete "$INSTDIR\models\.blink-v1.old\tokenizer.json"
  RMDir "$INSTDIR\models\.blink-v1.old"
  RMDir "$INSTDIR\models"
FunctionEnd

Function TrimQuotes
  Exch $R0
  Push $R1
  StrCpy $R1 $R0 1
  StrCmp $R1 '"' 0 +2
  StrCpy $R0 $R0 "" 1
  StrCpy $R1 $R0 1 -1
  StrCmp $R1 '"' 0 +2
  StrCpy $R0 $R0 -1
  Pop $R1
  Exch $R0
FunctionEnd

; 옛 개별 설치본(Tauri NSIS, HKCU Uninstall 항목) 하나를 조용히 지운다. 스택: 등록 이름.
; 그 제거 프로그램은 조용한 실행(/S)에서 사용자 자료(앱 데이터 폴더)를 지우지 않는다 — '자료 지우기' 확인란은 확인 화면에서만 읽히고 조용한 실행은 그 화면을 건너뛴다(Tauri NSIS 틀 `$DeleteAppDataCheckboxState`).
; /S 에 `_?=<설치 폴더>` 를 붙이면 제거 프로그램이 끝날 때까지 기다린다(붙이지 않으면 임시 복사본을 띄우고 바로 돌아온다).
; 등록 값을 그대로 믿지 않는다: InstallLocation 이 있고(드라이브 루트가 아님), UninstallString 이 바로 그 폴더의 uninstall.exe 이고,
; 그 폴더에 옛 앱의 실행 파일이 있을 때만 돌린다. 종료 코드가 0 이 아니면 지우지 않고 알린다.
Function RemoveOldInstall
  Exch $R0
  Push $R1
  Push $R2
  Push $R3
  Push $R4
  Push $R5
  StrCpy $R1 "Software\Microsoft\Windows\CurrentVersion\Uninstall\$R0"
  ReadRegStr $R2 HKCU "$R1" "InstallLocation"
  ReadRegStr $R3 HKCU "$R1" "UninstallString"
  StrCmp "$R2$R3" "" old_done
  Push $R2
  Call TrimQuotes
  Pop $R2
  Push $R3
  Call TrimQuotes
  Pop $R3
  StrLen $R5 $R2
  IntCmp $R5 3 old_untrusted old_untrusted 0
  StrCpy $R4 "$R2\uninstall.exe"
  StrCmp $R3 $R4 0 old_untrusted
  IfFileExists "$R4" 0 old_untrusted
  IfFileExists "$R2\ergo-pad.exe" old_trusted 0
  IfFileExists "$R2\ergo-note.exe" old_trusted 0
  IfFileExists "$R2\odyssey-pad.exe" old_trusted 0
  IfFileExists "$R2\odyssey-notes.exe" old_trusted 0
  IfFileExists "$R2\odyssey-note.exe" old_trusted 0
  old_untrusted:
  DetailPrint "옛 설치본 $R0: 등록 내용이 이상하거나 제거 프로그램을 못 찾아 건너뜁니다."
  IfSilent old_done
  MessageBox MB_OK|MB_ICONEXCLAMATION "옛 설치본 $R0 의 등록 내용을 믿을 수 없어 지우지 않았습니다. 필요하면 설정 > 앱 에서 직접 지워 주세요. 설치는 계속합니다."
  Goto old_done
  old_trusted:
  ; 켜져 있으면 지우지 않는다(조용한 제거 프로그램은 켜진 앱을 강제로 닫는다)
  old_probe:
  Push "$R2\ergo-pad.exe"
  Call ProbeLocked
  Pop $R5
  StrCmp $R5 1 old_locked
  Push "$R2\ergo-note.exe"
  Call ProbeLocked
  Pop $R5
  StrCmp $R5 1 old_locked
  Push "$R2\odyssey-pad.exe"
  Call ProbeLocked
  Pop $R5
  StrCmp $R5 1 old_locked
  Push "$R2\odyssey-notes.exe"
  Call ProbeLocked
  Pop $R5
  StrCmp $R5 1 old_locked
  Push "$R2\odyssey-note.exe"
  Call ProbeLocked
  Pop $R5
  StrCmp $R5 1 old_locked
  Goto old_run
  old_locked:
  IfSilent old_skip
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "옛 설치본 $R0 이(가) 켜져 있습니다. 닫은 뒤 [다시 시도]를 누르세요. [취소]를 누르면 이 옛 설치본은 지우지 않습니다." IDRETRY old_probe
  old_skip:
  DetailPrint "옛 설치본 $R0: 켜져 있어 지우지 않았습니다."
  Goto old_done
  old_run:
  DetailPrint "옛 설치본을 지웁니다: $R0 ($R2)"
  ClearErrors
  StrCpy $R5 "실행하지 못함"
  ExecWait '"$R4" /S _?=$R2' $R5
  IfErrors old_failed
  StrCmp $R5 0 old_ok
  old_failed:
  DetailPrint "옛 설치본 $R0: 제거가 실패했습니다($R5). 지우지 않고 그대로 둡니다."
  IfSilent old_done
  MessageBox MB_OK|MB_ICONEXCLAMATION "옛 설치본 $R0 을(를) 지우지 못했습니다($R5). 옛 설치본은 그대로 있습니다. 설정 > 앱 에서 직접 지워 주세요. 설치는 계속합니다."
  Goto old_done
  old_ok:
  Delete "$R4"
  RMDir "$R2"
  ReadRegStr $R5 HKCU "$R1" "UninstallString"
  StrCmp $R5 "" old_done
  DetailPrint "옛 설치본 $R0: 제거가 끝났다는 표시가 남지 않았습니다. 설정 > 앱 에서 확인해 주세요."
  old_done:
  Pop $R5
  Pop $R4
  Pop $R3
  Pop $R2
  Pop $R1
  Pop $R0
FunctionEnd

; 스택: 절대 경로 → 이미 있으면 $Out 에 그 줄을 더한다(다섯 줄까지만 적고 나머지는 개수만 센다). 생성된 FindConflicts 가 부른다.
Function AddConflict
  Exch $R0
  IfFileExists "$R0" 0 ac_end
  IntOp $Cnt $Cnt + 1
  IntCmp $Cnt 5 ac_add ac_add ac_end
  ac_add:
  StrCpy $Out "$Out$R0$\r$\n"
  ac_end:
  Pop $R0
FunctionEnd

Function FinishConflicts
  IntCmp $Cnt 5 fc_end fc_end 0
  IntOp $Cnt $Cnt - 5
  StrCpy $Out "$Out(그 밖에 $Cnt 개 더)$\r$\n"
  fc_end:
FunctionEnd

; 설치 자리가 받을 만한지 본다. 문제가 있으면 $Out 에 안내 글, 없으면 빈 값.
; 드라이브 루트는 받지 않는다. 우리 files.lst 가 있는 폴더(다시 설치)는 받는다. 그 밖의 폴더는 새 판이 깔 경로 가운데 이미 있는 파일이 하나라도 있을 때만
; 거절한다(남의 파일 덮어쓰기를 막을 뿐이다 — 지우기는 어디서나 우리 목록으로만 한다). 제거 뒤 남은 사용자 파일·uninstall.exe 만 있는 폴더는 그대로 받는다.
Function CheckTarget
  Push $R0
  StrCpy $Out ""
  StrLen $R0 $INSTDIR
  IntCmp $R0 3 ct_root ct_root 0
  IfFileExists "$INSTDIR\*.*" 0 ct_end
  Call OurFolder
  StrCmp $Ours 1 ct_end
  Call FindConflicts
  StrCmp $Out "" ct_end
  StrCpy $Out "$INSTDIR 에는 ErgoDesigner 설치 파일이 깐 것이 아닌 파일이 같은 이름으로 이미 있어, 덮어쓰지 않으려고 설치하지 않았습니다.$\r$\n$\r$\n$Out$\r$\n이 파일을 다른 곳으로 옮기고 설치 파일을 다시 실행해 주세요."
  Goto ct_end
  ct_root:
  StrCpy $Out "$INSTDIR 는 드라이브 맨 위(또는 비어 있는 자리)여서 설치하지 않았습니다. 설치 파일을 /D=<폴더> 로 다시 실행해 폴더를 정하세요."
  ct_end:
  Pop $R0
FunctionEnd

; 옛 '오디세이' 묶음이 깔린 폴더를 찾아 $OldDir 에 둔다(없거나 받을 수 없으면 빈 값). 옛 제거 목록 키의 InstallLocation, 없으면 옛 기본 자리.
; 우리 files.lst 가 있는 폴더만 받는다(남의 폴더를 지우지 않는다). 드라이브 루트와, 새 설치 폴더와 같은 폴더(/D= 로 옛 자리를 고른 다시 설치 — 지난 설치 지우기가 처리)는 뺀다.
Function FindOldSuite
  Push $R0
  Push $R1
  StrCpy $OldDir ""
  ReadRegStr $R0 HKCU "${OLD_UNINST_KEY}" "InstallLocation"
  StrCmp $R0 "" 0 +2
  StrCpy $R0 "${OLD_DEFAULT_DIR}"
  StrLen $R1 $R0
  IntCmp $R1 3 fo_end fo_end 0
  StrCmp $R0 $INSTDIR fo_end
  StrCpy $NewDir $INSTDIR
  StrCpy $INSTDIR $R0
  Call OurFolder
  StrCpy $INSTDIR $NewDir
  StrCmp $Ours 1 0 fo_end
  StrCpy $OldDir $R0
  fo_end:
  Pop $R1
  Pop $R0
FunctionEnd

; 옛 묶음 폴더의 파일이 켜져 있으면 닫으라고 하고 다시 시도/취소(WaitUnlocked 를 옛 폴더에 돌려 쓴다). 아무것도 바꾸기 전에 부른다.
Function WaitUnlockedOld
  Call FindOldSuite
  StrCmp $OldDir "" wo_end
  StrCpy $NewDir $INSTDIR
  StrCpy $INSTDIR $OldDir
  Call WaitUnlocked
  StrCpy $INSTDIR $NewDir
  wo_end:
FunctionEnd

; 옛 개별 설치본이 하나라도 있으면 스택에 1, 없으면 0.
Function HasOldInstall
  Push $R1
  Push $R0
  StrCpy $R0 0
  ReadRegStr $R1 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ErgoPad" "UninstallString"
  StrCmp $R1 "" +2
  StrCpy $R0 1
  ReadRegStr $R1 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ErgoNote" "UninstallString"
  StrCmp $R1 "" +2
  StrCpy $R0 1
  ReadRegStr $R1 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\오디세이패드" "UninstallString"
  StrCmp $R1 "" +2
  StrCpy $R0 1
  ReadRegStr $R1 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\오디세이노트" "UninstallString"
  StrCmp $R1 "" +2
  StrCpy $R0 1
  ReadRegStr $R1 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Odyssey Notes" "UninstallString"
  StrCmp $R1 "" +2
  StrCpy $R0 1
  Exch $R0
  Exch
  Pop $R1
FunctionEnd


Function .onInstSuccess
  ${If} $WebView2Missing = 1
    IfSilent +2
    MessageBox MB_OK|MB_ICONINFORMATION "마이크로소프트 WebView2 런타임이 없는 것 같습니다.$\r$\nErgoDesigner 는 이 런타임이 있어야 열립니다(윈도 10·11 에는 보통 들어 있습니다). 이 설치 파일은 인터넷에서 아무것도 내려받지 않으니, 필요하면 마이크로소프트에서 받아 깔아 주세요."
  ${EndIf}
FunctionEnd

; ---------------------------------------------------------------------------------------------------------------------
; 구역. 맨 앞의 숨은 검사 구역이 아무것도 바꾸기 전에 설치 자리와 켜진 프로그램을 본다(옛 개별 설치본만 먼저 지워지고 중단되는 일이 없게).
; 옛 개별 설치본 지우기는 새 파일·연결을 쓰기 전에 돌아야 해서(옛 제거 프로그램이 .odpad 연결을 걷는다) 그다음이다.
Section "-검사" SecCheck
  Call CheckTarget
  StrCmp $Out "" check_ok
  DetailPrint "$Out"
  IfSilent check_silent
  MessageBox MB_OK|MB_ICONSTOP "$Out"
  check_silent:
  SetErrorLevel 4
  Abort "$Out"
  check_ok:
  Call WaitUnlocked
  Call WaitUnlockedOld
SectionEnd

; 지난 설치의 파일 지우기 — 잠금은 위 검사가 지우기 전에 목록의 모든 파일을 미리 보았다. 옛 개별 설치본 지우기보다 앞이라, 여기서 멈추면 옛 개별본은 그대로다.
; 다시 설치: 지난 설치의 files.lst 에 적힌 파일만 지우고(못 지우면 멈춘다) 빈 폴더를 정리한다. 목록에 없는 파일(사용자가 둔 것)은 그대로 둔다.
Section "-지우기" SecClean
  Call DeleteListed
  StrCmp $Out "" del_ok
  DetailPrint "지난 설치의 파일을 지우지 못했습니다: $Out"
  IfSilent del_silent
  MessageBox MB_OK|MB_ICONSTOP "지난 설치의 파일을 지우지 못해 설치를 멈췄습니다:$\r$\n$Out$\r$\n$\r$\n지난 설치의 일부가 이미 지워졌을 수 있습니다. 프로그램(트레이에 숨은 런처·앱 포함)을 모두 끝내고 이 설치 파일을 다시 실행하면 복구됩니다."
  del_silent:
  SetErrorLevel 6
  Abort "지난 설치의 파일을 지우지 못했습니다(일부가 지워졌을 수 있음 — 프로그램을 모두 닫고 이 설치 파일을 다시 실행하면 복구됩니다): $Out"
  del_ok:
  Call OurFolder
  StrCmp $Ours 1 0 +2
  Call DeleteUpdated
  Call PruneDirs
SectionEnd

; 옛 '오디세이' 묶음 넘겨받기(R0656): 옛 묶음의 files.lst 에 적힌 파일·바로 가기·제거 등록을 없앤다. 옛 제거 프로그램은 돌리지 않는다(돌리면 .odpad 연결을 걷는다).
; 앞의 검사 구역이 옛 묶음의 잠금도 미리 보았다. 지우기는 '지난 설치 지우기'와 같은 함수(DeleteListed·PruneDirs)를 옛 폴더에 돌려 쓴다 — 목록에 없는 파일(사용자가 둔 것)·%APPDATA% 자료는 그대로 둔다.
Section "-옛 묶음" SecOldSuite
  Call FindOldSuite
  StrCmp $OldDir "" os_end
  DetailPrint "옛 오디세이 묶음을 정리합니다: $OldDir"
  StrCpy $NewDir $INSTDIR
  StrCpy $INSTDIR $OldDir
  Call DeleteListed
  StrCpy $INSTDIR $NewDir
  StrCmp $Out "" os_deleted
  DetailPrint "옛 묶음의 파일을 지우지 못했습니다: $Out"
  IfSilent os_silent
  MessageBox MB_OK|MB_ICONSTOP "옛 오디세이 묶음의 파일을 지우지 못해 설치를 멈췄습니다:$\r$\n$Out$\r$\n$\r$\n옛 묶음의 일부가 이미 지워졌을 수 있습니다. 프로그램(트레이에 숨은 런처·앱 포함)을 모두 끝내고 이 설치 파일을 다시 실행하면 복구됩니다."
  os_silent:
  SetErrorLevel 6
  Abort "옛 묶음의 파일을 지우지 못했습니다(일부가 지워졌을 수 있음 — 프로그램을 모두 닫고 이 설치 파일을 다시 실행하면 복구됩니다): $Out"
  os_deleted:
  StrCpy $INSTDIR $OldDir
  Call PruneDirs
  Delete "$INSTDIR\manifest.json"
  Delete "$INSTDIR\files.lst"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  StrCpy $INSTDIR $NewDir
  Delete "$SMPROGRAMS\${OLD_LNK}"
  Delete "$DESKTOP\${OLD_LNK}"
  DeleteRegKey HKCU "${OLD_UNINST_KEY}"
  os_end:
SectionEnd

Section "옛 개별 설치본 지우기 (패드·노트)" SecOld
  Push "ErgoPad"
  Call RemoveOldInstall
  Push "ErgoNote"
  Call RemoveOldInstall
  Push "오디세이패드"
  Call RemoveOldInstall
  Push "오디세이노트"
  Call RemoveOldInstall
  Push "Odyssey Notes"
  Call RemoveOldInstall
SectionEnd

Section "ErgoDesigner" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  SetOverwrite on
  !insertmacro SUITE_INSTALL_FILES
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; 프로그램 추가/제거 — 하나. 보이는 이름은 ErgoDesigner, 키 이름(Uninstall\Ergo)은 덮어 설치가 이어지도록 그대로.
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" '"$INSTDIR\designer\ergo-designer.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" ${EST_KB}

  ; 파일 연결 — 지난 설치 파일이 걸던 .odpad 를 ErgoDesigner 로 옮기고 .odboard(판)를 더한다(--open 약속, ErgoDesigner 쪽). 도면 .dwg·.dxf 는 걸지 않는다(뷰어 탭이 없다, R0726) — 남의 연결(오토캐드 등)을 가로채지 않는다.
  ; 연결 이름은 그대로(옛 묶음 이어받기)고 명령만 바꾼다. 다시 설치해도 '이전 연결 백업'은 처음 값을 지킨다.
  ReadRegStr $R0 HKCU "Software\Classes\.odpad" ""
  ; 이전 값이 이미 우리 것이면 백업하지 않는다(자기 자신을 백업하면 제거 뒤 죽은 연결이 남는다).
  ${If} $R0 != "${PAD_CLASS}"
    WriteRegStr HKCU "Software\Classes\.odpad" "${PAD_CLASS}_backup" "$R0"
  ${EndIf}
  WriteRegStr HKCU "Software\Classes\.odpad" "" "${PAD_CLASS}"
  ; .odboard(프로젝트 판, 패드 5단계 — 기본 화면이 판이라 판 파일을 더블클릭해 열 길이가 있어야 한다)도 같은 연결·같은 명령. 이전 연결은 같은 방식으로 백업한다.
  ReadRegStr $R0 HKCU "Software\Classes\.odboard" ""
  ${If} $R0 != "${PAD_CLASS}"
    WriteRegStr HKCU "Software\Classes\.odboard" "${PAD_CLASS}_backup" "$R0"
  ${EndIf}
  WriteRegStr HKCU "Software\Classes\.odboard" "" "${PAD_CLASS}"
  WriteRegStr HKCU "Software\Classes\${PAD_CLASS}" "" "ErgoPad 문서"
  WriteRegStr HKCU "Software\Classes\${PAD_CLASS}\DefaultIcon" "" '"$INSTDIR\designer\ergo-designer.exe",0'
  WriteRegStr HKCU "Software\Classes\${PAD_CLASS}\shell" "" "open"
  WriteRegStr HKCU "Software\Classes\${PAD_CLASS}\shell\open" "" "Open with ErgoDesigner"
  WriteRegStr HKCU "Software\Classes\${PAD_CLASS}\shell\open\command" "" '"$INSTDIR\designer\ergo-designer.exe" --open "%1"'
  ; .dwg·.dxf — ErgoDesigner 는 뷰어 탭을 뺐다(R0726, 사용자 2026-12-04). 직전 판이 '연결 프로그램' 목록(OpenWithProgids)에 올린 값만 치운다 — 남의 기본 연결(오토캐드 등)은 건드리지 않는다.
  DeleteRegValue HKCU "Software\Classes\.dwg\OpenWithProgids" "${DWG_CLASS}"
  DeleteRegKey /ifempty HKCU "Software\Classes\.dwg\OpenWithProgids"
  DeleteRegKey /ifempty HKCU "Software\Classes\.dwg"
  DeleteRegValue HKCU "Software\Classes\.dxf\OpenWithProgids" "${DWG_CLASS}"
  DeleteRegKey /ifempty HKCU "Software\Classes\.dxf\OpenWithProgids"
  DeleteRegKey /ifempty HKCU "Software\Classes\.dxf"
  DeleteRegKey HKCU "Software\Classes\${DWG_CLASS}"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x1000, p 0, p 0)'

  ; 작업표시줄에 고정한 바로 가기(R0737, 사용자 2026-12-09 "작업표시줄 아이콘도 신규 아이콘으로") — 위 알림은 바탕 화면·시작 메뉴만 새로 그리고, 고정 항목은 exe 를 새 아이콘으로 덮어도 옛 그림을 쥐고 있다
  ; (가상 머신에서 재현). 고정 바로 가기 파일을 다시 써 주면 바로 새로 그린다. 대상이 이 exe 인 것만 아이콘 위치를 `<exe>,0` 으로 쓴다 — 대상·다른 속성·남의 고정 항목은 그대로.
  ; 앱도 시작 때 같은 일을 한다(자체 업데이트는 이 파일을 거치지 않는다 — ErgoDesigner `shell/src/taskbar_icon.rs`). 파워셸이 없거나 실패해도 설치는 계속한다.
  System::Call 'kernel32::SetEnvironmentVariable(t "ERGO_EXE", t "$INSTDIR\designer\ergo-designer.exe")'
  nsExec::Exec 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$$d = Join-Path $$env:APPDATA $\'Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar$\'; if (Test-Path -LiteralPath $$d) { $$s = New-Object -ComObject WScript.Shell; Get-ChildItem -LiteralPath $$d -Filter *.lnk | ForEach-Object { $$l = $$s.CreateShortcut($$_.FullName); if ($$l.TargetPath -ieq $$env:ERGO_EXE) { $$l.IconLocation = $$env:ERGO_EXE + $\',0$\'; $$l.Save() } } }"'
  Pop $R0
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x1000, p 0, p 0)'

  ; 시작 메뉴 — ErgoDesigner 하나(아이콘은 exe 안의 것). 지난 판의 런처 바로 가기(시작 메뉴 맨 위·'Ergo 단독판' 폴더·바탕 화면)는 런처를 지웠으니 치운다.
  ; 바탕 화면 것은 '바탕 화면 바로 가기' 칸과 상관없이 지운다(가리킬 런처가 없다). 하위 폴더는 비어 있을 때만 지워진다(RMDir 비재귀) — 사용자가 넣은 것이 있으면 남는다.
  Delete "$SMPROGRAMS\ErgoLauncher.lnk"
  Delete "$DESKTOP\ErgoLauncher.lnk"
  Delete "$SMPROGRAMS\${SM_FOLDER}\ErgoLauncher.lnk"
  RMDir "$SMPROGRAMS\${SM_FOLDER}"
  SetOutPath "$INSTDIR\designer"
  CreateShortcut "$SMPROGRAMS\ErgoDesigner.lnk" "$INSTDIR\designer\ergo-designer.exe"
  SetOutPath "$INSTDIR"
SectionEnd

Section "바탕 화면 바로 가기" SecDesktop
  SetOutPath "$INSTDIR\designer"
  CreateShortcut "$DESKTOP\ErgoDesigner.lnk" "$INSTDIR\designer\ergo-designer.exe"
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecOld} "예전에 따로 깐 ErgoPad·ErgoNote(옛 이름 오디세이패드·오디세이노트)를 지웁니다. 노트·설정은 지우지 않습니다. 켜져 있으면 지우지 않습니다."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} "ErgoDesigner 를 설치 폴더에 깝니다. 예전에 깐 단독판·런처가 있으면 그 프로그램 파일과 바로 가기를 지웁니다(자료·설정은 지우지 않습니다)."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "바탕 화면에 ErgoDesigner 바로 가기를 만듭니다."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; 구역 번호(${SecOld} 등)는 구역 선언 뒤에서만 쓸 수 있어 .onInit 은 구역 뒤에 둔다.
Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "64비트 윈도에서만 설치할 수 있습니다."
    SetErrorLevel 3
    Abort
  ${EndIf}
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/NODESKTOP" $R1
  ${IfNot} ${Errors}
    SectionSetFlags ${SecDesktop} 0
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/KEEPOLD" $R1
  ${IfNot} ${Errors}
    SectionSetFlags ${SecOld} 0
  ${EndIf}
  ; 옛 개별 설치본이 없으면 그 칸을 보이지 않는다.
  Call HasOldInstall
  Pop $R0
  ${If} $R0 == 0
    SectionSetText ${SecOld} ""
    SectionSetFlags ${SecOld} 0
  ${EndIf}
  ; WebView2 런타임(ErgoDesigner 가 쓴다) — 내려받지 않는다. 없으면 안내만.
  StrCpy $WebView2Missing 0
  ReadRegStr $R0 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_GUID}" "pv"
  ${If} $R0 == ""
    ReadRegStr $R0 HKCU "Software\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_GUID}" "pv"
  ${EndIf}
  ${If} $R0 == ""
  ${OrIf} $R0 == "0.0.0.0"
    StrCpy $WebView2Missing 1
  ${EndIf}
FunctionEnd

; ---------------------------------------------------------------------------------------------------------------------
Section Uninstall
  ; 이 폴더가 우리가 깐 설치 폴더(files.lst 가 있음)일 때만 지운다(제거 프로그램을 다른 데 복사해 돌려도 그 폴더를 지우지 않게).
  Call un.OurFolder
  StrCmp $Ours 1 un_ours
  SetErrorLevel 4
  Abort "ErgoDesigner 설치 폴더가 아니어서 지우지 않았습니다: $INSTDIR"
  un_ours:
  Call un.WaitUnlocked
  Call un.DeleteListed
  StrCmp $Out "" un_deleted
  DetailPrint "지우지 못한 파일이 있어 멈춥니다: $Out"
  IfSilent un_silent
  MessageBox MB_OK|MB_ICONSTOP "다음 파일을 지우지 못해 제거를 멈췄습니다:$\r$\n$Out$\r$\n$\r$\n일부는 이미 지워졌을 수 있습니다. 프로그램(트레이에 숨은 런처·앱 포함)을 모두 끝내고 제거를 다시 실행하면 마무리됩니다."
  un_silent:
  SetErrorLevel 6
  Abort "지우지 못한 파일이 있어 멈춥니다: $Out"
  un_deleted:
  Call un.DeleteUpdated
  Call un.DeleteModel
  Call un.PruneDirs
  ; 이 설치가 남긴 표식은 맨 마지막에 지운다 — 중간에 끊겨도 다시 제거할 수 있게
  Delete "$INSTDIR\manifest.json"
  Delete "$INSTDIR\files.lst"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$SMPROGRAMS\ErgoDesigner.lnk"
  Delete "$DESKTOP\ErgoDesigner.lnk"
  ; 설정의 '윈도를 켤 때 트레이에 함께 켜 두기'가 쓴 값(shell/src/open_key.rs) — 이 설치 폴더의 exe 를 가리킬 때만 지운다
  ReadRegStr $R0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "ErgoDesigner"
  StrCmp $R0 '"$INSTDIR\designer\ergo-designer.exe" --tray' 0 un_run_done
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "ErgoDesigner"
  un_run_done:

  ; 파일 연결: 이 연결이 아직 우리 것일 때만 이전 연결로 되돌린다. 되돌릴 값이 없거나 그 연결이 이미 사라졌으면 기본값을 지운다.
  ReadRegStr $R0 HKCU "Software\Classes\.odpad" ""
  StrCmp $R0 "${PAD_CLASS}" 0 un_assoc_done
  ReadRegStr $R1 HKCU "Software\Classes\.odpad" "${PAD_CLASS}_backup"
  StrCmp $R1 "" un_assoc_clear
  StrCmp $R1 "${PAD_CLASS}" un_assoc_clear
  EnumRegKey $R2 HKCU "Software\Classes\$R1\shell" 0
  StrCmp $R2 "" 0 un_assoc_ok
  EnumRegKey $R2 HKLM "Software\Classes\$R1\shell" 0
  StrCmp $R2 "" un_assoc_clear
  un_assoc_ok:
  WriteRegStr HKCU "Software\Classes\.odpad" "" "$R1"
  Goto un_assoc_done
  un_assoc_clear:
  DeleteRegValue HKCU "Software\Classes\.odpad" ""
  un_assoc_done:
  DeleteRegValue HKCU "Software\Classes\.odpad" "${PAD_CLASS}_backup"
  DeleteRegKey /ifempty HKCU "Software\Classes\.odpad"
  ; .odboard 연결도 같은 규칙(우리 것일 때만 이전 연결로 되돌리고, 없으면 기본값을 지운다).
  ReadRegStr $R0 HKCU "Software\Classes\.odboard" ""
  StrCmp $R0 "${PAD_CLASS}" 0 un_assoc_board_done
  ReadRegStr $R1 HKCU "Software\Classes\.odboard" "${PAD_CLASS}_backup"
  StrCmp $R1 "" un_assoc_board_clear
  StrCmp $R1 "${PAD_CLASS}" un_assoc_board_clear
  EnumRegKey $R2 HKCU "Software\Classes\$R1\shell" 0
  StrCmp $R2 "" 0 un_assoc_board_ok
  EnumRegKey $R2 HKLM "Software\Classes\$R1\shell" 0
  StrCmp $R2 "" un_assoc_board_clear
  un_assoc_board_ok:
  WriteRegStr HKCU "Software\Classes\.odboard" "" "$R1"
  Goto un_assoc_board_done
  un_assoc_board_clear:
  DeleteRegValue HKCU "Software\Classes\.odboard" ""
  un_assoc_board_done:
  DeleteRegValue HKCU "Software\Classes\.odboard" "${PAD_CLASS}_backup"
  DeleteRegKey /ifempty HKCU "Software\Classes\.odboard"
  DeleteRegKey HKCU "Software\Classes\${PAD_CLASS}"
  ; 앱 안 업데이트로만 올린 PC 를 위한 방어 — 직전 판이 .dwg·.dxf 연결 프로그램 목록에 올린 값(설치 단계와 같은 줄)
  DeleteRegValue HKCU "Software\Classes\.dwg\OpenWithProgids" "${DWG_CLASS}"
  DeleteRegKey /ifempty HKCU "Software\Classes\.dwg\OpenWithProgids"
  DeleteRegKey /ifempty HKCU "Software\Classes\.dwg"
  DeleteRegValue HKCU "Software\Classes\.dxf\OpenWithProgids" "${DWG_CLASS}"
  DeleteRegKey /ifempty HKCU "Software\Classes\.dxf\OpenWithProgids"
  DeleteRegKey /ifempty HKCU "Software\Classes\.dxf"
  DeleteRegKey HKCU "Software\Classes\${DWG_CLASS}"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x1000, p 0, p 0)'

  DeleteRegKey HKCU "${UNINST_KEY}"
SectionEnd
