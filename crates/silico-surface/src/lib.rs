//! The viewport's frames, shared with the GPUI window on macOS (docs/design/gpui-port.md,
//! section 3): each an IOSurface-backed `CVPixelBuffer` in NV12, full range (4:2:0, its luma
//! plane whole and its chroma plane half each way), whose two planes are wgpu textures on the
//! viewport's own device. The viewport writes them through wgpu; GPUI draws the pixel buffer
//! with `Window::paint_surface`, which on its Metal renderer takes NV12 full range and nothing
//! else (a pixel buffer of any other format fails the whole window's frame). So this crate
//! makes pixel buffers of that one format and no other.
//!
//! An FFI crate: `unsafe` is permitted here and nowhere else (ARCHITECTURE.md, invariant 8),
//! for CoreVideo's, IOSurface's, and Metal's calls and wgpu-hal's import of a Metal texture.
//! Elsewhere than macOS it's empty.

// FFI crate: `unsafe` is permitted here and nowhere else (see ARCHITECTURE.md).
#![allow(unsafe_code)]

use std::fmt;

/// The largest side a frame may have, in pixels: Metal's largest 2D texture on every Mac
/// GPU Silico runs on (Apple's feature set tables, `MTLGPUFamilyApple7` and later).
pub const MAX_SIDE: u32 = 16_384;

/// The luma plane's format: one byte, Y, full range.
pub const LUMA_FORMAT: Format = Format::R8Unorm;

/// The chroma plane's format: two bytes, Cb then Cr, full range, a half pixel's each way.
pub const CHROMA_FORMAT: Format = Format::Rg8Unorm;

/// The two formats a frame's planes are, by name, so the conversion pass (which writes them)
/// needn't depend on this crate's platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    R8Unorm,
    Rg8Unorm,
}

/// Why a frame couldn't be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SurfaceError {
    /// A side zero, odd (4:2:0's chroma is a half pixel each way), or past [`MAX_SIDE`].
    Size { width: u32, height: u32 },
    /// The device isn't on Metal: no IOSurface can be its texture.
    NotMetal,
    /// CoreVideo refused the pixel buffer, with its status.
    PixelBuffer { status: i32 },
    /// The pixel buffer has no IOSurface behind it.
    NoIoSurface,
    /// Metal refused a plane's texture on the IOSurface.
    PlaneTexture { plane: usize },
}

impl fmt::Display for SurfaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SurfaceError::Size { width, height } => write!(
                f,
                "a viewport frame of {width} × {height} pixels can't be shared: each side must be even, from 2 to {MAX_SIDE}"
            ),
            SurfaceError::NotMetal => {
                write!(
                    f,
                    "the viewport's device isn't on Metal, so it can't share an IOSurface"
                )
            }
            SurfaceError::PixelBuffer { status } => {
                write!(
                    f,
                    "CoreVideo refused the viewport's pixel buffer (status {status})"
                )
            }
            SurfaceError::NoIoSurface => {
                write!(f, "the viewport's pixel buffer has no IOSurface behind it")
            }
            SurfaceError::PlaneTexture { plane } => write!(
                f,
                "Metal refused a texture on plane {plane} of the viewport's IOSurface"
            ),
        }
    }
}

impl std::error::Error for SurfaceError {}

/// Whether a frame of `size` pixels may be made: each side even, from 2 to [`MAX_SIDE`].
pub fn check_size(size: [u32; 2]) -> Result<(), SurfaceError> {
    let [width, height] = size;
    let fits = |side: u32| (2..=MAX_SIDE).contains(&side) && side.is_multiple_of(2);
    if fits(width) && fits(height) {
        Ok(())
    } else {
        Err(SurfaceError::Size { width, height })
    }
}

/// The chroma plane's size for a frame of `size`: half each way.
pub fn chroma_size(size: [u32; 2]) -> [u32; 2] {
    [size[0] / 2, size[1] / 2]
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::Nv12Frame;
/// The pixel buffer type GPUI's `Window::paint_surface` takes.
#[cfg(target_os = "macos")]
pub use objc2_core_foundation::CFRetained;
#[cfg(target_os = "macos")]
pub use objc2_core_video::CVPixelBuffer;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_takes_even_sides_from_two_to_the_most() {
        assert_eq!(check_size([2, 2]), Ok(()));
        assert_eq!(check_size([MAX_SIDE, MAX_SIDE]), Ok(()));
        assert_eq!(check_size([1920, 1080]), Ok(()));
        for bad in [
            [0, 2],
            [2, 0],
            [3, 2],
            [2, 3],
            [MAX_SIDE + 2, 2],
            [2, MAX_SIDE + 2],
            [u32::MAX, 2],
        ] {
            assert_eq!(
                check_size(bad),
                Err(SurfaceError::Size {
                    width: bad[0],
                    height: bad[1]
                }),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn chroma_is_half_each_way() {
        assert_eq!(chroma_size([1920, 1080]), [960, 540]);
        assert_eq!(chroma_size([2, 2]), [1, 1]);
    }
}
