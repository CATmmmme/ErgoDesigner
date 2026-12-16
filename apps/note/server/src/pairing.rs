//! 기기 등록 코드와 요청 속도 제한 — `sync_server.py` 의 `Pairing`·`RateLimiter`.

use crate::format::*;
use crate::store::Clock;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

pub type Announce = Arc<dyn Fn(&str) + Send + Sync>;

struct PairState {
    code: Option<String>,
    expires: f64,
    tries: u32,
    ip_fails: HashMap<String, Vec<f64>>,
}

/// 6자리 등록 코드. 서버 창에만 찍힌다. 일회용·5분 만료·5번 틀리면 잠금(새 코드를 서버에서 다시 받아야 함).
pub struct Pairing {
    announce: Announce,
    clock: Clock,
    st: Mutex<PairState>,
}

/// 파이썬에서 잡히지 않은 예외 — 응답 없이 연결이 닫힌다
#[derive(Debug, PartialEq)]
pub struct Crash;

impl Pairing {
    pub fn new(announce: Announce, clock: Clock) -> Pairing {
        Pairing { announce, clock, st: Mutex::new(PairState { code: None, expires: 0.0, tries: 0, ip_fails: HashMap::new() }) }
    }

    pub fn new_code(&self) -> String {
        let code = {
            let mut s = self.st.lock().unwrap_or_else(PoisonError::into_inner);
            let c = format!("{:06}", randbelow(1_000_000));
            s.code = Some(c.clone());
            s.expires = (self.clock)() + CODE_TTL;
            s.tries = 0;
            c
        };
        (self.announce)(&format!("[기기 등록 코드] {code}  ({}분 동안, 한 번만 쓸 수 있어요)", (CODE_TTL as i64) / 60));
        code
    }

    fn locked(&self, s: &mut PairState, ip: &str) -> bool {
        let now = (self.clock)();
        let Some(fails) = s.ip_fails.get_mut(ip) else { return false };
        fails.retain(|t| *t > now - IP_PAIR_LOCK);
        let n = fails.len();
        if n == 0 {
            s.ip_fails.remove(ip);
        }
        n >= IP_PAIR_FAILS
    }

    /// 표가 TRACK_MAX 를 넘으면 15분이 지난 기록을 치우고, 그래도 넘으면 잠기지 않은(5번 미만) 주소·오래된 주소부터 절반으로 줄인다 — 잠긴 주소는 마지막에 밀어낸다
    fn sweep(s: &mut PairState, now: f64) {
        s.ip_fails.retain(|_, fails| {
            fails.retain(|t| *t > now - IP_PAIR_LOCK);
            !fails.is_empty()
        });
        if s.ip_fails.len() > TRACK_MAX {
            let mut order: Vec<(bool, f64, String)> = s.ip_fails.iter().map(|(ip, f)| (f.len() >= IP_PAIR_FAILS, f.iter().cloned().fold(f64::MIN, f64::max), ip.clone())).collect();
            order.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
            let drop = s.ip_fails.len() - TRACK_MAX / 2;
            for (_, _, ip) in order.into_iter().take(drop) {
                s.ip_fails.remove(&ip);
            }
        }
    }

    pub fn ip_locked(&self, ip: &str) -> bool {
        let mut s = self.st.lock().unwrap_or_else(PoisonError::into_inner);
        self.locked(&mut s, ip)
    }

    /// 표에 든 주소 수(시험·점검용)
    pub fn tracked(&self) -> usize {
        self.st.lock().unwrap_or_else(PoisonError::into_inner).ip_fails.len()
    }

    /// 맞으면 Ok(true). 코드가 살아 있는데 글자에 ASCII 가 아닌 것이 있으면 Err — 파이썬 `hmac.compare_digest` 가 TypeError 로 응답 없이 연결을 끊는 동작
    pub fn check(&self, code: &str, ip: &str) -> Result<bool, Crash> {
        if self.ip_locked(ip) {
            return Ok(false);
        }
        let mut s = self.st.lock().unwrap_or_else(PoisonError::into_inner);
        let now = (self.clock)();
        let ok = if s.code.is_none() || now > s.expires {
            s.code = None;
            false
        } else {
            let want = s.code.clone().unwrap_or_default();
            if !code.is_ascii() {
                return Err(Crash);
            }
            compare_digest(code.as_bytes(), want.as_bytes())
        };
        if ok {
            s.code = None;
        } else {
            s.ip_fails.entry(ip.to_string()).or_default().push(now);
            if s.ip_fails.len() > TRACK_MAX {
                Self::sweep(&mut s, now);
            }
            if s.code.is_some() {
                s.tries += 1;
                if s.tries >= CODE_MAX_TRIES {
                    s.code = None;
                    drop(s);
                    (self.announce)("[기기 등록] 5번 틀려서 코드를 잠갔어요. 새 코드가 필요하면 서버 창에 '코드' 를 입력해 주세요.");
                }
            }
        }
        Ok(ok)
    }
}

