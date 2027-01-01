use super::{SPAN, WIDTH};

/// Отступ прозрачного окна от рабочего края. Если запас под раскрытую
/// панель шире экрана, центрируем относительно реально доступной ширины.
/// Размеры передаются в одной системе: физические пиксели с zoom × DPI
/// либо логические координаты слоя Wayland только с zoom.
pub(crate) fn horizontal_origin(work_width: i32, scale: f64, offset: f64) -> i32 {
    let work_width = work_width.max(0);
    let span = (SPAN * scale).min(f64::from(work_width));
    let free = work_width - span.round() as i32;
    let side = ((WIDTH * scale - span) / 2.0).round() as i32;
    let fraction = 0.5 + offset.clamp(-50.0, 50.0) / 100.0;
    (f64::from(free) * fraction).round() as i32 - side
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_offsets_and_transparent_margins_on_wide_screens() {
        assert_eq!(horizontal_origin(1920, 1.0, -50.0), -120);
        assert_eq!(horizontal_origin(1920, 1.0, 0.0), 460);
        assert_eq!(horizontal_origin(1920, 1.0, 90.0), 1040);
        // 1279 − 950 оставляет нечётное число пикселей при DPI 125 %.
        assert_eq!(horizontal_origin(1279, 1.25, 0.0), 15);
    }

    #[test]
    fn a_narrow_screen_is_centered_even_with_an_extreme_offset() {
        for offset in [-50.0, 0.0, 50.0] {
            // Основное окно остаётся шириной 2000, панель — максимум 1250.
            assert_eq!(horizontal_origin(1250, 2.0, offset), -375);
            let center = f64::from(horizontal_origin(705, 1.75, offset)) + WIDTH * 1.75 / 2.0;
            assert!((center - 352.5).abs() <= 0.5);
        }
    }

    #[test]
    fn scaled_wayland_and_physical_positions_agree_to_a_pixel() {
        let logical_origin = horizontal_origin(600, 1.25, -50.0);
        let physical_origin = horizontal_origin(900, 1.25 * 1.5, -50.0);
        assert!((f64::from(physical_origin) - f64::from(logical_origin) * 1.5).abs() <= 1.0);
    }
}
