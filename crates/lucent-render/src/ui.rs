//! The dock UI drawn over the glass (`ui.wgsl`): one instanced draw of rounded rectangles in submission order.
//! App icons live in one texture array (64 px layers with a full mip chain, premultiplied RGBA8, filled by the
//! app's icon cache); the Start button picture in one 2D texture. The UI is rebuilt from scratch by the app each
//! frame it draws; nothing here keeps per-item state.

/// Edge of one icon layer (px). Icons are resampled to this size and mipmapped on the CPU.
pub const ICON_SIZE: u32 = 64;
/// Mip levels of an icon layer: 64 .. 1.
pub const ICON_MIPS: u32 = 7;
/// Layers in the icon array (the dock's icon cache never holds more): app icons plus the widgets' Lucide glyphs.
pub const ICON_LAYERS: u32 = 128;
/// Widget pictures (album art, the image frame): square layers with a full mip chain.
pub const PICTURE_SIZE: u32 = 256;
pub const PICTURE_MIPS: u32 = 9;
pub const PICTURE_LAYERS: u32 = 4;
/// No clipping.
pub const NO_CLIP: [f32; 4] = [-1.0e6, -1.0e6, 1.0e6, 1.0e6];

pub type Rgba = [f32; 4];

/// One rounded rectangle, px in the target. Colours are straight (not premultiplied) sRGB values with alpha.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Quad {
    pub rect: [f32; 4],
    /// Corner radius, border width, softness (shadow blur; 0 = crisp), opacity.
    pub shape: [f32; 4],
    /// Gradient direction (0 down, 1 right, 2 down-right) and the three stop positions.
    pub stops: [f32; 4],
    pub fill: [Rgba; 3],
    pub edge: [Rgba; 3],
    /// Texture kind (0 none, 1 icon layer, 2 media, 3 picture layer), layer, inset px, 1 = mask / 2 = frosted / 3 = arc (`uv` = from, to, stroke).
    pub tex: [f32; 4],
    pub uv: [f32; 4],
    /// Clip rect `[left, top, right, bottom]` px in the target (scrolling lists).
    pub clip: [f32; 4],
}

