//! Version numbers compared as numbers (`0.10.0` is above `0.9.0`): Android updates, highlights
//! shown after an update (#515).

/// `x.y.z` as a comparable triplet; `None` for any other form.
pub fn parse(v: &str) -> Option<(u64, u64, u64)> {
    let mut parts = v.trim().split('.').map(|p| {
        (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            .then(|| p.parse::<u64>().ok())
            .flatten()
    });
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn versions_parse_strictly() {
        assert_eq!(parse("0.4.47"), Some((0, 4, 47)));
        assert_eq!(parse(" 1.10.0 "), Some((1, 10, 0)));
        for bad in ["0.4", "0.4.47.1", "0.4.x", "v0.4.47", "0..1", "", "0.4.-1"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert!(parse("0.10.0") > parse("0.9.9"));
    }
}
