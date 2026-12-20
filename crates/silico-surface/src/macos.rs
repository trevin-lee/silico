//! The NV12 frame on macOS: CoreVideo's pixel buffer, its IOSurface, and a Metal texture on
//! each of its planes, imported into wgpu.

use std::ptr::NonNull;

use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained, CFString, CFType};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetIOSurface,
    kCVPixelBufferIOSurfacePropertiesKey, kCVPixelBufferMetalCompatibilityKey,
    kCVPixelFormatType_420YpCbCr8BiPlanarFullRange, kCVReturnSuccess,
};
use objc2_metal::{
    MTLDevice, MTLPixelFormat, MTLStorageMode, MTLTextureDescriptor, MTLTextureType,
    MTLTextureUsage,
};
use wgpu::hal;

use crate::{Format, SurfaceError, check_size, chroma_size};

/// One shared frame: the pixel buffer GPUI draws, and its two planes as wgpu textures on the
/// device it was made on, each a render target the conversion pass writes and nothing else.
pub struct Nv12Frame {
    size: [u32; 2],
    pixel_buffer: CFRetained<CVPixelBuffer>,
    luma: wgpu::Texture,
    chroma: wgpu::Texture,
}

impl std::fmt::Debug for Nv12Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Nv12Frame")
            .field("size", &self.size)
            .finish()
    }
}

impl Nv12Frame {
    /// A frame of `size` pixels ([`check_size`]) on `device`, which must be on Metal: an
    /// IOSurface-backed NV12 full-range pixel buffer, and its planes as textures on it.
    pub fn new(device: &wgpu::Device, size: [u32; 2]) -> Result<Nv12Frame, SurfaceError> {
        let _span = tracing::debug_span!("nv12_frame", width = size[0], height = size[1]).entered();
        check_size(size)?;
        let pixel_buffer = pixel_buffer(size)?;
        let surface =
            CVPixelBufferGetIOSurface(Some(&pixel_buffer)).ok_or(SurfaceError::NoIoSurface)?;
        // SAFETY: the device is only read here, to make two textures on it; nothing it holds
        // is changed.
        let hal_device =
            unsafe { device.as_hal::<hal::api::Metal>() }.ok_or(SurfaceError::NotMetal)?;
        let raw_device = hal_device.raw_device();
        let plane = |index: usize, format: Format, [width, height]: [u32; 2]| {
            let (metal_format, wgpu_format) = match format {
                Format::R8Unorm => (MTLPixelFormat::R8Unorm, wgpu::TextureFormat::R8Unorm),
                Format::Rg8Unorm => (MTLPixelFormat::RG8Unorm, wgpu::TextureFormat::Rg8Unorm),
            };
            // SAFETY: a plain class method, its sizes checked above (each from 1 to the most).
            let descriptor = unsafe {
                MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                    metal_format,
                    width as usize,
                    height as usize,
                    false,
                )
            };
            descriptor.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
            // An IOSurface's textures are shared between the CPU and the GPU's views of it.
            descriptor.setStorageMode(MTLStorageMode::Shared);
            let raw = raw_device
                .newTextureWithDescriptor_iosurface_plane(&descriptor, &surface, index)
                .ok_or(SurfaceError::PlaneTexture { plane: index })?;
            // SAFETY: `raw` is a 2D texture of one layer and one level, of `width` × `height`
            // pixels in `wgpu_format`, made on this device just now, and handed over whole.
            let hal_texture = unsafe {
                hal::metal::Device::texture_from_raw(
                    raw,
                    wgpu_format,
                    MTLTextureType::Type2D,
                    1,
                    1,
                    hal::CopyExtent {
                        width,
                        height,
                        depth: 1,
                    },
                    None,
                )
            };
            // SAFETY: the descriptor says what `hal_texture` is (its size, format, one level,
            // one sample, 2D) and what Metal made it for (a render target, read by shaders);
            // its contents are new, so it's taken as uninitialized.
            let texture = unsafe {
                device.create_texture_from_hal::<hal::api::Metal>(
                    hal_texture,
                    &wgpu::TextureDescriptor {
                        label: Some(if index == 0 {
                            "viewport luma"
                        } else {
                            "viewport chroma"
                        }),
                        size: wgpu::Extent3d {
                            width,
                            height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu_format,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                            | wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    },
                    wgpu::TextureUses::UNINITIALIZED,
                )
            };
            Ok(texture)
        };
        let luma = plane(0, crate::LUMA_FORMAT, size)?;
        let chroma = plane(1, crate::CHROMA_FORMAT, chroma_size(size))?;
        Ok(Nv12Frame {
            size,
            pixel_buffer,
            luma,
            chroma,
        })
    }

    /// Its size in pixels.
    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    /// The luma plane, [`crate::LUMA_FORMAT`], the frame's size.
    pub fn luma(&self) -> &wgpu::Texture {
        &self.luma
    }

    /// The chroma plane, [`crate::CHROMA_FORMAT`], half the frame's size each way.
    pub fn chroma(&self) -> &wgpu::Texture {
        &self.chroma
    }

    /// The pixel buffer, for GPUI's `Window::paint_surface`: another hold on it.
    pub fn pixel_buffer(&self) -> CFRetained<CVPixelBuffer> {
        self.pixel_buffer.clone()
    }