impl Quad {
    /// A crisp, flat-filled rectangle.
    pub fn new(x: f32, y: f32, w: f32, h: f32, fill: Rgba) -> Quad {
        Quad {
            rect: [x, y, w, h],
            shape: [0.0, 0.0, 0.0, 1.0],
            stops: [0.0, 0.0, 0.5, 1.0],
            fill: [fill; 3],
            edge: [[0.0; 4]; 3],
            tex: [0.0; 4],
            uv: [0.0, 0.0, 1.0, 1.0],
            clip: NO_CLIP,
        }
    }
    pub fn radius(mut self, r: f32) -> Quad {
        self.shape[0] = r;
        self
    }
    pub fn border(mut self, width: f32, color: Rgba) -> Quad {
        self.shape[1] = width;
        self.edge = [color; 3];
        self
    }
    /// Border with a 3-stop gradient along the fill's direction and stops.
    pub fn border_ramp(mut self, width: f32, colors: [Rgba; 3]) -> Quad {
        self.shape[1] = width;
        self.edge = colors;
        self
    }
    /// Gaussian-like soft edge of `blur` px (drop shadows).
    pub fn soft(mut self, blur: f32) -> Quad {
        self.shape[2] = blur;
        self
    }
    pub fn opacity(mut self, a: f32) -> Quad {
        self.shape[3] = a;
        self
    }
    /// 3-stop gradient: `dir` 0 down, 1 right, 2 down-right; `at` = the stop positions (0..1).
    pub fn ramp(mut self, dir: f32, at: [f32; 3], colors: [Rgba; 3]) -> Quad {
        self.stops = [dir, at[0], at[1], at[2]];
        self.fill = colors;
        self
    }
    /// The icon in array `layer`, drawn over the fill.
    pub fn icon(mut self, layer: u32) -> Quad {
        self.tex = [1.0, layer as f32, 0.0, 0.0];
        self
    }
    /// The icon layer as a mask: its coverage painted in the quad's fill colour (monochrome Lucide icons).
    pub fn mask(mut self, layer: u32) -> Quad {
        self.tex = [1.0, layer as f32, 0.0, 1.0];
        self
    }
    /// The media texture over the rect inset by `inset` px, `uv` = the part of the picture shown.
    pub fn media(mut self, inset: f32, uv: [f32; 4]) -> Quad {
        self.tex = [2.0, 0.0, inset, 0.0];
        self.uv = uv;
        self
    }
    /// Picture `layer` (album art, image frame) over the rect, `uv` = the part shown.
    pub fn picture(mut self, layer: u32, uv: [f32; 4]) -> Quad {
        self.tex = [3.0, layer as f32, 0.0, 0.0];
        self.uv = uv;
        self
    }
    /// Frosted glass: the fill over the live desktop behind it, blurred and saturated (`GlassDraw::frost`); with no
    /// live desktop, the fill made opaque.
    pub fn frost(mut self) -> Quad {
        self.tex = [0.0, 0.0, 0.0, 2.0];
        self
    }
    /// A round-capped arc in the (square) rect, clockwise from the top: `from`..`to` in turns, `stroke` = its width
    /// as a share of the diameter. 0..1 is the whole ring.
    pub fn arc(mut self, from: f32, to: f32, stroke: f32) -> Quad {
        self.tex = [0.0, 0.0, 0.0, 3.0];
        self.uv = [from, to, stroke, 0.0];
        self
    }
    /// Blur a picture quad: sample lod mip levels down.
    pub fn blurred(mut self, lod: f32) -> Quad {
        self.tex[0] = 3.0 + lod.max(0.0);
        self
    }
    pub fn clipped(mut self, clip: [f32; 4]) -> Quad {
        self.clip = clip;
        self
    }
    /// Scale about the rect's centre (pressed buttons, magnified icons).
    pub fn scaled(mut self, k: f32) -> Quad {
        let [x, y, w, h] = self.rect;
        self.rect = [x + w * (1.0 - k) / 2.0, y + h * (1.0 - k) / 2.0, w * k, h * k];
        self.shape[0] *= k;
        self
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    size: [f32; 2],
    /// 1 = frosted quads see the desktop.
    frost_on: f32,
    _pad: f32,
    /// Target px -> source px offset, source size.
    frost: [f32; 4],
}

/// Only immutable pipeline resources are shared. Each window keeps its own textures and buffers.
#[derive(Clone)]
pub(crate) struct Shared {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pub glyphs: glyphon::Cache,
}

pub(crate) struct UiPipeline {
    pub shared: Shared,
    globals: wgpu::Buffer,
    instances: wgpu::Buffer,
    capacity: usize,
    icons: wgpu::Texture,
    icons_view: wgpu::TextureView,
    media: wgpu::Texture,
    media_view: wgpu::TextureView,
    pictures: wgpu::Texture,
    pictures_view: wgpu::TextureView,
    /// The deep blur behind frosted quads (None: the media texture stands in, unread).
    frost_view: Option<wgpu::TextureView>,
    group: wgpu::BindGroup,
    count: u32,
}

fn tex2d(device: &wgpu::Device, w: u32, h: u32, layers: u32, mips: u32, label: &str) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: layers },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// The next mip level of premultiplied RGBA8 rows, sized as wgpu sizes it (half rounded down, at least 1): each texel
/// the mean of its 2x2 block (a 1-px side counted twice, an odd last row / column dropped).
fn half(w: u32, h: u32, px: &[u8]) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let at = |x: u32, y: u32, c: usize| px[((y.min(h - 1) * w + x.min(w - 1)) * 4) as usize + c] as u32;
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    for y in 0..nh {
        for x in 0..nw {
            for c in 0..4 {
                out.push(((at(2 * x, 2 * y, c) + at(2 * x + 1, 2 * y, c) + at(2 * x, 2 * y + 1, c) + at(2 * x + 1, 2 * y + 1, c) + 2) / 4) as u8);
            }
        }
    }
    (nw, nh, out)
}

