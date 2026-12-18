//! The engine's renderer: instanced forward shading into a 4x MSAA HDR target,
//! a lantern shadow map, additive glow geometry, billboard particles, bloom and
//! a tone-mapped composite. All geometry lives in one vertex/index buffer.

pub mod mesh;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

use crate::view::View;
use mesh::{MeshData, Vertex};

pub type MeshId = u32;

pub const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub const SAMPLES: u32 = 4;
pub const SHADOW_SIZE: u32 = 2048;
pub const MAX_LIGHTS: usize = 64;
const BLOOM_LEVELS: usize = 6;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Instance {
    pub model: [[f32; 4]; 4],
    /// rgb multiplies albedo and emissive; a adds glow (additive pass: intensity).
    pub tint: [f32; 4],
    /// x = hit flash, y = material mode, z = dissolve, w = flags (1 = cutaway).
    pub extra: [f32; 4],
}

impl Instance {
    pub fn new(m: Mat4) -> Self {
        Self { model: m.to_cols_array_2d(), tint: [1.0, 1.0, 1.0, 0.0], extra: [0.0; 4] }
    }
    pub fn tint(mut self, rgb: [f32; 3]) -> Self {
        self.tint[0] = rgb[0];
        self.tint[1] = rgb[1];
        self.tint[2] = rgb[2];
        self
    }
    pub fn glow(mut self, a: f32) -> Self {
        self.tint[3] = a;
        self
    }
    pub fn flash(mut self, f: f32) -> Self {
        self.extra[0] = f;
        self
    }
    pub fn mode(mut self, m: u32) -> Self {
        self.extra[1] = m as f32;
        self
    }
    pub fn dissolve(mut self, d: f32) -> Self {
        self.extra[2] = d;
        self
    }
    pub fn cutaway(mut self) -> Self {
        self.extra[3] = 1.0;
        self
    }
    /// Additive pass: fresnel (>0 rim, <0 core) and stripe scroll speed.
    pub fn fresnel(mut self, f: f32, stripes: f32) -> Self {
        self.extra[1] = f;
        self.extra[2] = stripes;
        self
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Particle {
    pub pos: [f32; 3],
    pub size: f32,
    /// rgb (HDR) and a = opacity multiplier.
    pub color: [f32; 4],
    pub vel: [f32; 3],
    /// 0 = soft glow, 1 = spark streak, 2 = ember (hard core), 3 = ring.
    pub kind: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, Default)]
pub struct GpuLight {
    pub pos_radius: [f32; 4],
    pub color: [f32; 4],
}

impl GpuLight {
    pub fn new(pos: Vec3, radius: f32, color: [f32; 3], intensity: f32) -> Self {
        Self { pos_radius: [pos.x, pos.y, pos.z, radius], color: [color[0] * intensity, color[1] * intensity, color[2] * intensity, 0.0] }
    }
}

pub struct DrawItem {
    pub mesh: MeshId,
    pub inst: Instance,
    pub shadow: bool,
}

#[derive(Default)]
pub struct DrawList {
    pub opaque: Vec<DrawItem>,
    pub additive: Vec<(MeshId, Instance)>,
    pub particles: Vec<Particle>,
    pub lights: Vec<GpuLight>,
}

impl DrawList {
    pub fn clear(&mut self) {
        self.opaque.clear();
        self.additive.clear();
        self.particles.clear();
        self.lights.clear();
    }
    pub fn add(&mut self, mesh: MeshId, inst: Instance) {
        self.opaque.push(DrawItem { mesh, inst, shadow: true });
    }
    pub fn add_noshadow(&mut self, mesh: MeshId, inst: Instance) {
        self.opaque.push(DrawItem { mesh, inst, shadow: false });
    }
    pub fn glow(&mut self, mesh: MeshId, inst: Instance) {
        self.additive.push((mesh, inst));
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SceneParams {
    pub time: f32,
    pub lantern: Vec3,
    pub lantern_radius: f32,
    pub lantern_color: [f32; 3],
    pub ambient: [f32; 3],
    pub ambient_ground: f32,
    pub fog: [f32; 3],
    pub fog_start: f32,
    pub fog_end: f32,
    pub focus: Vec3,
    pub cutaway_radius: f32,
    pub key_dir: Vec3,
    pub key_color: [f32; 3],
    pub rim: f32,
    pub shadows: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct PostParams {
    pub bloom: f32,
    pub exposure: f32,
    pub edge_fade: f32,
    pub flash: [f32; 4],
    pub fade: f32,
    pub desaturate: f32,
    pub threshold: f32,
    pub vignette: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    shadow_vp: [[f32; 4]; 4],
    eye: [f32; 4],
    lantern: [f32; 4],
    lantern_color: [f32; 4],
    ambient: [f32; 4],
    fog: [f32; 4],
    focus: [f32; 4],
    key_dir: [f32; 4],
    key_color: [f32; 4],
    cam_up: [f32; 4],
    cam_right: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PostUniform {
    texel: [f32; 4],
    params: [f32; 4],
    tint: [f32; 4],
    misc: [f32; 4],
}

#[derive(Clone, Copy)]
struct Range {
    base_vertex: i32,
    first_index: u32,
    count: u32,
}

struct Level {
    view: wgpu::TextureView,
    w: u32,
    h: u32,
}

struct Targets {
    size: (u32, u32),
    msaa: wgpu::TextureView,
    depth: wgpu::TextureView,
    hdr: wgpu::TextureView,
    levels: Vec<Level>,
    down_bgs: Vec<wgpu::BindGroup>,
    down_ubufs: Vec<wgpu::Buffer>,
    up_bgs: Vec<wgpu::BindGroup>,
    up_ubufs: Vec<wgpu::Buffer>,
    comp_bg: wgpu::BindGroup,
    comp_ubuf: wgpu::Buffer,
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    vbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    ranges: Vec<Range>,
    inst_buf: wgpu::Buffer,
    inst_cap: usize,
    part_buf: wgpu::Buffer,
    part_cap: usize,
    light_buf: wgpu::Buffer,
    globals_buf: wgpu::Buffer,
    scene_bg: wgpu::BindGroup,
    shadow_bg: wgpu::BindGroup,
    shadow_view: wgpu::TextureView,
    opaque: wgpu::RenderPipeline,
    additive: wgpu::RenderPipeline,
    particle: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    post_layout: wgpu::BindGroupLayout,
    down_first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    targets: Option<Targets>,
    sorted: Vec<(MeshId, Instance)>,
    pub stats: RenderStats,
}

#[derive(Default, Clone, Copy, Debug)]
pub struct RenderStats {
    pub draws: u32,
    pub particles: u32,
    pub lights: u32,
    pub triangles: u64,
}

const VERTEX_ATTRS: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4];
const INSTANCE_ATTRS: [wgpu::VertexAttribute; 6] =
    wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4];
const PARTICLE_ATTRS: [wgpu::VertexAttribute; 5] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32, 2 => Float32x4, 3 => Float32x3, 4 => Float32];

fn vertex_layouts() -> [Option<wgpu::VertexBufferLayout<'static>>; 2] {
    [
        Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &VERTEX_ATTRS }),
        Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Instance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &INSTANCE_ATTRS }),
    ]
}

