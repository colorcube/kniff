//! High-quality resampling (Lanczos3, alpha-aware) via `fast_image_resize`.
//! Images are processed as 8-bit Gray/GrayA/RGB/RGBA; CMYK and Lab become RGB.

use craft_image_codecs::{ChannelLayout, Image, SampleType};
use fast_image_resize::images::Image as FrImage;
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};

use crate::ImageError;
use crate::params::ResizeMode;

/// Target size and whether the source must be cropped to the target aspect ratio.
pub(crate) fn target_size(w: u32, h: u32, mode: ResizeMode, allow_upscale: bool) -> (u32, u32, bool) {
    let scale_to = |s: f64| -> (u32, u32) {
        let s = if allow_upscale { s } else { s.min(1.0) };
        (((f64::from(w) * s).round() as u32).max(1), ((f64::from(h) * s).round() as u32).max(1))
    };
    match mode {
        ResizeMode::LongEdge { px } => {
            let long = w.max(h).max(1);
            let (a, b) = scale_to(f64::from(px) / f64::from(long));
            (a, b, false)
        }
        ResizeMode::Percent { percent } => {
            let (a, b) = scale_to(f64::from(percent) / 100.0);
            (a, b, false)
        }
        ResizeMode::Fit { width, height } => {
            let s = (f64::from(width) / f64::from(w.max(1))).min(f64::from(height) / f64::from(h.max(1)));
            let (a, b) = scale_to(s);
            (a, b, false)
        }
        ResizeMode::Cover { width, height } => {
            if !allow_upscale && (w < width || h < height) {
                // Too small to fill the box without enlarging: crop to the aspect ratio only.
                let s = (f64::from(w) / f64::from(width.max(1))).min(f64::from(h) / f64::from(height.max(1)));
                let cw = ((f64::from(width) * s).round() as u32).clamp(1, w.max(1));
                let ch = ((f64::from(height) * s).round() as u32).clamp(1, h.max(1));
                (cw, ch, true)
            } else {
                (width.max(1), height.max(1), true)
            }
        }
    }
}

pub(crate) fn resize(img: Image, mode: ResizeMode, allow_upscale: bool) -> Result<Image, ImageError> {
    let (w, h) = img.dimensions();
    let (nw, nh, crop) = target_size(w, h, mode, allow_upscale);
    if (nw, nh) == (w, h) && !crop {
        return Ok(img);
    }

    let (layout, pixel, keep_icc) = match img.layout() {
        ChannelLayout::Gray => (ChannelLayout::Gray, PixelType::U8, true),
        ChannelLayout::GrayA => (ChannelLayout::GrayA, PixelType::U8x2, true),
        ChannelLayout::Rgb => (ChannelLayout::Rgb, PixelType::U8x3, true),
        ChannelLayout::Rgba => (ChannelLayout::Rgba, PixelType::U8x4, true),
        // A CMYK/Lab profile does not describe the converted RGB pixels.
        ChannelLayout::Cmyk | ChannelLayout::Lab => (ChannelLayout::Rgb, PixelType::U8x3, false),
        ChannelLayout::CmykA | ChannelLayout::LabA => (ChannelLayout::Rgba, PixelType::U8x4, false),
    };
    let src8 = img.convert(layout, SampleType::U8);
    let src = FrImage::from_vec_u8(w, h, src8.into_data(), pixel).map_err(|e| ImageError::Resize(e.to_string()))?;
    let mut dst = FrImage::new(nw, nh, pixel);
    let mut opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    if crop {
        opts = opts.fit_into_destination(Some((0.5, 0.5)));
    }
    Resizer::new().resize(&src, &mut dst, &opts).map_err(|e| ImageError::Resize(e.to_string()))?;

    let out = Image::from_u8(nw, nh, layout, dst.into_vec())?;
    let mut meta = img.meta.clone();
    // The old resolution no longer describes the new pixel size.
    meta.dpi = None;
    Ok(out.with_icc(if keep_icc { img.icc.clone() } else { None }).with_meta(meta))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_edge_never_upscales() {
        assert_eq!(target_size(4000, 3000, ResizeMode::LongEdge { px: 1280 }, false), (1280, 960, false));
        assert_eq!(target_size(800, 600, ResizeMode::LongEdge { px: 1280 }, false), (800, 600, false));
        assert_eq!(target_size(800, 600, ResizeMode::LongEdge { px: 1600 }, true), (1600, 1200, false));
        assert_eq!(target_size(3000, 4000, ResizeMode::LongEdge { px: 1000 }, false), (750, 1000, false));
    }

    #[test]
    fn percent_and_fit() {
        assert_eq!(target_size(1000, 500, ResizeMode::Percent { percent: 50 }, false), (500, 250, false));
        assert_eq!(target_size(2000, 1000, ResizeMode::Fit { width: 800, height: 800 }, false), (800, 400, false));
    }

    #[test]
    fn cover() {
        assert_eq!(target_size(4000, 3000, ResizeMode::Cover { width: 1200, height: 630 }, false), (1200, 630, true));
        // Smaller than the box: crop to 1200:630 without enlarging.
        let (w, h, crop) = target_size(600, 600, ResizeMode::Cover { width: 1200, height: 630 }, false);
        assert!(crop && w == 600 && h == 315);
    }
}
