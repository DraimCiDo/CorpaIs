//! Pure Start/Search placement in physical monitor coordinates.
//! The caller converts the live WebView client center to desktop pixels.
#[derive(Clone, Copy)]
pub(super) enum View {
    Start { top: bool, center: f64 },
    Search { percent: u32 },
}

pub(super) fn place(
    area: [i32; 4],
    scale: f64,
    logical_size: [f64; 2],
    inset: f64,
    view: View,
) -> Option<[i32; 4]> {
    let [l, t, r, b] = area.map(i64::from);
    let monitor_width = r - l;
    let monitor_height = b - t;
    if monitor_width <= 0 || monitor_height <= 0
        || !scale.is_finite() || scale <= 0.0
        || logical_size.iter().any(|v| !v.is_finite() || *v <= 0.0)
    {
        return None;
    }
    let px = |value: f64| (value * scale).round() as i64;
    let width = px(logical_size[0]).clamp(1, monitor_width.min(i64::from(i32::MAX)));
    let reserved = if inset.is_finite() { px(inset).clamp(0, monitor_height - 1) } else { 0 };
    let (center, top, max_height) = match view {
        View::Start { top, center } => (
            if center.is_finite() { center } else { (l + r) as f64 / 2.0 },
            if top { t + reserved } else { b - reserved },
            monitor_height - reserved,
        ),
        View::Search { percent } => {
            let from_top = (monitor_height * i64::from(percent.min(100)) / 100).min(monitor_height - 1);
            ((l + r) as f64 / 2.0, t + from_top, monitor_height - reserved.max(from_top))
        }
    };
    let height = px(logical_size[1]).clamp(1, max_height.min(i64::from(i32::MAX)));
    let left = ((center - width as f64 / 2.0).round() as i64).clamp(l, r - width);
    let y = if matches!(view, View::Start { top: false, .. }) { top - height } else { top };
    Some([left as i32, y as i32, width as i32, height as i32])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aligns_to_real_bar_center_and_keeps_vertical_edges() {
        let area = [0, 0, 1920, 1080];
        let size = [804., 602.];
        assert_eq!(place(area, 1., size, 64., View::Start { top: false, center: 625. }), Some([223, 414, 804, 602]));
        assert_eq!(place(area, 1., size, 64., View::Start { top: true, center: 625. }), Some([223, 64, 804, 602]));
        assert_eq!(place(area, 1., size, 64., View::Start { top: false, center: 120. }), Some([0, 414, 804, 602]));
        assert_eq!(place(area, 1., size, 64., View::Start { top: false, center: 1840. }), Some([1116, 414, 804, 602]));
    }
    #[test]
    fn handles_negative_origin_mixed_dpi_and_narrow_display() {
        let area = [-1600, -180, 0, 720];
        assert_eq!(place(area, 1.25, [804., 602.], 64., View::Start { top: false, center: -800. }), Some([-1303, -113, 1005, 753]));
        assert_eq!(place([-640, 200, 0, 680], 1.5, [1038., 775.], 64., View::Start { top: false, center: -550. }), Some([-640, 200, 640, 384]));
    }
    #[test]
    fn search_remains_monitor_centered_and_never_extends_beyond_monitor() {
        assert_eq!(place([1280, -100, 2560, 620], 1., [584., 600.], 64., View::Search { percent: 20 }), Some([1628, 44, 584, 576]));
        assert_eq!(place([-400, 0, 0, 250], 2., [900., 650.], 100., View::Search { percent: 60 }), Some([-400, 150, 400, 50]));
    }
    #[test]
    fn invalid_monitor_or_scale_rejected() {
        assert!(place([0, 0, 0, 500], 1., [500., 200.], 0., View::Search { percent: 20 }).is_none());
        assert!(place([0, 0, 800, 600], f64::NAN, [500., 200.], 0., View::Search { percent: 20 }).is_none());
    }
}
