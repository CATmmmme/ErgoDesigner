//! 동점 `max`/`min`(첫 항)과 안정 정렬.
//!
//! Rust `Iterator::max_by`·`max_by_key` 는 동점이면 **마지막** 항을 낸다. 파이썬 `max` 는 첫 항이다(`min` 은 둘 다 첫 항).
//! 파이썬처럼 `item > best` 로만 바꾼다 — 그래서 `NaN` 이 첫 항이면 끝까지 남는 동작도 같다.

use crate::error::{PyError, PyResult};

/// 파이썬 `max(iterable)` — 가장 큰 항의 위치(동점은 첫 항). 빈 입력은 `None`(파이썬은 `ValueError`).
pub fn max_index<T: PartialOrd>(items: &[T]) -> Option<usize> {
    let mut best = 0;
    if items.is_empty() {
        return None;
    }
    for (i, item) in items.iter().enumerate().skip(1) {
        if *item > items[best] {
            best = i;
        }
    }
    Some(best)
}

/// 파이썬 `min(iterable)` — 가장 작은 항의 위치(동점은 첫 항).
pub fn min_index<T: PartialOrd>(items: &[T]) -> Option<usize> {
    let mut best = 0;
    if items.is_empty() {
        return None;
    }
    for (i, item) in items.iter().enumerate().skip(1) {
        if *item < items[best] {
            best = i;
        }
    }
    Some(best)
}

/// 파이썬 `max(iterable, key=key)` — 키가 가장 큰 항(동점은 첫 항).
pub fn max_by_key_first<T, K: PartialOrd>(items: impl IntoIterator<Item = T>, mut key: impl FnMut(&T) -> K) -> Option<T> {
    let mut it = items.into_iter();
    let mut best = it.next()?;
    let mut best_key = key(&best);
    for item in it {
        let k = key(&item);
        if k > best_key {
            best = item;
            best_key = k;
        }
    }
    Some(best)
}

/// 파이썬 `min(iterable, key=key)` — 키가 가장 작은 항(동점은 첫 항).
pub fn min_by_key_first<T, K: PartialOrd>(items: impl IntoIterator<Item = T>, mut key: impl FnMut(&T) -> K) -> Option<T> {
    let mut it = items.into_iter();
    let mut best = it.next()?;
    let mut best_key = key(&best);
    for item in it {
        let k = key(&item);
        if k < best_key {
            best = item;
            best_key = k;
        }
    }
    Some(best)
}

/// 파이썬 `sorted(items, key=key)`·`list.sort(key=key)` — 오름차순 **안정** 정렬.
/// 키에 `NaN`(자기 자신과 같지 않은 값)이 있으면 파이썬 결과가 정렬 알고리즘에 달려 있어 `Unsupported` 로 거절한다.
pub fn stable_sort_by_key<T, K: PartialOrd>(items: &mut [T], mut key: impl FnMut(&T) -> K) -> PyResult<()> {
    let mut keyed: Vec<(K, usize)> = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let k = key(item);
        #[allow(clippy::eq_op)]
        if k != k {
            return Err(PyError::unsupported(
                "정렬 키에 NaN 이 있어 파이썬과 같은 순서를 보장할 수 없다",
            ));
        }
        keyed.push((k, i));
    }
    keyed.sort_by(|a, b| a.0.partial_cmp(&b.0).expect("NaN 은 위에서 거절했다"));
    let order: Vec<usize> = keyed.into_iter().map(|(_, i)| i).collect();
    permute(items, &order);
    Ok(())
}

/// `order[k]` 번째 항을 `k` 번째 자리로.
fn permute<T>(items: &mut [T], order: &[usize]) {
    let mut pos: Vec<usize> = (0..items.len()).collect(); // pos[원래 자리] = 현재 자리
    let mut at: Vec<usize> = (0..items.len()).collect(); // at[현재 자리] = 원래 자리
    for (k, &want) in order.iter().enumerate() {
        let cur = pos[want];
        if cur != k {
            items.swap(k, cur);
            let displaced = at[k];
            at[cur] = displaced;
            pos[displaced] = cur;
            at[k] = want;
            pos[want] = k;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_wins_on_ties() {
        assert_eq!(max_index(&[1, 3, 3, 2]), Some(1));
        assert_eq!(min_index(&[2, 1, 1, 3]), Some(1));
        assert_eq!(max_index(&[f64::NAN, 1.0]), Some(0));
        assert_eq!(max_index(&[1.0, f64::NAN, 0.5]), Some(0));
        let v = [(0, 5.0), (1, 5.0), (2, 4.0)];
        assert_eq!(max_by_key_first(v, |p| p.1), Some((0, 5.0)));
        // Rust 표준 max_by_key 는 마지막 동점을 낸다
        assert_eq!(v.iter().max_by(|a, b| a.1.partial_cmp(&b.1).unwrap()).unwrap().0, 1);
        assert_eq!(max_index::<i32>(&[]), None);
    }

    #[test]
    fn stable_sort_keeps_tie_order() {
        let mut v = vec![("a", 2), ("b", 1), ("c", 2), ("d", 1)];
        stable_sort_by_key(&mut v, |p| p.1).unwrap();
        assert_eq!(v, vec![("b", 1), ("d", 1), ("a", 2), ("c", 2)]);
        let mut w = vec![1.0, f64::NAN];
        assert!(stable_sort_by_key(&mut w, |x| *x).is_err());
    }
}
