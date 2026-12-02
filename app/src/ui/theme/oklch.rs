//! Colors as lightness, chroma and hue in Oklch, Björn Ottosson's perceptual color space
//! (<https://bottosson.github.io/posts/oklab/>), so that a theme can make a color more vivid
//! without changing how light it looks or its hue (D-155).

use std::f64::consts::TAU;

/// A color as Oklch's lightness, from 0 for black to 1 for white, chroma, 0 for a grey, and hue,
/// an angle in radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Oklch {
    /// How light the color looks.
    pub lightness: f64,
    /// How colorful it is.
    pub chroma: f64,
    /// Its hue.
    pub hue: f64,
}

impl Oklch {
    /// The color `0xRRGGBB` of sRGB.
    pub fn from_rgb(rgb: u32) -> Self {
        let [red, green, blue] = [16, 8, 0].map(|shift| linear((rgb >> shift) & 0xff));
        let [long, medium, short] = [
            0.412_221_470_8 * red + 0.536_332_536_3 * green + 0.051_445_992_9 * blue,
            0.211_903_498_2 * red + 0.680_699_545_1 * green + 0.107_396_956_6 * blue,
            0.088_302_461_9 * red + 0.281_718_837_6 * green + 0.629_978_700_5 * blue,
        ]
        .map(f64::cbrt);
        let green_red = 1.977_998_495_1 * long - 2.428_592_205 * medium + 0.450_593_709_9 * short;
        let blue_yellow = 0.025_904_037_1 * long + 0.782_771_766_2 * medium - 0.808_675_766 * short;
        Self {
            lightness: 0.210_454_255_3 * long + 0.793_617_785 * medium - 0.004_072_046_8 * short,
            chroma: green_red.hypot(blue_yellow),
            hue: blue_yellow.atan2(green_red).rem_euclid(TAU),
        }
    }

    /// The color as `0xRRGGBB`, with as much of its chroma as sRGB can show at its lightness and
    /// hue, so that it keeps both. A grey that rounding puts a hair outside sRGB is drawn as the
    /// nearest color sRGB has.
    pub fn to_rgb(self) -> u32 {
        let shows = |chroma| {
            self.linear_rgb(chroma)
                .iter()
                .all(|channel| (0.0..=1.0).contains(channel))
        };
        let mut fits = 0.0;
        let mut misses = self.chroma;
        if shows(misses) {
            fits = misses;
        } else {
            for _ in 0..32 {
                let chroma = f64::midpoint(fits, misses);
                if shows(chroma) {
                    fits = chroma;
                } else {
                    misses = chroma;
                }
            }
        }
        let [red, green, blue] = self.linear_rgb(fits).map(encoded);
        u32::from_be_bytes([0, red, green, blue])
    }

    /// The color as `0xRRGGBB` at the lightness that gives it relative `luminance`, from 0 for
    /// black to 1 for white, as WCAG 2.2 defines it, so that text reads on it as on any color of
    /// that luminance; with as much of its chroma as sRGB can show there, as [`Oklch::to_rgb`].
    pub fn to_rgb_of_luminance(self, luminance: f64) -> u32 {
        let (mut darker, mut lighter) = (0.0, 1.0);
        for _ in 0..32 {
            let lightness = f64::midpoint(darker, lighter);
            if relative_luminance(Self { lightness, ..self }.to_rgb()) < luminance {
                darker = lightness;
            } else {
                lighter = lightness;
            }
        }
        Self {
            lightness: lighter,
            ..self
        }
        .to_rgb()
    }

    /// The color with `chroma` as linear sRGB, each channel from 0 to 1 if sRGB has it.
    fn linear_rgb(self, chroma: f64) -> [f64; 3] {
        let (green_red, blue_yellow) = (chroma * self.hue.cos(), chroma * self.hue.sin());
        let [long, medium, short] = [
            self.lightness + 0.396_337_777_4 * green_red + 0.215_803_757_3 * blue_yellow,
            self.lightness - 0.105_561_345_8 * green_red - 0.063_854_172_8 * blue_yellow,
            self.lightness - 0.089_484_177_5 * green_red - 1.291_485_548 * blue_yellow,
        ]
        .map(|value| value.powi(3));
        [
            4.076_741_662_1 * long - 3.307_711_591_3 * medium + 0.230_969_929_2 * short,
            -1.268_438_004_6 * long + 2.609_757_401_1 * medium - 0.341_319_396_5 * short,
            -0.004_196_086_3 * long - 0.703_418_614_7 * medium + 1.707_614_701 * short,
        ]
    }
}

