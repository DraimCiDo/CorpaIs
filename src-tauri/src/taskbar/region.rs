//! Map CSS pixels to the physical Win32 window region; include fractional edges.
//! Reject invalid requests instead of silently installing a truncated region.
pub(super) fn client_offset(outer: [i32; 2], client: [i32; 2]) -> Option<[i32; 2]> {
    Some([
        client[0].checked_sub(outer[0])?,
        client[1].checked_sub(outer[1])?,
    ])
}
/// A queued CSS layout must still describe the live physical client window.
pub(super) fn matches_viewport(viewport: [f64; 3], client: [i64; 2], dpi_scale: f64) -> bool {
    let [width, height, scale] = viewport;
    [width, height, scale, dpi_scale]
        .iter()
        .all(|v| v.is_finite() && *v > 0.0)
        && client.iter().all(|v| *v > 0)
        && (scale - dpi_scale).abs() < 0.001
        && (width * scale - client[0] as f64).abs() <= scale.ceil().max(2.0)
        && (height * scale - client[1] as f64).abs() <= scale.ceil().max(2.0)
}
pub(super) fn pixels(rect: [f64; 4], scale: f64, offset: [i32; 2]) -> Option<[i32; 4]> {
    let [x, y, w, h] = rect;
    if !(scale.is_finite() && scale > 0.0 && w > 0.0 && h > 0.0) {
        return None;
    }
    let coords = [
        (x * scale).floor() + f64::from(offset[0]),
        (y * scale).floor() + f64::from(offset[1]),
        ((x + w) * scale).ceil() + f64::from(offset[0]),
        ((y + h) * scale).ceil() + f64::from(offset[1]),
    ];
    if coords
        .iter()
        .any(|v| !v.is_finite() || *v < i32::MIN as f64 || *v > i32::MAX as f64)
    {
        return None;
    }
    Some(coords.map(|v| v as i32))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_outer_edges_at_mixed_dpi() {
        assert_eq!(
            pixels([0.1, 25.2, 101.2, 15.1], 1.25, [0, 0]),
            Some([0, 31, 127, 51])
        );
        assert_eq!(
            pixels([-6.5, 550.1, 110.2, 70.0], 1.5, [0, 0]),
            Some([-10, 825, 156, 931])
        );
        assert_eq!(
            pixels([30.0, 618.0, 200.0, 2.0], 1.0, [0, 0]),
            Some([30, 618, 230, 620])
        );
    }
    #[test]
    fn client_origin_on_negative_monitor() {
        let offset = client_offset([-1440, -900], [-1432, -895]).unwrap();
        assert_eq!(
            pixels([0., 0., 16., 16.], 1.25, offset),
            Some([8, 5, 28, 25])
        );
        assert!(client_offset([i32::MIN, 0], [i32::MAX, 0]).is_none());
    }
    #[test]
    fn rejects_stale_dpi_or_client_dimensions() {
        assert!(matches_viewport([1000., 620., 1.25], [1250, 775], 1.25));
        assert!(matches_viewport([801., 620., 1.25], [1001, 775], 1.25));
        assert!(matches_viewport([320., 120., 5.], [1598, 602], 5.));
        assert!(!matches_viewport([1000., 620., 1.], [1250, 775], 1.25));
        assert!(!matches_viewport([1000., 620., 1.25], [1500, 775], 1.25));
        assert!(!matches_viewport(
            [1000., 620., f64::NAN],
            [1250, 775],
            1.25
        ));
    }
    #[test]
    fn malformed_request_cannot_replace_region() {
        for rect in [
            [0., 0., 0., 3.],
            [0., 0., 1., -1.],
            [f64::NAN, 1., 1., 1.],
            [f64::MAX, 1., 1., 1.],
        ] {
            assert_eq!(pixels(rect, 1.25, [0, 0]), None);
        }
        assert_eq!(pixels([0., 0., 100., 100.], 0., [0, 0]), None);
    }
}