fn additive_blend() -> wgpu::BlendState {
    wgpu::BlendState {
        color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
    }
}

impl Renderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat, meshes: &[MeshData]) -> Self {
        // Geometry.
        let mut verts: Vec<Vertex> = Vec::new();
        let mut idx: Vec<u32> = Vec::new();
        let mut ranges = Vec::with_capacity(meshes.len());
        for m in meshes {
            ranges.push(Range { base_vertex: verts.len() as i32, first_index: idx.len() as u32, count: m.indices.len() as u32 });
            verts.extend_from_slice(&m.vertices);
            idx.extend_from_slice(&m.indices);
        }
        if verts.is_empty() {
            verts.push(Vertex { pos: [0.0; 3], normal: [0.0, 1.0, 0.0], color: [0.0; 4] });
            idx.extend_from_slice(&[0, 0, 0]);
        }
        log::info!("renderer: {} meshes, {} vertices, {} triangles", meshes.len(), verts.len(), idx.len() / 3);
        let vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("vertices"), contents: bytemuck::cast_slice(&verts), usage: wgpu::BufferUsages::VERTEX });
        let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("indices"), contents: bytemuck::cast_slice(&idx), usage: wgpu::BufferUsages::INDEX });
        let inst_cap = 16384;
        let inst_buf = Self::make_buf(device, "instances", inst_cap * std::mem::size_of::<Instance>(), wgpu::BufferUsages::VERTEX);
        let part_cap = 16384;
        let part_buf = Self::make_buf(device, "particles", part_cap * std::mem::size_of::<Particle>(), wgpu::BufferUsages::VERTEX);
        let light_buf = Self::make_buf(device, "lights", MAX_LIGHTS * std::mem::size_of::<GpuLight>(), wgpu::BufferUsages::STORAGE);
        let globals_buf = Self::make_buf(device, "globals", std::mem::size_of::<Globals>(), wgpu::BufferUsages::UNIFORM);

        let shadow_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow map"),
            size: wgpu::Extent3d { width: SHADOW_SIZE, height: SHADOW_SIZE, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_view = shadow_tex.create_view(&Default::default());
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow cmp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let vis = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scene"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: vis, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: vis, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: vis, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 3, visibility: vis, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison), count: None },
            ],
        });
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow"),
            entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: vis, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None }],
        });
        let scene_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scene"),
            layout: &scene_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: light_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&shadow_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&shadow_sampler) },
            ],
        });
        let shadow_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow"),
            layout: &shadow_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals_buf.as_entire_binding() }],
        });

        let scene_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("scene.wgsl"), source: wgpu::ShaderSource::Wgsl(include_str!("shaders/scene.wgsl").into()) });
        let post_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("post.wgsl"), source: wgpu::ShaderSource::Wgsl(include_str!("shaders/post.wgsl").into()) });

        let scene_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("scene"), bind_group_layouts: &[Some(&scene_layout)], immediate_size: 0 });
        let shadow_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("shadow"), bind_group_layouts: &[Some(&shadow_layout)], immediate_size: 0 });
        let ms = wgpu::MultisampleState { count: SAMPLES, mask: !0, alpha_to_coverage_enabled: false };
        let layouts = vertex_layouts();
        let mesh_pipe = |label: &str, fs: &str, blend: Option<wgpu::BlendState>, write: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&scene_pl),
                vertex: wgpu::VertexState { module: &scene_mod, entry_point: Some("vs_main"), buffers: &layouts, compilation_options: Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &scene_mod,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState { format: HDR, blend, write_mask: wgpu::ColorWrites::ALL })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: ms,
                multiview_mask: None,
                cache: None,
            })
        };
        let opaque = mesh_pipe("opaque", "fs_main", None, true);
        let additive = mesh_pipe("additive", "fs_additive", Some(additive_blend()), false);
        let particle = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("particles"),
            layout: Some(&scene_pl),
            vertex: wgpu::VertexState {
                module: &scene_mod,
                entry_point: Some("vs_particle"),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Particle>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &PARTICLE_ATTRS })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &scene_mod,
                entry_point: Some("fs_particle"),
                targets: &[Some(wgpu::ColorTargetState { format: HDR, blend: Some(additive_blend()), write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: ms,
            multiview_mask: None,
            cache: None,
        });
        let shadow = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow"),
            layout: Some(&shadow_pl),
            vertex: wgpu::VertexState { module: &scene_mod, entry_point: Some("vs_shadow"), buffers: &layouts, compilation_options: Default::default() },
            fragment: None,
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 },
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let post_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                wgpu::BindGroupLayoutEntry { binding: 3, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
            ],
        });
        let post_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("post"), bind_group_layouts: &[Some(&post_layout)], immediate_size: 0 });
        let post_pipe = |label: &str, fs: &str, fmt: wgpu::TextureFormat, blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&post_pl),
                vertex: wgpu::VertexState { module: &post_mod, entry_point: Some("vs_full"), buffers: &[], compilation_options: Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &post_mod,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState { format: fmt, blend, write_mask: wgpu::ColorWrites::ALL })],
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let down_first = post_pipe("bloom down first", "fs_down_first", HDR, None);
        let down = post_pipe("bloom down", "fs_down", HDR, None);
        let up = post_pipe("bloom up", "fs_up", HDR, Some(additive_blend()));
        let composite = post_pipe("composite", "fs_composite", format, None);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear clamp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        Self {
            device: device.clone(),
            queue: queue.clone(),
            vbuf,
            ibuf,
            ranges,
            inst_buf,
            inst_cap,
            part_buf,
            part_cap,
            light_buf,
            globals_buf,
            scene_bg,
            shadow_bg,
            shadow_view,
            opaque,
            additive,
            particle,
            shadow,
            post_layout,
            down_first,
            down,
            up,
            composite,
            sampler,
            targets: None,
            sorted: Vec::new(),
            stats: RenderStats::default(),
        }
    }

    fn make_buf(device: &wgpu::Device, label: &str, size: usize, usage: wgpu::BufferUsages) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size.max(16) as u64, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
    }

    fn tex(&self, label: &str, w: u32, h: u32, format: wgpu::TextureFormat, samples: u32, usage: wgpu::TextureUsages) -> wgpu::TextureView {
        self.device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
            .create_view(&Default::default())
    }

    fn ensure_targets(&mut self, w: u32, h: u32) {
        if self.targets.as_ref().is_some_and(|t| t.size == (w, h)) {
            return;
        }
        let ra = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let rt = ra | wgpu::TextureUsages::TEXTURE_BINDING;
        let msaa = self.tex("msaa color", w, h, HDR, SAMPLES, ra);
        let depth = self.tex("msaa depth", w, h, DEPTH, SAMPLES, ra);
        let hdr = self.tex("hdr", w, h, HDR, 1, rt);
        let mut levels = Vec::new();
        let (mut lw, mut lh) = (w, h);
        for i in 0..BLOOM_LEVELS {
            lw = (lw / 2).max(1);
            lh = (lh / 2).max(1);
            levels.push(Level { view: self.tex(&format!("bloom {i}"), lw, lh, HDR, 1, rt), w: lw, h: lh });
        }
        let ubuf = |label: &str| Self::make_buf(&self.device, label, std::mem::size_of::<PostUniform>(), wgpu::BufferUsages::UNIFORM);
        let bg = |ub: &wgpu::Buffer, src: &wgpu::TextureView, extra: &wgpu::TextureView| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("post"),
                layout: &self.post_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(src) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(extra) },
                ],
            })
        };
        let mut down_bgs = Vec::new();
        let mut down_ubufs = Vec::new();
        for i in 0..BLOOM_LEVELS {
            let src = if i == 0 { &hdr } else { &levels[i - 1].view };
            let ub = ubuf("bloom down");
            down_bgs.push(bg(&ub, src, &hdr));
            down_ubufs.push(ub);
        }
        let mut up_bgs = Vec::new();
        let mut up_ubufs = Vec::new();
        for i in 0..BLOOM_LEVELS - 1 {
            // Renders into level i reading level i + 1.
            let ub = ubuf("bloom up");
            up_bgs.push(bg(&ub, &levels[i + 1].view, &hdr));
            up_ubufs.push(ub);
        }
        let comp_ubuf = ubuf("composite");
        let comp_bg = bg(&comp_ubuf, &hdr, &levels[0].view);
        self.targets = Some(Targets { size: (w, h), msaa, depth, hdr, levels, down_bgs, down_ubufs, up_bgs, up_ubufs, comp_bg, comp_ubuf });
    }

    fn upload<T: Pod>(&mut self, which: u8, data: &[T]) {
        let bytes: &[u8] = bytemuck::cast_slice(data);
        let (buf, cap, size) = match which {
            0 => (&mut self.inst_buf, &mut self.inst_cap, std::mem::size_of::<Instance>()),
            _ => (&mut self.part_buf, &mut self.part_cap, std::mem::size_of::<Particle>()),
        };
        if data.len() > *cap {
            *cap = (data.len() * 3 / 2).next_power_of_two();
            *buf = Self::make_buf(&self.device, if which == 0 { "instances" } else { "particles" }, *cap * size, wgpu::BufferUsages::VERTEX);
        }
        if !bytes.is_empty() {
            self.queue.write_buffer(buf, 0, bytes);
        }
    }

    /// Records the whole frame into `enc`, ending with the composite into `target`.
    pub fn render(&mut self, enc: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, size: (u32, u32), view: &View, list: &mut DrawList, scene: &SceneParams, post: &PostParams) {
        self.ensure_targets(size.0, size.1);

        // Instances: opaque by mesh, shadow casters by mesh, additive by mesh.
        list.opaque.sort_by_key(|d| d.mesh);
        list.additive.sort_by_key(|d| d.0);
        self.sorted.clear();
        self.sorted.extend(list.opaque.iter().map(|d| (d.mesh, d.inst)));
        let shadow_start = self.sorted.len();
        self.sorted.extend(list.opaque.iter().filter(|d| d.shadow).map(|d| (d.mesh, d.inst)));
        let add_start = self.sorted.len();
        self.sorted.extend(list.additive.iter().copied());
        let insts: Vec<Instance> = self.sorted.iter().map(|s| s.1).collect();
        self.upload(0, &insts);
        let nparts = list.particles.len().min(200_000);
        let parts: Vec<Particle> = list.particles[..nparts].to_vec();
        self.upload(1, &parts);
        // Nearest lights to the hero win.
        let focus = scene.focus;
        list.lights.sort_by(|a, b| {
            let da = (Vec3::new(a.pos_radius[0], a.pos_radius[1], a.pos_radius[2]) - focus).length() - a.pos_radius[3];
            let db = (Vec3::new(b.pos_radius[0], b.pos_radius[1], b.pos_radius[2]) - focus).length() - b.pos_radius[3];
            da.total_cmp(&db)
        });
        let nl = list.lights.len().min(MAX_LIGHTS);
        if nl > 0 {
            self.queue.write_buffer(&self.light_buf, 0, bytemuck::cast_slice(&list.lights[..nl]));
        }

        let (right, up, _n) = view.rig.basis();
        let lp = scene.lantern;
        // Looking straight down from the lantern: x = world x, y = world -z.
        let half = (70f32.to_radians()).tan() * 0.25;
        let look = Mat4::from_cols(
            glam::Vec4::new(1.0, 0.0, 0.0, 0.0),
            glam::Vec4::new(0.0, 0.0, 1.0, 0.0),
            glam::Vec4::new(0.0, -1.0, 0.0, 0.0),
            glam::Vec4::W,
        ) * Mat4::from_translation(-lp);
        let shadow_vp = crate::view::frustum(-half, half, -half, half, 0.25, 40.0) * look;
        let g = Globals {
            view_proj: view.view_proj.to_cols_array_2d(),
            shadow_vp: shadow_vp.to_cols_array_2d(),
            eye: [view.eye_world.x, view.eye_world.y, view.eye_world.z, scene.time],
            lantern: [lp.x, lp.y, lp.z, scene.lantern_radius],
            lantern_color: [scene.lantern_color[0], scene.lantern_color[1], scene.lantern_color[2], nl as f32],
            ambient: [scene.ambient[0], scene.ambient[1], scene.ambient[2], scene.ambient_ground],
            fog: [scene.fog[0], scene.fog[1], scene.fog[2], scene.fog_start],
            focus: [scene.focus.x, scene.focus.y, scene.focus.z, scene.cutaway_radius],
            key_dir: [scene.key_dir.x, scene.key_dir.y, scene.key_dir.z, scene.rim],
            key_color: [scene.key_color[0], scene.key_color[1], scene.key_color[2], scene.fog_end],
            cam_up: [up.x, up.y, up.z, if scene.shadows { 1.0 } else { 0.0 }],
            cam_right: [right.x, right.y, right.z, 0.0],
        };
        self.queue.write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&g));

        let mut stats = RenderStats { particles: nparts as u32, lights: nl as u32, ..Default::default() };

        // Shadow pass.
        if scene.shadows {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.shadow);
            pass.set_bind_group(0, &self.shadow_bg, &[]);
            pass.set_vertex_buffer(0, self.vbuf.slice(..));
            pass.set_vertex_buffer(1, self.inst_buf.slice(..));
            pass.set_index_buffer(self.ibuf.slice(..), wgpu::IndexFormat::Uint32);
            Self::draw_groups(&mut pass, &self.ranges, &self.sorted, shadow_start, add_start, &mut stats);
        }

        let t = self.targets.as_ref().unwrap();
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.msaa,
                    depth_slice: None,
                    resolve_target: Some(&t.hdr),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: scene.fog[0] as f64, g: scene.fog[1] as f64, b: scene.fog[2] as f64, a: 1.0 }),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.scene_bg, &[]);
            pass.set_vertex_buffer(0, self.vbuf.slice(..));
            pass.set_vertex_buffer(1, self.inst_buf.slice(..));
            pass.set_index_buffer(self.ibuf.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_pipeline(&self.opaque);
            Self::draw_groups(&mut pass, &self.ranges, &self.sorted, 0, shadow_start, &mut stats);
            pass.set_pipeline(&self.additive);
            Self::draw_groups(&mut pass, &self.ranges, &self.sorted, add_start, self.sorted.len(), &mut stats);
            if nparts > 0 {
                pass.set_pipeline(&self.particle);
                pass.set_vertex_buffer(0, self.part_buf.slice(..));
                pass.draw(0..6, 0..nparts as u32);
                stats.draws += 1;
            }
        }

        // Bloom.
        let full_texel = [1.0 / size.0 as f32, 1.0 / size.1 as f32];
        let pu = |src_texel: [f32; 2], dst: (u32, u32)| PostUniform {
            texel: [src_texel[0], src_texel[1], 1.0 / dst.0 as f32, 1.0 / dst.1 as f32],
            params: [post.bloom, post.exposure, post.edge_fade, scene.time],
            tint: post.flash,
            misc: [post.fade, post.desaturate, post.threshold, post.vignette],
        };
        for i in 0..BLOOM_LEVELS {
            let src_texel = if i == 0 { full_texel } else { [1.0 / t.levels[i - 1].w as f32, 1.0 / t.levels[i - 1].h as f32] };
            self.queue.write_buffer(&t.down_ubufs[i], 0, bytemuck::bytes_of(&pu(src_texel, (t.levels[i].w, t.levels[i].h))));
            let mut pass = Self::post_pass(enc, &t.levels[i].view, true);
            pass.set_pipeline(if i == 0 { &self.down_first } else { &self.down });
            pass.set_bind_group(0, &t.down_bgs[i], &[]);
            pass.draw(0..3, 0..1);
        }
        for i in (0..BLOOM_LEVELS - 1).rev() {
            let src = &t.levels[i + 1];
            self.queue.write_buffer(&t.up_ubufs[i], 0, bytemuck::bytes_of(&pu([1.0 / src.w as f32, 1.0 / src.h as f32], (t.levels[i].w, t.levels[i].h))));
            let mut pass = Self::post_pass(enc, &t.levels[i].view, false);
            pass.set_pipeline(&self.up);
            pass.set_bind_group(0, &t.up_bgs[i], &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.write_buffer(&t.comp_ubuf, 0, bytemuck::bytes_of(&pu(full_texel, size)));
        {
            let mut pass = Self::post_pass(enc, target, true);
            pass.set_pipeline(&self.composite);
            pass.set_bind_group(0, &t.comp_bg, &[]);
            pass.draw(0..3, 0..1);
        }
        stats.draws += BLOOM_LEVELS as u32 * 2;
        self.stats = stats;
    }

    fn post_pass<'a>(enc: &'a mut wgpu::CommandEncoder, view: &'a wgpu::TextureView, clear: bool) -> wgpu::RenderPass<'a> {
        enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("post"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: if clear { wgpu::LoadOp::Clear(wgpu::Color::BLACK) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }

    fn draw_groups(pass: &mut wgpu::RenderPass<'_>, ranges: &[Range], sorted: &[(MeshId, Instance)], from: usize, to: usize, stats: &mut RenderStats) {
        let mut i = from;
        while i < to {
            let mesh = sorted[i].0;
            let mut j = i + 1;
            while j < to && sorted[j].0 == mesh {
                j += 1;
            }
            if let Some(r) = ranges.get(mesh as usize) {
                if r.count > 0 {
                    pass.draw_indexed(r.first_index..r.first_index + r.count, r.base_vertex, i as u32..j as u32);
                    stats.draws += 1;
                    stats.triangles += (r.count / 3) as u64 * (j - i) as u64;
                }
            }
            i = j;
        }
    }
}