/// The relative luminance of the color `0xRRGGBB`, from 0 for black to 1 for white (WCAG 2.2).
pub(super) fn relative_luminance(rgb: u32) -> f64 {
    let [red, green, blue] = [16, 8, 0].map(|shift| linear((rgb >> shift) & 0xff));
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

/// An sRGB channel from 0 to 255 as linear light from 0 to 1.
fn linear(channel: u32) -> f64 {
    let value = f64::from(channel) / 255.0;
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light from 0 to 1 as an sRGB channel from 0 to 255.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is clamped to 0..=255 and rounded first"
)]
fn encoded(light: f64) -> u8 {
    let light = light.clamp(0.0, 1.0);
    let value = if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    };
    (value * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() <= tolerance
    }

    // D-155: the published Oklab values of sRGB's primaries, white and black.
    #[test]
    fn colors_have_their_published_oklch_values() {
        let degrees = |hue: f64| hue.to_degrees();
        for (rgb, lightness, chroma, hue) in [
            (0xff_0000, 0.627_955, 0.257_683, 29.234),
            (0x00_ff00, 0.866_440, 0.294_827, 142.495),
            (0x00_00ff, 0.452_014, 0.313_214, 264.052),
        ] {
            let color = Oklch::from_rgb(rgb);
            assert!(
                close(color.lightness, lightness, 1e-4),
                "{rgb:06x} {color:?}"
            );
            assert!(close(color.chroma, chroma, 1e-4), "{rgb:06x} {color:?}");
            assert!(close(degrees(color.hue), hue, 0.05), "{rgb:06x} {color:?}");
        }
        let white = Oklch::from_rgb(0xff_ffff);
        assert!(
            close(white.lightness, 1.0, 1e-4) && white.chroma < 1e-4,
            "{white:?}"
        );
        let black = Oklch::from_rgb(0);
        assert!(
            black.lightness.abs() < 1e-9 && black.chroma < 1e-9,
            "{black:?}"
        );
    }

    // D-155
    #[test]
    fn every_srgb_color_comes_back_as_itself() {
        for red in (0..=255).step_by(15) {
            for green in (0..=255).step_by(15) {
                for blue in (0..=255).step_by(15) {
                    let rgb = (red << 16) | (green << 8) | blue;
                    assert_eq!(Oklch::from_rgb(rgb).to_rgb(), rgb, "{rgb:06x}");
                }
            }
        }
        for rgb in [0x01_0203, 0x0a_0b0c, 0xf3_8ba8, 0x1e_1e2e] {
            assert_eq!(Oklch::from_rgb(rgb).to_rgb(), rgb, "{rgb:06x}");
        }
    }

    // D-155
    #[test]
    fn chroma_beyond_srgb_is_cut_to_the_most_it_shows_keeping_lightness_and_hue() {
        let red = Oklch::from_rgb(0xff_0000);
        assert_eq!(
            Oklch { chroma: 1.0, ..red }.to_rgb(),
            0xff_0000,
            "pure red is as colorful as sRGB gets at its lightness and hue"
        );
        let dull = Oklch::from_rgb(0x80_6060);
        let vivid = Oklch::from_rgb(
            Oklch {
                chroma: 1.0,
                ..dull
            }
            .to_rgb(),
        );
        assert!(close(vivid.lightness, dull.lightness, 0.01), "{vivid:?}");
        assert!(close(vivid.hue, dull.hue, 0.02), "{vivid:?}");
        assert!(vivid.chroma > dull.chroma * 2.0, "{vivid:?} {dull:?}");
        let grey = Oklch {
            chroma: 0.0,
            ..dull
        };
        let rgb = grey.to_rgb();
        assert_eq!(rgb >> 16, rgb & 0xff, "{rgb:06x} is grey");
        assert_eq!((rgb >> 8) & 0xff, rgb & 0xff, "{rgb:06x} is grey");
    }

    // D-155
    #[test]
    fn relative_luminance_runs_from_black_to_white_as_wcag_weighs_the_channels() {
        assert!(relative_luminance(0).abs() < 1e-12);
        assert!(close(relative_luminance(0xff_ffff), 1.0, 1e-9));
        assert!(close(relative_luminance(0xff_0000), 0.2126, 1e-9));
        assert!(close(relative_luminance(0x00_ff00), 0.7152, 1e-9));
        assert!(close(relative_luminance(0x00_00ff), 0.0722, 1e-9));
        assert!(close(relative_luminance(0x80_8080), 0.215_861, 1e-6));
        assert!(close(relative_luminance(0x0a_0a0a), 0.003_035, 1e-6));
    }

    // D-155
    #[test]
    fn a_color_takes_the_lightness_of_a_luminance_keeping_its_hue() {
        let red = Oklch::from_rgb(0xff_0000);
        for luminance in [0.02, 0.1, 0.2126, 0.5, 0.9] {
            let rgb = red.to_rgb_of_luminance(luminance);
            assert!(
                close(relative_luminance(rgb), luminance, 0.004),
                "{luminance}: {rgb:06x}"
            );
            let color = Oklch::from_rgb(rgb);
            assert!(close(color.hue, red.hue, 0.05), "{luminance}: {rgb:06x}");
        }
        assert_eq!(red.to_rgb_of_luminance(0.2126), 0xff_0000);
        assert_eq!(red.to_rgb_of_luminance(0.0), 0);
        assert_eq!(red.to_rgb_of_luminance(1.0), 0xff_ffff);
    }
}