    /// Whether anything but this frame holds its pixel buffer: GPUI's scene, which holds
    /// each surface it was given until it draws the next, and its Metal renderer, whose
    /// CoreVideo textures hold it until the command buffer that sampled them completes. A
    /// frame held so may be being read, and mustn't be written.
    pub fn held_elsewhere(&self) -> bool {
        let count: &CFType = &self.pixel_buffer;
        count.retain_count() != 1
    }
}

/// An IOSurface-backed, Metal-compatible pixel buffer of `size`, NV12 full range.
fn pixel_buffer(size: [u32; 2]) -> Result<CFRetained<CVPixelBuffer>, SurfaceError> {
    let surface_properties = CFDictionary::<CFString, CFType>::empty();
    // SAFETY: CoreVideo's constant keys, set once when it loads and never changed.
    let keys: [&CFString; 2] = unsafe {
        [
            kCVPixelBufferIOSurfacePropertiesKey,
            kCVPixelBufferMetalCompatibilityKey,
        ]
    };
    let values: [&CFType; 2] = [&surface_properties, CFBoolean::new(true)];
    let attributes = CFDictionary::<CFString, CFType>::from_slices(&keys, &values);
    let mut out: *mut CVPixelBuffer = std::ptr::null_mut();
    // SAFETY: `out` is a writable pointer CoreVideo writes a +1 pixel buffer to on success;
    // the attributes are a dictionary of CFString keys, as it takes.
    let status = unsafe {
        CVPixelBufferCreate(
            None,
            size[0] as usize,
            size[1] as usize,
            kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
            Some(attributes.as_opaque()),
            NonNull::from(&mut out),
        )
    };
    if status != kCVReturnSuccess {
        return Err(SurfaceError::PixelBuffer { status });
    }
    let out = NonNull::new(out).ok_or(SurfaceError::PixelBuffer { status })?;
    // SAFETY: a successful create hands over a +1 reference to a non-null pixel buffer.
    Ok(unsafe { CFRetained::from_raw(out) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_video::{
        CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane,
        CVPixelBufferGetHeightOfPlane, CVPixelBufferGetPixelFormatType,
        CVPixelBufferGetWidthOfPlane, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
        CVPixelBufferUnlockBaseAddress,
    };

    fn metal_device() -> (wgpu::Device, wgpu::Queue) {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::METAL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
                .unwrap();
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap()
    }

    /// Each plane cleared to its own value through wgpu, then read from the IOSurface by
    /// CoreVideo: the same bytes, so the planes the viewport writes are the pixel buffer GPUI
    /// draws. 51, 102, and 204 are 0.2, 0.4, and 0.8 of 255 exactly.
    #[test]
    fn what_wgpu_writes_to_the_planes_is_in_the_pixel_buffer() {
        let (device, queue) = metal_device();
        let size = [6, 4];
        let frame = Nv12Frame::new(&device, size).unwrap();
        assert_eq!(frame.size(), size);
        let buffer = frame.pixel_buffer();
        assert_eq!(
            CVPixelBufferGetPixelFormatType(&buffer),
            kCVPixelFormatType_420YpCbCr8BiPlanarFullRange
        );
        assert!(frame.held_elsewhere(), "the test's own hold counts");
        drop(buffer);
        assert!(!frame.held_elsewhere());

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        for (texture, colour) in [
            (
                frame.luma(),
                wgpu::Color {
                    r: 0.2,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
            ),
            (
                frame.chroma(),
                wgpu::Color {
                    r: 0.4,
                    g: 0.8,
                    b: 0.0,
                    a: 1.0,
                },
            ),
        ] {
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(colour),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
        }
        let index = queue.submit([encoder.finish()]);
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(index),
                timeout: None,
            })
            .unwrap();

        let buffer = frame.pixel_buffer();
        // SAFETY: the buffer is locked for reading while its planes are read, each within
        // its height times its row's bytes.
        let planes = unsafe {
            assert_eq!(
                CVPixelBufferLockBaseAddress(&buffer, CVPixelBufferLockFlags::ReadOnly),
                kCVReturnSuccess
            );
            let read = |plane: usize, per_pixel: usize| {
                let width = CVPixelBufferGetWidthOfPlane(&buffer, plane);
                let height = CVPixelBufferGetHeightOfPlane(&buffer, plane);
                let row = CVPixelBufferGetBytesPerRowOfPlane(&buffer, plane);
                let base = CVPixelBufferGetBaseAddressOfPlane(&buffer, plane).cast::<u8>();
                let mut bytes = Vec::new();
                for y in 0..height {
                    let line = std::slice::from_raw_parts(base.add(y * row), width * per_pixel);
                    bytes.extend_from_slice(line);
                }
                (width, height, bytes)
            };
            let planes = [read(0, 1), read(1, 2)];
            CVPixelBufferUnlockBaseAddress(&buffer, CVPixelBufferLockFlags::ReadOnly);
            planes
        };
        let [(lw, lh, luma), (cw, ch, chroma)] = planes;
        assert_eq!((lw, lh), (6, 4));
        assert_eq!((cw, ch), (3, 2));
        assert!(luma.iter().all(|&b| b == 51), "{luma:?}");
        assert!(chroma.chunks(2).all(|p| p == [102, 204]), "{chroma:?}");
    }

    #[test]
    fn an_odd_side_is_refused_before_anything_is_made() {
        let (device, _queue) = metal_device();
        assert_eq!(
            Nv12Frame::new(&device, [5, 4]).unwrap_err(),
            SurfaceError::Size {
                width: 5,
                height: 4
            }
        );
    }
}
