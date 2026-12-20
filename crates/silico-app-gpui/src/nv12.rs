//! The viewport's frame turned to NV12 full range for GPUI (docs/design/gpui-port.md, section
//! 3.3): its luma plane whole, its chroma plane half each way, each written by a draw that
//! reads the frame's own pixels. Kept apart from everything else the viewport does, so a
//! window that takes BGRA (the patch the design writes up) drops this pass and nothing more.
//!
//! The coefficients are BT.601's, full range, the inverse of the matrix GPUI's Metal renderer
//! draws a surface with (gpui-pre-apple 0.3.12, `shaders.metal`, `surface_fragment`), so a
//! colour comes back as it went, but for 8-bit rounding and the chroma's half resolution. The
//! frame's bytes are read as they're stored, sRGB-encoded, as video's are: GPUI's window
//! draws its surfaces' values as they are, into a target that isn't sRGB.

/// BT.601's luma weights for red, green, and blue.
pub const LUMA: [f32; 3] = [0.299, 0.587, 0.114];

/// How far Cb and Cr are scaled: B − Y over 1.772, R − Y over 1.402, each about 0.5.
pub const CB_SCALE: f32 = 1.772;
pub const CR_SCALE: f32 = 1.402;

/// The frame's format, as re_renderer composites into it: sRGB-encoded bytes, which the pass
/// reads through a view of [`READ_FORMAT`], so it gets them as stored.
pub const FRAME_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// The view the pass reads the frame through.
pub const READ_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The luma plane's format, and the chroma plane's.
pub const LUMA_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
pub const CHROMA_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;

const SHADER: &str = r"
@group(0) @binding(0) var frame: texture_2d<f32>;

// One triangle over the whole target.
@vertex
fn whole(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

const LUMA = vec3<f32>(0.299, 0.587, 0.114);

fn pixel(p: vec2<i32>) -> vec3<f32> {
    let last = vec2<i32>(textureDimensions(frame)) - vec2<i32>(1, 1);
    return textureLoad(frame, clamp(p, vec2<i32>(0, 0), last), 0).rgb;
}

@fragment
fn luma(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let y = dot(pixel(vec2<i32>(at.xy)), LUMA);
    return vec4<f32>(y, 0.0, 0.0, 1.0);
}

// The four pixels a chroma sample covers, averaged, then Cb and Cr of the average (each is
// linear in the colour, so this is the average of the four's).
@fragment
fn chroma(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(at.xy) * 2;
    let c = (pixel(p) + pixel(p + vec2<i32>(1, 0)) + pixel(p + vec2<i32>(0, 1))
        + pixel(p + vec2<i32>(1, 1))) * 0.25;
    let y = dot(c, LUMA);
    return vec4<f32>((c.b - y) / 1.772 + 0.5, (c.r - y) / 1.402 + 0.5, 0.0, 1.0);
}
";

/// The pass: two pipelines, one for each plane, and how they read the frame.
pub struct Nv12Pass {
    layout: wgpu::BindGroupLayout,
    luma: wgpu::RenderPipeline,
    chroma: wgpu::RenderPipeline,
}

impl Nv12Pass {
    /// The pass's pipelines on `device`.
    pub fn new(device: &wgpu::Device) -> Nv12Pass {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("nv12"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("nv12 frame"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("nv12"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry: &str, format: wgpu::TextureFormat| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("whole"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        Nv12Pass {
            luma: pipeline("luma", LUMA_FORMAT),
            chroma: pipeline("chroma", CHROMA_FORMAT),
            layout,
        }
    }

    /// The frame `frame` (a view of [`READ_FORMAT`]) written into `luma` (its size) and
    /// `chroma` (half its size each way), in `encoder`.
    pub fn encode(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        frame: &wgpu::TextureView,
        luma: &wgpu::TextureView,
        chroma: &wgpu::TextureView,
    ) {
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("nv12 frame"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(frame),
            }],
        });
        for (pipeline, target) in [(&self.luma, luma), (&self.chroma, chroma)] {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("nv12"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

/// Y, Cb, and Cr of an sRGB-encoded colour, each from 0 to 1, as the pass writes them.
pub fn ycbcr(rgb: [f32; 3]) -> [f32; 3] {
    let y = LUMA[0] * rgb[0] + LUMA[1] * rgb[1] + LUMA[2] * rgb[2];
    [
        y,
        (rgb[2] - y) / CB_SCALE + 0.5,
        (rgb[0] - y) / CR_SCALE + 0.5,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GPUI's own matrix, as its Metal shader has it (gpui-pre-apple 0.3.12, shaders.metal,
    /// `surface_fragment`'s `ycbcrToRGBTransform`, columns written out as rows of the
    /// product): the independent side of the round trip.
    fn gpui_rgb(ycbcr: [f32; 3]) -> [f32; 3] {
        let [y, cb, cr] = ycbcr;
        [
            y + 1.4020 * cr - 0.7010,
            y - 0.3441 * cb - 0.7141 * cr + 0.5291,
            y + 1.7720 * cb - 0.8860,
        ]
    }

    #[test]
    fn a_colour_comes_back_from_gpuis_matrix_as_it_went() {
        // The prototype's body, its selection tint, an edge's black, white, and the axes.
        for rgb in [
            [0xb9, 0xc0, 0xca],
            [0x2f, 0x7b, 0xff],
            [0x10, 0x10, 0x10],
            [0xff, 0xff, 0xff],
            [0xff, 0x69, 0x81],
            [0x00, 0xb2, 0x66],
            [0x7a, 0x95, 0xff],
        ] {
            let colour = rgb.map(|c: u8| f32::from(c) / 255.0);
            let back = gpui_rgb(ycbcr(colour));
            for (went, came) in colour.iter().zip(back) {
                // GPUI's matrix is to four places: within a thousandth, a quarter of a step
                // of 8 bits.
                assert!(
                    (went - came).abs() < 1e-3,
                    "{rgb:?}: {colour:?} came back {back:?}"
                );
            }
        }
    }

    #[test]
    fn grey_has_no_chroma() {
        for v in [0.0, 0.25, 0.5, 1.0] {
            let [y, cb, cr] = ycbcr([v, v, v]);
            assert!((y - v).abs() < 1e-6);
            assert!((cb - 0.5).abs() < 1e-6 && (cr - 0.5).abs() < 1e-6);
        }
    }
}
