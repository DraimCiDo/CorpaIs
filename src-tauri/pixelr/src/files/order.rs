// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! Names in the order people expect: without regard to capitals, and with
//! numbers by their value, so "10" comes after "9" (pure).

use std::cmp::Ordering;

/// Compares two names that are in small letters already.
pub fn natural(a: &[u8], b: &[u8]) -> Ordering {
    let (mut i, mut j) = (0, 0);
    while let (Some(&x), Some(&y)) = (a.get(i), b.get(j)) {
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let number = |s: &[u8], from: usize| {
                let start = from + s[from..].iter().take_while(|c| **c == b'0').count();
                (start, start + s[start..].iter().take_while(|c| c.is_ascii_digit()).count())
            };
            let ((s, e), (t, f)) = (number(a, i), number(b, j));
            // The longer number is the larger; alike long ones read as text.
            let by = (e - s).cmp(&(f - t)).then_with(|| a[s..e].cmp(&b[t..f]));
            if by.is_ne() {
                return by;
            }
            (i, j) = (e, f);
        } else if x != y {
            return x.cmp(&y);
        } else {
            (i, j) = (i + 1, j + 1);
        }
    }
    (a.len() - i).cmp(&(b.len() - j)).then_with(|| a.cmp(b))
}

/// Sorts on every processor when there is much to sort: the parts first, then
/// all of it, which only has to put the sorted parts together.
pub fn sort_large<T: Send>(all: &mut [T], compare: impl Fn(&T, &T) -> Ordering + Sync) {
    const LARGE: usize = 20_000;
    if all.len() > LARGE {
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(16);
        let part = all.len().div_ceil(threads);
        std::thread::scope(|s| {
            for chunk in all.chunks_mut(part) {
                s.spawn(|| chunk.sort_by(&compare));
            }
        });
    }
    all.sort_by(compare);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(names: &[&str]) -> Vec<String> {
        let mut all: Vec<String> = names.iter().map(|s| s.to_string()).collect();
        all.sort_by(|a, b| natural(a.as_bytes(), b.as_bytes()));
        all
    }

    #[test]
    fn numbers_count_by_their_value() {
        assert_eq!(sorted(&["img10", "img9", "img1", "img02"]), ["img1", "img02", "img9", "img10"]);
        assert_eq!(sorted(&["v1.10", "v1.9", "v1"]), ["v1", "v1.9", "v1.10"]);
        assert_eq!(sorted(&["b", "a 2", "a"]), ["a", "a 2", "b"]);
    }

    #[test]
    fn a_number_longer_than_any_type_is_no_problem() {
        assert_eq!(sorted(&["9999999999999999999999999999", "10000000000000000000000000000"])[0], "9999999999999999999999999999");
    }

    #[test]
    fn names_that_differ_only_in_zeros_have_one_order() {
        assert_eq!(natural(b"a01", b"a1"), natural(b"a1", b"a01").reverse());
        assert_ne!(natural(b"a01", b"a1"), Ordering::Equal);
        assert_eq!(natural(b"a1", b"a1"), Ordering::Equal);
    }

    #[test]
    fn much_is_sorted_like_little() {
        let mut large: Vec<u32> = (0..50_000u32).map(|i| i.wrapping_mul(2_654_435_761)).collect();
        let mut plain = large.clone();
        sort_large(&mut large, |a, b| a.cmp(b));
        plain.sort();
        assert_eq!(large, plain);
    }
}
