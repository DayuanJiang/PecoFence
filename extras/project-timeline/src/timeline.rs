use chrono::{Datelike, NaiveDate};
use image::{Rgba, RgbaImage};

/// Render the portion of a project date range that falls within `year`.
/// The returned image has a transparent background and a centered, softly
/// antialiased timeline near its vertical midpoint.
pub fn render(
    start: NaiveDate,
    end: NaiveDate,
    year: i32,
    width: u32,
    height: u32,
    dark: bool,
) -> RgbaImage {
    let mut image = RgbaImage::new(width, height);
    if width == 0 || height == 0 {
        return image;
    }

    let (base_rgb, active_rgb) = if dark {
        ([220, 220, 220], [244, 244, 244])
    } else {
        ([55, 55, 55], [32, 32, 32])
    };
    let y = (height as f32 - 1.0) * 0.5;
    let base_radius = 0.65_f32.min(height as f32 * 0.5);
    let active_radius = 1.0_f32.min(height as f32 * 0.5);

    if width == 1 {
        draw_capsule(
            &mut image,
            0.0,
            y,
            0.0,
            y,
            base_radius,
            Rgba([base_rgb[0], base_rgb[1], base_rgb[2], 72]),
        );
    } else {
        draw_capsule(
            &mut image,
            0.0,
            y,
            width as f32 - 1.0,
            y,
            base_radius,
            Rgba([base_rgb[0], base_rgb[1], base_rgb[2], 72]),
        );
    }

    let year_start = NaiveDate::from_ymd_opt(year, 1, 1).expect("valid calendar year");
    let year_end = NaiveDate::from_ymd_opt(year, 12, 31).expect("valid calendar year");
    let clipped_start = start.max(year_start);
    let clipped_end = end.min(year_end);
    if clipped_start > clipped_end {
        return image;
    }

    let days = if year_end.with_ordinal(366).is_some() {
        366.0
    } else {
        365.0
    };
    let x_for = |date: NaiveDate| {
        (date.ordinal0() as f32 / (days - 1.0)) * (width.saturating_sub(1) as f32)
    };
    let x1 = x_for(clipped_start);
    let x2 = x_for(clipped_end);
    draw_capsule(
        &mut image,
        x1,
        y,
        x2,
        y,
        active_radius,
        Rgba([active_rgb[0], active_rgb[1], active_rgb[2], 220]),
    );
    image
}

fn draw_capsule(
    image: &mut RgbaImage,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    radius: f32,
    color: Rgba<u8>,
) {
    let min_x = (x1.min(x2) - radius - 1.0).floor().max(0.0) as u32;
    let max_x = (x1.max(x2) + radius + 1.0)
        .ceil()
        .min(image.width().saturating_sub(1) as f32) as u32;
    let min_y = (y1.min(y2) - radius - 1.0).floor().max(0.0) as u32;
    let max_y = (y1.max(y2) + radius + 1.0)
        .ceil()
        .min(image.height().saturating_sub(1) as f32) as u32;
    let dx = x2 - x1;
    let dy = y2 - y1;
    let length_squared = dx * dx + dy * dy;

    for py in min_y..=max_y {
        for px in min_x..=max_x {
            let fx = px as f32;
            let fy = py as f32;
            let t = if length_squared == 0.0 {
                0.0
            } else {
                (((fx - x1) * dx + (fy - y1) * dy) / length_squared).clamp(0.0, 1.0)
            };
            let distance = ((fx - (x1 + t * dx)).powi(2) + (fy - (y1 + t * dy)).powi(2)).sqrt();
            let coverage = (radius + 0.5 - distance).clamp(0.0, 1.0);
            if coverage > 0.0 {
                let alpha = (color[3] as f32 * coverage).round() as u8;
                let pixel = image.get_pixel_mut(px, py);
                if alpha > pixel[3] {
                    *pixel = Rgba([color[0], color[1], color[2], alpha]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::render;
    use chrono::NaiveDate;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn maps_year_endpoints_and_rounds_line_ends() {
        let image = render(date(2024, 1, 1), date(2024, 12, 31), 2024, 101, 5, true);
        assert!(image.get_pixel(0, 2)[3] > 0);
        assert!(image.get_pixel(100, 2)[3] > 0);
        assert_eq!(image.get_pixel(50, 0)[3], 0);
    }

    #[test]
    fn maps_leap_day_within_leap_year() {
        let image = render(date(2024, 2, 29), date(2024, 2, 29), 2024, 366, 3, false);
        assert!(image.get_pixel(59, 1)[3] > 72);
        assert_eq!(image.get_pixel(62, 1)[3], 72);
    }

    #[test]
    fn clips_cross_year_ranges_and_omits_disjoint_ranges() {
        let clipped = render(date(2023, 12, 20), date(2024, 1, 5), 2024, 101, 3, false);
        assert!(clipped.get_pixel(0, 1)[3] > 72);
        assert!(clipped.get_pixel(1, 1)[3] > 72);
        assert_eq!(clipped.get_pixel(100, 1)[3], 72);

        let outside = render(date(2022, 1, 1), date(2022, 12, 31), 2024, 101, 3, false);
        assert_eq!(outside.get_pixel(50, 1)[3], 72);
    }
}