/// 주소별 토큰 통. 초당 rate 개, 최대 burst 개.
pub struct RateLimiter {
    rate: f64,
    burst: f64,
    clock: Arc<dyn Fn() -> f64 + Send + Sync>,
    buckets: Mutex<HashMap<String, (f64, f64)>>,
}

impl RateLimiter {
    pub fn new(rate: f64, burst: f64, clock: Arc<dyn Fn() -> f64 + Send + Sync>) -> RateLimiter {
        RateLimiter { rate, burst, clock, buckets: Mutex::new(HashMap::new()) }
    }

    /// 표가 TRACK_MAX 를 넘으면 다시 가득 찬 통(= 처음 보는 주소와 같은 것)을 치우고, 그래도 넘으면 가장 찬 통부터 절반으로 줄인다 — 비운 통은 마지막에 밀어낸다
    fn sweep(&self, b: &mut HashMap<String, (f64, f64)>, now: f64) {
        let proj = |v: &(f64, f64)| self.burst.min(v.0 + (now - v.1) * self.rate);
        b.retain(|_, v| proj(v) < self.burst);
        if b.len() > TRACK_MAX {
            let mut order: Vec<(f64, String)> = b.iter().map(|(k, v)| (proj(v), k.clone())).collect();
            order.sort_by(|a, c| c.0.total_cmp(&a.0)); // 가장 찬 통이 앞
            let drop = b.len() - TRACK_MAX / 2;
            for (_, k) in order.into_iter().take(drop) {
                b.remove(&k);
            }
        }
    }

