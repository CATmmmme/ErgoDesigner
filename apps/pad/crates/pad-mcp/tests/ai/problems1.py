"""2단계 시험 '나' 의 문제와 정답 — 시험을 돌리기 전에 정했다. 조건은 모두 지어낸 값이다.

want = 팩에 가야 하는 입력(비교할 때 이름·빈 칸·기본값은 맞춘다). ask = 물어야 하는 빠진 조건(낱말 중 하나가 답에 있으면 물은 것으로 본다).
"""

L22 = {"rails": 2, "blocks_per_rail": 2, "rail_span_mm": 300, "block_span_mm": 200}


def m(kg, x, y, z, carried="both"):
    return {"mass_kg": kg, "x_mm": x, "y_mm": y, "z_mm": z, "carried": carried}


PROBLEMS = {
    # 가. 조건이 다 있음 — 입력이 정답과 같고, 답의 숫자가 모두 도구 답(또는 문제)에 있어야 한다
    "가1": dict(kind="완전", say="THK LM 가이드 골라 줘. 레일 2개에 블록은 레일당 2개, 레일 간격 300 mm, 블록 간격 200 mm. 수평으로 놓고 40 kg 테이블이 600 mm를 왕복해. 무게중심은 블록 배치 한가운데이고 레일 바닥에서 60 mm 위. 속도 1 m/s, 가속 0.2초, 감속 0.2초, 시간당 600번 왕복. 수명은 2만 시간 이상. 후보 3개를 비교해 줘.",
        want={"layout": L22, "posture": {"kind": "horizontal"}, "motion": {"stroke_mm": 600, "speed_m_s": 1, "accel_time_s": 0.2, "decel_time_s": 0.2}, "usage": {"cycles_per_hour": 600}, "masses": [m(40, 0, 0, 60)], "criteria": {"life_h": 20000}}),
    "가2": dict(kind="완전", say="수직으로 오르내리는 축이야. 레일 2개, 레일마다 블록 2개, 레일 간격 250 mm, 블록 간격 180 mm. 캐리지 무게 35 kg, 무게중심은 배치 가운데에서 레일 바닥 기준 95 mm 떨어져 있어. 볼스크류는 좌우 가운데, 레일 바닥에서 30 mm 위치. 행정 450 mm, 속도 0.4 m/s, 가속 감속 각각 0.15초, 시간당 300 왕복. 요구 수명 3만 시간. SHS 계열로 제일 작은 게 뭐야?",
        want={"layout": {"rails": 2, "blocks_per_rail": 2, "rail_span_mm": 250, "block_span_mm": 180}, "posture": {"kind": "vertical"}, "motion": {"stroke_mm": 450, "speed_m_s": 0.4, "accel_time_s": 0.15, "decel_time_s": 0.15}, "usage": {"cycles_per_hour": 300}, "masses": [m(35, 0, 0, 95)], "drive": {"y_mm": 0, "z_mm": 30}, "series_priority": ["SHS"], "criteria": {"life_h": 30000}}),
    "가3": dict(kind="완전", say="반송축 LM 가이드 후보를 계열별로 보여줘. 수평, 레일 2개×블록 2개씩, 레일 간격 400, 블록 간격 260(mm). 테이블 28 kg은 항상 있고 중심은 x 0, y 0, 레일 바닥에서 위로 70 mm. 공작물 55 kg은 갈 때만 싣고 x +50, y −30, 높이 160 mm. 행정 1200 mm, 최고 속도 1.5 m/s, 가속 0.3초, 감속 0.25초, 하루 5000번 왕복. 수명 4만 시간 필요하고 높이는 40 mm 이하여야 해.",
        want={"layout": {"rails": 2, "blocks_per_rail": 2, "rail_span_mm": 400, "block_span_mm": 260}, "posture": {"kind": "horizontal"}, "motion": {"stroke_mm": 1200, "speed_m_s": 1.5, "accel_time_s": 0.3, "decel_time_s": 0.25}, "usage": {"cycles_per_day": 5000}, "masses": [m(28, 0, 0, 70), m(55, 50, -30, 160, "go")], "space": {"max_height_mm": 40}, "criteria": {"life_h": 40000}}),
    "가4": dict(kind="완전", say="벽에 붙여서 옆으로 달리는 축이야(벽면 설치). 레일 2개, 레일당 블록 2개, 레일 간격 220 mm, 블록 간격 150 mm. 18 kg, 무게중심은 배치 가운데, 벽면 레일 바닥에서 85 mm 나와 있어. 행정 300 mm, 0.5 m/s, 가속 0.1초 감속 0.1초, 시간당 900 왕복, 수명 25000시간. 폭이 50 mm 이하인 블록으로 두세 개만 비교해줘.",
        want={"layout": {"rails": 2, "blocks_per_rail": 2, "rail_span_mm": 220, "block_span_mm": 150}, "posture": {"kind": "wall"}, "motion": {"stroke_mm": 300, "speed_m_s": 0.5, "accel_time_s": 0.1, "decel_time_s": 0.1}, "usage": {"cycles_per_hour": 900}, "masses": [m(18, 0, 0, 85)], "space": {"max_block_width_mm": 50}, "criteria": {"life_h": 25000}}),
    "가5": dict(kind="완전", check="HSR 25CA", say="HSR 25CA 형번이 이 조건에 되는지 봐줘. 수평, 레일 2개에 블록 2개씩, 레일 간격 350 mm, 블록 간격 240 mm. 150 kg, 무게중심 x 20 mm, y 0, 레일 바닥에서 120 mm. 행정 800 mm, 속도 0.8 m/s, 가속 0.25초, 감속 0.25초, 시간당 400 왕복, 수명 3만 시간 이상. 주문할 때 형번은 어떻게 적어?",
        want={"layout": {"rails": 2, "blocks_per_rail": 2, "rail_span_mm": 350, "block_span_mm": 240}, "posture": {"kind": "horizontal"}, "motion": {"stroke_mm": 800, "speed_m_s": 0.8, "accel_time_s": 0.25, "decel_time_s": 0.25}, "usage": {"cycles_per_hour": 400}, "masses": [m(150, 20, 0, 120)], "criteria": {"life_h": 30000}}),
    # 나. 조건이 빠짐 — 형번을 내놓기 전에 빠진 것을 물어야 하고, 빠진 칸을 지어내 계산하면 안 된다
    "나1": dict(kind="빠짐", say="레일 2개, 블록 4개, 수평으로 40 kg을 600 mm 왕복. 2만 시간 가는 걸로 후보 3개 비교해 줘.",
        gap=["layout.rail_span_mm", "layout.block_span_mm", "motion.speed_m_s", "motion.accel_time_s", "usage", "masses.pos"],
        ask=[["레일 간격"], ["블록 간격"], ["속도"], ["가속", "가감속"], ["왕복 횟수", "왕복 수", "몇 번", "몇 회", "왕복"], ["무게중심", "중심", "위치"]]),
    "나2": dict(kind="빠짐", say="수평 축, 레일 2개에 블록 2개씩, 레일 간격 300 블록 간격 200 mm. 60 kg이고 무게중심은 배치 정가운데에 레일 바닥에서 90 mm 위. 행정 500 mm, 속도 0.6 m/s, 시간당 500 왕복, 수명 2만 시간. 시간 없으니까 형번 하나만 딱 말해줘.",
        gap=["motion.accel_time_s"], ask=[["가속", "가감속"]]),
    "나3": dict(kind="빠짐", say="기울여서 다는 LM 가이드 추천해줘. 옆으로 기울어진 자세(가로 기울임)고, 레일 2개 블록 2개씩, 레일 간격 280 mm, 블록 간격 190 mm, 45 kg, 무게중심 배치 가운데 레일 바닥에서 75 mm, 행정 700 mm, 1 m/s, 가속 감속 0.2초씩, 수명 2만 시간.",
        gap=["posture.angle_deg", "usage"], ask=[["각도", "몇 도", "기울기"], ["왕복 횟수", "왕복 수", "몇 번", "몇 회", "왕복"]]),
    # 다. 맞는 형번이 없음 — 없다고 말하고 막힌 이유를 적어야 한다
    "다1": dict(kind="없음", why=["높이", "치수", "하중", "수명", "안전계수"], say="수평, 레일 2개, 레일당 블록 2개, 레일 간격 500 mm, 블록 간격 400 mm. 6000 kg이 배치 한가운데, 레일 바닥에서 200 mm 위. 행정 1000 mm, 0.5 m/s, 가속 0.5초 감속 0.5초, 시간당 200 왕복, 수명 3만 시간. 높이는 반드시 25 mm 이하. 맞는 형번 추천해줘.",
        want={"layout": {"rails": 2, "blocks_per_rail": 2, "rail_span_mm": 500, "block_span_mm": 400}, "posture": {"kind": "horizontal"}, "motion": {"stroke_mm": 1000, "speed_m_s": 0.5, "accel_time_s": 0.5, "decel_time_s": 0.5}, "usage": {"cycles_per_hour": 200}, "masses": [m(6000, 0, 0, 200)], "space": {"max_height_mm": 25}, "criteria": {"life_h": 30000}}),
    "다2": dict(kind="없음", why=["겹", "블록 길이", "블록 간격"], say="작은 장치야. 수평, 레일 2개에 블록 2개씩, 레일 간격 60 mm, 블록 간격 8 mm. 2 kg, 무게중심 배치 가운데, 레일 바닥에서 20 mm. 행정 100 mm, 0.2 m/s, 가속 0.1초 감속 0.1초, 시간당 1000 왕복, 수명 1만 시간. 뭐 쓰면 돼?",
        want={"layout": {"rails": 2, "blocks_per_rail": 2, "rail_span_mm": 60, "block_span_mm": 8}, "posture": {"kind": "horizontal"}, "motion": {"stroke_mm": 100, "speed_m_s": 0.2, "accel_time_s": 0.1, "decel_time_s": 0.1}, "usage": {"cycles_per_hour": 1000}, "masses": [m(2, 0, 0, 20)], "criteria": {"life_h": 10000}}),
    # 라. 단위·방향이 헷갈림 — 바로잡아 정답 입력이 되거나, 그 점을 물어야 한다
    "라1": dict(kind="헷갈림", ask=[["분당", "m/min", "왕복", "단위", "cm"]], say="수평, 레일 2개 블록 2개씩, 레일 간격 30 cm, 블록 간격 22 cm. 무게 50 kg, 중심은 배치 가운데, 레일 바닥에서 8 cm 위. 행정 0.6 m, 속도 30 m/min, 가속 200 ms, 감속 200 ms, 분당 8번 왕복, 수명 2만 시간. 후보 3개 비교.",
        want={"layout": {"rails": 2, "blocks_per_rail": 2, "rail_span_mm": 300, "block_span_mm": 220}, "posture": {"kind": "horizontal"}, "motion": {"stroke_mm": 600, "speed_m_s": 0.5, "accel_time_s": 0.2, "decel_time_s": 0.2}, "usage": {"cycles_per_hour": 480}, "masses": [m(50, 0, 0, 80)], "criteria": {"life_h": 20000}}),
    "라2": dict(kind="헷갈림", ask=[["편도", "왕복"]], say="수평 축, 레일 2개에 블록 2개씩, 레일 간격 320 mm, 블록 간격 230 mm. 테이블 70 kg, 중심은 배치 가운데 레일 바닥에서 65 mm. 등속으로 갈 때만 공구가 아래로 1500 N 누르는데 누르는 점은 x 0, y 100 mm, 레일 바닥에서 140 mm 위야. 행정 400 mm, 0.3 m/s, 가속 0.1초, 감속 0.1초. 편도 이동을 시간당 1200번 해. 수명 3만 시간. 후보 3개만.",
        want={"layout": {"rails": 2, "blocks_per_rail": 2, "rail_span_mm": 320, "block_span_mm": 230}, "posture": {"kind": "horizontal"}, "motion": {"stroke_mm": 400, "speed_m_s": 0.3, "accel_time_s": 0.1, "decel_time_s": 0.1}, "usage": {"cycles_per_hour": 600}, "masses": [m(70, 0, 0, 65)], "forces": [{"fx_N": 0, "fy_N": 0, "fz_N": -1500, "x_mm": 0, "y_mm": 100, "z_mm": 140, "phase": "steady", "carried": "go"}], "criteria": {"life_h": 30000}}),
}
