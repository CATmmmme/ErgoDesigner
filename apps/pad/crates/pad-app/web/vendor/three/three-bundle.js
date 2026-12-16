// 셀렉터 md-scene 이 쓰는 이름(THREE, OrbitControls) 두 개만 내보내는 입구 — three 0.187.0 원본은 고치지 않고 OrbitControls 의 맨 이름 import 만 상대 경로로 바꿨다.
import * as THREE from "./three.module.js";
import { OrbitControls } from "./OrbitControls.js";
export { THREE, OrbitControls };