    /// 통 표에 든 주소 수(시험·점검용)
    pub fn tracked(&self) -> usize {
        self.buckets.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    pub fn monotonic() -> Arc<dyn Fn() -> f64 + Send + Sync> {
        let t0 = std::time::Instant::now();
        Arc::new(move || t0.elapsed().as_secs_f64())
    }

    /// 통과면 0(토큰 하나 씀), 막히면 토큰 하나가 찰 때까지의 초(올림) — 429 의 Retry-After
    pub fn wait(&self, key: &str) -> u64 {
        let mut b = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);
        let now = (self.clock)();
        let (tokens, last) = b.get(key).copied().unwrap_or((self.burst, now));
        let tokens = self.burst.min(tokens + (now - last) * self.rate);
        let ok = tokens >= 1.0;
        b.insert(key.to_string(), (if ok { tokens - 1.0 } else { tokens }, now));
        if b.len() > TRACK_MAX {
            self.sweep(&mut b, now);
        }
        if ok {
            0
        } else {
            (((1.0 - tokens) / self.rate).ceil() as u64).max(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::TRACK_MAX;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn fake() -> (Arc<AtomicU64>, Clock) {
        let t = Arc::new(AtomicU64::new(1_800_000_000f64.to_bits()));
        let t2 = t.clone();
        (t, Arc::new(move || f64::from_bits(t2.load(Ordering::SeqCst))))
    }
    fn advance(t: &AtomicU64, d: f64) {
        t.store((f64::from_bits(t.load(Ordering::SeqCst)) + d).to_bits(), Ordering::SeqCst);
    }
    fn make() -> (Pairing, Arc<Mutex<Vec<String>>>, Arc<AtomicU64>) {
        let msgs = Arc::new(Mutex::new(vec![]));
        let m2 = msgs.clone();
        let (t, clock) = fake();
        (Pairing::new(Arc::new(move |s| m2.lock().unwrap().push(s.to_string())), clock), msgs, t)
    }

    // 파이썬 PairingTests.test_one_time
    #[test]
    fn one_time() {
        let (p, _, _) = make();
        let code = p.new_code();
        assert_eq!(p.check(&code, "1.1.1.1"), Ok(true));
        assert_eq!(p.check(&code, "1.1.1.1"), Ok(false));
    }

    // test_expires_after_5_minutes
    #[test]
    fn expires_after_5_minutes() {
        let (p, _, t) = make();
        let code = p.new_code();
        advance(&t, 301.0);
        assert_eq!(p.check(&code, "1.1.1.1"), Ok(false));
    }

    // test_locks_after_5_wrong
    #[test]
    fn locks_after_5_wrong() {
        let (p, msgs, _) = make();
        let code = p.new_code();
        let wrong = if code != "000000" { "000000" } else { "111111" };
        for i in 0..5 {
            assert_eq!(p.check(wrong, &format!("10.0.0.{i}")), Ok(false));
        }
        assert_eq!(p.check(&code, "10.0.0.99"), Ok(false), "5번 틀리면 맞는 코드도 막힘");
        assert!(msgs.lock().unwrap().iter().any(|m| m.contains("잠갔어요")));
    }

    // test_ip_lockout
    #[test]
    fn ip_lockout() {
        let (p, _, _) = make();
        p.new_code();
        for _ in 0..5 {
            let _ = p.check("999999x", "9.9.9.9");
        }
        let code = p.new_code();
        assert_eq!(p.check(&code, "9.9.9.9"), Ok(false), "같은 주소는 15분 막힘");
        assert_eq!(p.check(&code, "8.8.8.8"), Ok(true));
    }

    #[test]
    fn announce_line_and_non_ascii_crash_quirk() {
        let (p, msgs, _) = make();
        let code = p.new_code();
        let line = msgs.lock().unwrap()[0].clone();
        assert_eq!(line, format!("[기기 등록 코드] {code}  (5분 동안, 한 번만 쓸 수 있어요)"));
        assert_eq!(p.check("한글", "2.2.2.2"), Err(Crash));
    }

    #[test]
    fn limiter_burst_and_retry_after() {
        let (t, clock) = fake();
        let l = RateLimiter::new(0.001, 5.0, clock);
        let r: Vec<u64> = (0..8).map(|_| l.wait("a")).collect();
        assert_eq!(&r[..5], &[0; 5]);
        assert!(r[5] >= 999 && r[5] <= 1000, "{r:?}");
        assert_eq!(l.wait("b"), 0, "주소마다 따로");
        advance(&t, 1000.0);
        assert_eq!(l.wait("a"), 0);
    }

    // R0625 지적 2 — 새 주소마다 커지던 표가 묶인다(파이썬 GrowthBoundTests 와 같은 뜻)
    #[test]
    fn pairing_ip_table_stays_bounded() {
        let (p, _, _) = make();
        for i in 0..20000 {
            p.ip_locked(&format!("q{i}"));
        }
        assert!(p.tracked() <= 8192, "묻기만 한 주소가 표에 쌓인다: {}", p.tracked());
        p.new_code();
        for i in 0..20000 {
            let _ = p.check("x", &format!("f{i}"));
            p.st.lock().unwrap().code = Some("123456".into()); // 코드 잠금(5번)에 걸리지 않게 — 주소별 표만 본다
            p.st.lock().unwrap().tries = 0;
        }
        assert!(p.tracked() <= 8192, "틀린 주소가 표에 쌓인다: {}", p.tracked());
    }

    #[test]
    fn locked_address_survives_a_flood_and_expires() {
        let (p, _, t) = make();
        p.new_code();
        let reset = |p: &Pairing| {
            let mut s = p.st.lock().unwrap();
            s.code = Some("123456".into());
            s.tries = 0;
        };
        for _ in 0..5 {
            let _ = p.check("999999x", "6.6.6.6");
            reset(&p);
        }
        assert!(p.ip_locked("6.6.6.6"));
        for i in 0..20000 {
            let _ = p.check("x", &format!("f{i}"));
            reset(&p);
        }
        assert!(p.ip_locked("6.6.6.6"), "한 번씩 틀린 주소들이 잠긴 주소를 밀어냈다");
        advance(&t, 901.0);
        assert!(!p.ip_locked("6.6.6.6"), "15분이 지나면 풀린다");
    }

    #[test]
    fn expired_ips_are_swept() {
        let (p, _, t) = make();
        p.new_code();
        for i in 0..TRACK_MAX - 100 {
            let _ = p.check("x", &format!("a{i}"));
            let mut s = p.st.lock().unwrap();
            s.code = Some("123456".into());
            s.tries = 0;
        }
        advance(&t, 901.0);
        for i in 0..300 {
            let _ = p.check("x", &format!("b{i}"));
            let mut s = p.st.lock().unwrap();
            s.code = Some("123456".into());
            s.tries = 0;
        }
        assert!(p.tracked() <= 400, "15분이 지난 항목이 안 치워진다: {}", p.tracked());
    }

    #[test]
    fn limiter_table_stays_bounded() {
        let (t, clock) = fake();
        let l = RateLimiter::new(50.0, 400.0, clock);
        for i in 0..20000 {
            l.wait(&format!("k{i}"));
            if i % 500 == 499 {
                advance(&t, 0.1); // 통이 다시 차는 시간(1/50 초)이 지난 옛 주소는 새 주소와 같다
            }
        }
        assert!(l.tracked() <= 8192, "{}", l.tracked());
    }

    #[test]
    fn limiter_flood_keeps_drained_bucket_and_answers() {
        let (t, clock) = fake();
        let l = RateLimiter::new(50.0, 400.0, clock);
        let waits: Vec<u64> = (0..402).map(|_| l.wait("victim")).collect();
        assert!(waits[..400].iter().all(|w| *w == 0));
        assert!(waits[400] > 0);
        for i in 0..20000 {
            assert_eq!(l.wait(&format!("k{i}")), 0); // 시계가 안 가는 동안 새 주소 2만 개 — 비운 통은 밀려나지 않는다
        }
        assert!(l.tracked() <= 8192, "{}", l.tracked());
        assert!(l.wait("victim") > 0);
        advance(&t, 1.0);
        assert_eq!(l.wait("victim"), 0, "시간이 지나면 다시 찬다");
    }
}
