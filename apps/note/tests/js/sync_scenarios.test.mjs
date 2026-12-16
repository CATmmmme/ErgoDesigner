// 두 가상 기기 동기화 시나리오(sync_scenarios.mjs)를 가짜 서버로 돌린다 — 진짜 서버는 tests/test_server.py → e2e_sync.mjs 가 같은 시나리오를 잰다.
import { run } from "./harness.mjs";
import { FakeServer } from "./fakeserver.mjs";
import { syncScenarios } from "./sync_scenarios.mjs";

const server = new FakeServer();
syncScenarios((who) => server.api(who));
await run();