impl Shared {
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("ui.wgsl"), source: wgpu::ShaderSource::Wgsl(include_str!("ui.wgsl").into()) });
        let tex_entry = |binding, view_dimension| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension, multisampled: false },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                tex_entry(1, wgpu::TextureViewDimension::D2Array),
                tex_entry(2, wgpu::TextureViewDimension::D2),
                tex_entry(4, wgpu::TextureViewDimension::D2Array),
                tex_entry(5, wgpu::TextureViewDimension::D2),
                wgpu::BindGroupLayoutEntry { binding: 3, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("ui"), bind_group_layouts: &[Some(&layout)], ..Default::default() });
        let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x4, 10 => Float32x4, 11 => Float32x4];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_ui"),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Quad>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &attributes })],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_ui"),
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ui trilinear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        Self { pipeline, layout, sampler, glyphs: glyphon::Cache::new(device) }
    }
}

impl UiPipeline {
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue, shared: Shared) -> UiPipeline {
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let capacity = 64;
        let instances = Self::instance_buffer(device, capacity);
        let icons = tex2d(device, ICON_SIZE, ICON_SIZE, ICON_LAYERS, ICON_MIPS, "dock icons");
        let icons_view = icons.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let media = tex2d(device, 1, 1, 1, 1, "start media");
        queue.write_texture(media.as_image_copy(), &[0; 4], wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4), rows_per_image: None }, wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 });
        let media_view = media.create_view(&wgpu::TextureViewDescriptor::default());
        let pictures = tex2d(device, PICTURE_SIZE, PICTURE_SIZE, PICTURE_LAYERS, PICTURE_MIPS, "widget pictures");
        let pictures_view = pictures.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let group = Self::bind_group(device, &shared.layout, &globals, [&icons_view, &media_view, &pictures_view, &media_view], &shared.sampler);
        UiPipeline { shared, globals, instances, capacity, icons, icons_view, media, media_view, pictures, pictures_view, frost_view: None, group, count: 0 }
    }

    fn instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui quads"),
            size: (capacity * std::mem::size_of::<Quad>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// `views`: icons, media, pictures, frost.
    fn bind_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, globals: &wgpu::Buffer, views: [&wgpu::TextureView; 4], sampler: &wgpu::Sampler) -> wgpu::BindGroup {
        let [icons, media, pictures, frost] = views;
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(icons) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(media) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(sampler) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(pictures) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(frost) },
            ],
        })
    }

    /// One icon layer: `mips[k]` = premultiplied RGBA8 rows of `ICON_SIZE >> k` px.
    pub(crate) fn set_icon(&self, queue: &wgpu::Queue, layer: u32, mips: &[Vec<u8>]) {
        for (level, pixels) in mips.iter().enumerate().take(ICON_MIPS as usize) {
            let edge = (ICON_SIZE >> level).max(1);
            if pixels.len() != (edge * edge * 4) as usize || layer >= ICON_LAYERS {
                return;
            }
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &self.icons, mip_level: level as u32, origin: wgpu::Origin3d { x: 0, y: 0, z: layer }, aspect: wgpu::TextureAspect::All },
                pixels,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(edge * 4), rows_per_image: Some(edge) },
                wgpu::Extent3d { width: edge, height: edge, depth_or_array_layers: 1 },
            );
        }
    }

    /// One picture layer: `mips[k]` = premultiplied RGBA8 rows of `PICTURE_SIZE >> k` px.
    pub(crate) fn set_picture(&self, queue: &wgpu::Queue, layer: u32, mips: &[Vec<u8>]) {
        for (level, pixels) in mips.iter().enumerate().take(PICTURE_MIPS as usize) {
            let edge = (PICTURE_SIZE >> level).max(1);
            if pixels.len() != (edge * edge * 4) as usize || layer >= PICTURE_LAYERS {
                return;
            }
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &self.pictures, mip_level: level as u32, origin: wgpu::Origin3d { x: 0, y: 0, z: layer }, aspect: wgpu::TextureAspect::All },
                pixels,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(edge * 4), rows_per_image: Some(edge) },
                wgpu::Extent3d { width: edge, height: edge, depth_or_array_layers: 1 },
            );
        }
    }

    /// The Start button picture (premultiplied RGBA8, `w * h * 4`); reallocated only when its size changes. A full mip
    /// chain, so a picture drawn several times smaller than its pixels stays smooth instead of grainy.
    pub(crate) fn set_media(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, w: u32, h: u32, pixels: &[u8]) {
        if w == 0 || h == 0 || pixels.len() != (w * h * 4) as usize {
            return;
        }
        if (self.media.width(), self.media.height()) != (w, h) {
            self.media = tex2d(device, w, h, 1, 32 - w.max(h).leading_zeros(), "start media");
            self.media_view = self.media.create_view(&wgpu::TextureViewDescriptor::default());
            self.regroup(device);
        }
        let (mut w, mut h, mut level) = (w, h, pixels.to_vec());
        for mip in 0..self.media.mip_level_count() {
            if mip > 0 {
                (w, h, level) = half(w, h, &level);
            }
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &self.media, mip_level: mip, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &level,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
        }
    }

    fn regroup(&mut self, device: &wgpu::Device) {
        let frost = self.frost_view.as_ref().unwrap_or(&self.media_view);
        self.group = Self::bind_group(device, &self.shared.layout, &self.globals, [&self.icons_view, &self.media_view, &self.pictures_view, frost], &self.shared.sampler);
    }

    /// The deep blur frosted quads read (a new texture whenever the blur chain was rebuilt).
    pub(crate) fn set_frost(&mut self, device: &wgpu::Device, view: &wgpu::TextureView) {
        self.frost_view = Some(view.clone());
        self.regroup(device);
    }

    /// `frost`: target px -> source px offset and source size, when frosted quads see the desktop.
    pub(crate) fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, size: [f32; 2], frost: Option<[f32; 4]>, quads: Option<&[Quad]>) {
        let g = Globals { size, frost_on: if frost.is_some() { 1.0 } else { 0.0 }, _pad: 0.0, frost: frost.unwrap_or([0.0, 0.0, 1.0, 1.0]) };
        queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&g));
        let Some(quads) = quads else { return };
        if quads.len() > self.capacity {
            self.capacity = quads.len().next_power_of_two();
            self.instances = Self::instance_buffer(device, self.capacity);
        }
        if !quads.is_empty() {
            queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(quads));
        }
        self.count = quads.len() as u32;
    }

    /// The quads `range` of the last `prepare`.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, range: std::ops::Range<u32>) {
        if range.is_empty() {
            return;
        }
        pass.set_pipeline(&self.shared.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..(self.count as u64 * std::mem::size_of::<Quad>() as u64)));
        pass.draw(0..4, range);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ui_shader_validates_and_matches_the_instance_layout() {
        let src = include_str!("ui.wgsl");
        let module = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).expect("valid WGSL");
        // 12 vec4 attributes.
        assert_eq!(std::mem::size_of::<Quad>(), 12 * 16);
        let globals = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("Globals")).map(|(_, t)| match t.inner {
            naga::TypeInner::Struct { span, .. } => span as usize,
            _ => 0,
        });
        assert_eq!(globals, Some(std::mem::size_of::<Globals>()));
    }

    #[test]
    fn scaling_keeps_the_centre() {
        let q = Quad::new(10.0, 20.0, 40.0, 30.0, [1.0; 4]).radius(8.0).scaled(0.5);
        assert_eq!(q.rect, [20.0, 27.5, 20.0, 15.0]);
        assert_eq!(q.shape[0], 4.0);
    }

    #[test]
    fn a_mip_level_averages_each_block() {
        // 3 x 1 -> 1 x 1: the odd last column drops out, the 1-px height stays 1.
        let px = [0, 0, 0, 0, 100, 100, 100, 100, 50, 50, 50, 50];
        assert_eq!(half(3, 1, &px), (1, 1, vec![50; 4]));
        assert_eq!(half(2, 2, &[255, 0, 0, 255, 0, 0, 0, 0, 255, 0, 0, 255, 0, 0, 0, 0]), (1, 1, vec![128, 0, 0, 128]));
    }
}
