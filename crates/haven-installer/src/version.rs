//! Which of two versions of Haven is newer.

use std::cmp::Ordering;

/// Compares `1.2.3` and `1.2.3-rc.1` as semantic versioning does: a version
/// with a suffix comes before the one without.
pub fn compare(a: &str, b: &str) -> Ordering {
    let split = |v: &str| match v.split_once('-') {
        Some((numbers, suffix)) => (numbers.to_string(), Some(suffix.to_string())),
        None => (v.to_string(), None),
    };
    let ((a, a_suffix), (b, b_suffix)) = (split(a), split(b));
    parts(&a, &b).then_with(|| match (a_suffix, b_suffix) {
        (Some(a), Some(b)) => parts(&a, &b),
        (a, b) => a.is_none().cmp(&b.is_none()),
    })
}

/// Part by part; a number comes before a word, and a missing part before any.
fn parts(a: &str, b: &str) -> Ordering {
    let key = |p: &str| {
        (p.parse::<u64>().map_err(|_| p.to_string()))
            .map_or_else(|word| (1, 0, word), |number| (0, number, String::new()))
    };
    a.split('.').map(key).cmp(b.split('.').map(key))
}

#[cfg(test)]
mod tests {
    use super::compare;

    #[test]
    fn versions_in_order() {
        let order = [
            "0.1.0",
            "0.3.2-ip.1",
            "0.3.2-ip.2",
            "0.3.2-ip.10",
            "0.3.2-rc.1",
            "0.3.2",
            "0.3.10",
            "0.10.0",
            "1.0",
            "1.0.0",
        ];
        for (i, a) in order.iter().enumerate() {
            for (j, b) in order.iter().enumerate() {
                assert_eq!(compare(a, b), i.cmp(&j), "{a} and {b}");
            }
        }
    }
}
