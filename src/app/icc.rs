//! Display-side ICC colour management (Roadmap §9).
//!
//! The loader thread builds one 3D LUT per embedded RGB profile: a 33³ grid of
//! encoded input values transformed to sRGB-encoded output. The canvas samples
//! it in `image.wgsl` before the tint, so only the screen is converted. Saved
//! pixels and the copied bytes keep the original values and profile.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::Path;

use crate::image_loader::{ColorSpace, DecodedFormat};

/// Grid edges per axis. 32 intervals keep interpolation error below one 8-bit
/// step for ordinary matrix/TRC profiles.
pub(crate) const LUT_GRID: u32 = 33;

/// Identity cube used when an image has no usable profile. The shader flag
/// stays off for these images; the binding only has to be valid.
pub(crate) const IDENTITY_GRID: u32 = 2;

/// Profile LUTs cached per loader thread. A folder usually repeats one or two
/// profiles, so a small map covers the preload working set.
const CACHE_CAPACITY: usize = 8;

/// The 2×2×2 identity grid as RGBA8 (alpha unused).
pub(crate) fn identity_lut() -> Vec<u8> {
    let mut out = Vec::with_capacity((IDENTITY_GRID * IDENTITY_GRID * IDENTITY_GRID * 4) as usize);
    for b in 0..IDENTITY_GRID {
        for g in 0..IDENTITY_GRID {
            for r in 0..IDENTITY_GRID {
                out.extend_from_slice(&[(r * 255) as u8, (g * 255) as u8, (b * 255) as u8, 255]);
            }
        }
    }
    out
}

/// Parse an ICC block and build its LUT, or `None` when the profile is invalid
/// or has no RGB transform to sRGB.
pub(crate) fn build_lut(icc: &[u8]) -> Option<Vec<u8>> {
    let source = qcms::Profile::new_from_slice(icc, false)?;
    build_lut_from_profile(&source)
}

/// Build the LUT from an already-parsed profile. The whole 33³ RGB8 grid goes
/// through one transform, then alpha 255 is added per sample.
pub(crate) fn build_lut_from_profile(source: &qcms::Profile) -> Option<Vec<u8>> {
    let target = qcms::Profile::new_sRGB();
    let transform = qcms::Transform::new(
        source,
        &target,
        qcms::DataType::RGB8,
        qcms::Intent::Perceptual,
    )?;

    let grid = LUT_GRID as usize;
    let mut rgb = Vec::with_capacity(grid * grid * grid * 3);
    for b in 0..LUT_GRID {
        for g in 0..LUT_GRID {
            for r in 0..LUT_GRID {
                rgb.extend_from_slice(&[grid_value(r), grid_value(g), grid_value(b)]);
            }
        }
    }
    transform.apply(&mut rgb);

    let mut out = Vec::with_capacity(grid * grid * grid * 4);
    for sample in rgb.as_chunks::<3>().0 {
        out.extend_from_slice(&[sample[0], sample[1], sample[2], 255]);
    }
    Some(out)
}

/// Grid index (0..=32) to an 8-bit input value, with the endpoints exact.
fn grid_value(index: u32) -> u8 {
    let max = LUT_GRID - 1;
    ((index * 255 + max / 2) / max) as u8
}

/// Per-loader-thread LUT cache keyed by a hash of the raw ICC block.
#[derive(Default)]
pub(crate) struct IccCache {
    entries: HashMap<u64, Vec<u8>>,
}

impl IccCache {
    /// LUT for a decoded source file. Only 8-bit sRGB sources get one: BC
    /// textures have no decoded bytes, and linear/HDR sources never use this
    /// display-space path.
    pub(crate) fn lut_for_file(
        &mut self,
        path: &Path,
        format: DecodedFormat,
        color_space: ColorSpace,
    ) -> Option<Vec<u8>> {
        if format != DecodedFormat::Rgba8 || color_space != ColorSpace::Srgb {
            return None;
        }
        let icc = crate::app::image_info::read_blocks(path)?.icc?;
        if icc.is_empty() {
            return None;
        }
        match self.lut(&icc) {
            Some(lut) => Some(lut),
            None => {
                log::debug!(
                    "ICC: no usable RGB transform in {} ({} bytes)",
                    path.display(),
                    icc.len()
                );
                None
            }
        }
    }

    fn lut(&mut self, icc: &[u8]) -> Option<Vec<u8>> {
        let key = {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            icc.hash(&mut hasher);
            hasher.finish()
        };
        if let Some(lut) = self.entries.get(&key) {
            return Some(lut.clone());
        }
        let lut = build_lut(icc)?;
        if self.entries.len() >= CACHE_CAPACITY {
            self.entries.clear();
        }
        self.entries.insert(key, lut.clone());
        Some(lut)
    }
}

/// A gamma-1.0 RGB profile with sRGB primaries: encoded values are treated as
/// linear light, so mapping to sRGB output is a strong brightening. Test-only.
#[cfg(test)]
pub(crate) fn linear_gamma_profile() -> Box<qcms::Profile> {
    let white = qcms::CIE_xyY {
        x: 0.3127,
        y: 0.3290,
        Y: 1.0,
    };
    let primaries = qcms::CIE_xyYTRIPLE {
        red: qcms::CIE_xyY {
            x: 0.6400,
            y: 0.3300,
            Y: 1.0,
        },
        green: qcms::CIE_xyY {
            x: 0.3000,
            y: 0.6000,
            Y: 1.0,
        },
        blue: qcms::CIE_xyY {
            x: 0.1500,
            y: 0.0600,
            Y: 1.0,
        },
    };
    qcms::Profile::new_rgb_with_gamma_set(white, primaries, 1.0, 1.0, 1.0)
        .expect("gamma-1.0 RGB profile")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_grid(lut: &[u8], grid: u32, r: u32, g: u32, b: u32) -> [u8; 4] {
        let index = ((b * grid + g) * grid + r) as usize * 4;
        [lut[index], lut[index + 1], lut[index + 2], lut[index + 3]]
    }

    fn sample(lut: &[u8], r: u32, g: u32, b: u32) -> [u8; 4] {
        sample_grid(lut, LUT_GRID, r, g, b)
    }

    #[test]
    fn identity_lut_is_a_valid_2x2x2_cube() {
        let lut = identity_lut();
        assert_eq!(lut.len(), 2 * 2 * 2 * 4);
        let px = |r, g, b| sample_grid(&lut, IDENTITY_GRID, r, g, b);
        assert_eq!(px(0, 0, 0), [0, 0, 0, 255]);
        assert_eq!(px(1, 0, 0), [255, 0, 0, 255]);
        assert_eq!(px(0, 1, 0), [0, 255, 0, 255]);
        assert_eq!(px(0, 0, 1), [0, 0, 255, 255]);
        assert_eq!(px(1, 1, 1), [255, 255, 255, 255]);
    }

    #[test]
    fn srgb_profile_lut_is_near_identity() {
        let profile = qcms::Profile::new_sRGB();
        let lut = build_lut_from_profile(&profile).expect("sRGB LUT");
        assert_eq!(lut.len(), (LUT_GRID * LUT_GRID * LUT_GRID * 4) as usize);
        assert!(lut.as_chunks::<4>().0.iter().all(|px| px[3] == 255));

        for b in 0..LUT_GRID {
            for g in 0..LUT_GRID {
                for r in 0..LUT_GRID {
                    let got = sample(&lut, r, g, b);
                    let want = [grid_value(r), grid_value(g), grid_value(b)];
                    for ch in 0..3 {
                        assert!(
                            (got[ch] as i32 - want[ch] as i32).abs() <= 2,
                            "sRGB LUT at ({r},{g},{b}) channel {ch}: got {got:?}, want {want:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn linear_gamma_profile_brightens_mid_grey() {
        let profile = linear_gamma_profile();
        let lut = build_lut_from_profile(&profile).expect("linear-gamma LUT");
        // Index 16 maps to 128; linear light -> sRGB encode is ~188.
        let got = sample(&lut, 16, 16, 16);
        let input = grid_value(16) as i32;
        eprintln!("linear-gamma LUT mid-grey: {got:?} from {input}");
        assert!(
            got[0] as i32 >= input + 40,
            "mid-grey should brighten measurably, got {got:?} from {input}"
        );
        assert!(
            got[0] >= 180,
            "mid-grey should land near sRGB 188, got {got:?}"
        );
    }

    #[test]
    fn invalid_icc_block_builds_no_lut() {
        assert!(build_lut(&[0u8; 64]).is_none());
        assert!(build_lut(b"not a profile").is_none());
    }
}
