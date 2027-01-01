//! Where the electricity goes.
use crate::mesh::{Library, Vertex};
use crate::pictures::{Picture, Shown};
use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use std::collections::HashMap;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Instance {
    pub pos: [f32; 3],
    pub mat: f32,
    pub rot: [f32; 4],
    pub scale: [f32; 3],
    pub seed: f32,
    pub color: [f32; 3],
    pub glow: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Globals {
    pub vp: Mat4,
    pub inv: Mat4,
    pub cam: [f32; 4],
    pub res: [f32; 4],
    pub q: [f32; 4],
    pub hole: [f32; 4],
    pub shocks: [[f32; 4]; 4],
    pub misc: [f32; 4],
    pub extra: [f32; 4],
}

/// Where a picture goes, and what part of it.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Panel {
    at: [f32; 4],
    part: [f32; 4],
    depth: f32,
}

pub struct Quality {
    pub name: &'static str,
    /// Supersampling factor per axis.
    pub ss: f32,
    pub passes: u32,
    pub spp: u32,
    pub steps: u32,
    pub bounces: u32,
    pub octaves: u32,
}

pub const QUALITY: [Quality; 5] = [
    Quality { name: "POTATO", ss: 1.25, passes: 1, spp: 0, steps: 0, bounces: 0, octaves: 3 },
    Quality { name: "GAMER", ss: 1.0, passes: 1, spp: 2, steps: 16, bounces: 1, octaves: 4 },
    Quality { name: "RTX ON", ss: 1.5, passes: 2, spp: 4, steps: 32, bounces: 3, octaves: 6 },
    Quality { name: "RTX ONNER", ss: 2.0, passes: 8, spp: 4, steps: 48, bounces: 4, octaves: 8 },
    Quality { name: "5090", ss: 2.0, passes: 32, spp: 4, steps: 64, bounces: 6, octaves: 10 },
];

const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SLOT: u64 = 512;
const MAX_PASSES: u64 = 32;

struct Targets {
    key: (u32, u32, usize),
    size: (u32, u32),
    col: wgpu::TextureView,
    nrm: wgpu::TextureView,
    dep: wgpu::TextureView,
    hdr: wgpu::TextureView,
    b1: wgpu::TextureView,
    b2: wgpu::TextureView,
    bg_light: wgpu::BindGroup,
    bg_bright: wgpu::BindGroup,
    bg_h: wgpu::BindGroup,
    bg_v: wgpu::BindGroup,
    bg_post: wgpu::BindGroup,
}

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: wgpu::AdapterInfo,
    format: wgpu::TextureFormat,
    /// One for each of us that is inside another, with the real window first.
    views: Vec<View>,
    picture_p: wgpu::RenderPipeline,
    smooth: wgpu::Sampler,
    mesh_p: wgpu::RenderPipeline,
    light_p: wgpu::RenderPipeline,
    bright_p: wgpu::RenderPipeline,
    h_p: wgpu::RenderPipeline,
    v_p: wgpu::RenderPipeline,
    post_p: wgpu::RenderPipeline,
    l0: wgpu::BindGroupLayout,
    l_light: wgpu::BindGroupLayout,
    l_tex: wgpu::BindGroupLayout,
    samp: wgpu::Sampler,
    near: wgpu::Sampler,
}

/// What it takes to draw one scene.
struct View {
    bg0: wgpu::BindGroup,
    ubuf: wgpu::Buffer,
    vbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    inst: wgpu::Buffer,
    uploaded: usize,
    /// The pictures on the screen, by uid.
    textures: HashMap<u64, wgpu::BindGroup>,
    panels: wgpu::Buffer,
    targets: Option<Targets>,
    /// Its size and the finished picture, if it goes into the scene around it rather than to a window.
    framed: Option<((u32, u32), wgpu::TextureView, wgpu::BindGroup)>,
}

fn buffer(d: &wgpu::Device, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    d.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: size.max(256),
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl Gpu {
    pub async fn new(adapter: &wgpu::Adapter, out: wgpu::TextureFormat) -> Result<Self, String> {
        let info = adapter.get_info();
        // The WebGL that browsers fall back to can do less, but still enough.
        let limits = if cfg!(target_arch = "wasm32") && info.backend == wgpu::Backend::Gl {
            wgpu::Limits::downlevel_webgl2_defaults()
        } else {
            wgpu::Limits::default()
        };
        let (device, queue) = adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: None,
                required_features: wgpu::Features::empty(),
                required_limits: limits.using_resolution(adapter.limits()),
                memory_hints: Default::default(),
            },
            None,
        )
        .await
        .map_err(|e| e.to_string())?;
        let sh = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));

        let tex = |b: u32, filterable: bool| wgpu::BindGroupLayoutEntry {
            binding: b,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries })
        };
        let l0 = layout(&[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: None,
            },
            count: None,
        }]);
        let sampler = |binding, how| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(how),
            count: None,
        };
        let l_light = layout(&[tex(0, false), tex(1, false), tex(2, false), sampler(6, wgpu::SamplerBindingType::NonFiltering)]);
        let l_tex = layout(&[
            tex(3, true),
            tex(4, true),
            sampler(5, wgpu::SamplerBindingType::Filtering),
        ]);

        let pipe = |vs: &str, fs: &str, groups: &[&wgpu::BindGroupLayout], vb: &[wgpu::VertexBufferLayout], fmts: &[wgpu::TextureFormat], depth: bool, add: bool| {
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: groups,
                push_constant_ranges: &[],
            });
            let one = wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            };
            let targets: Vec<_> = fmts
                .iter()
                .map(|f| {
                    Some(wgpu::ColorTargetState {
                        format: *f,
                        blend: add.then_some(wgpu::BlendState { color: one, alpha: one }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })
                })
                .collect();
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &sh,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: vb,
                },
                primitive: Default::default(),
                depth_stencil: depth.then(|| wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: true,
                    depth_compare: wgpu::CompareFunction::Less,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &sh,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview: None,
                cache: None,
            })
        };
        let vb = [
            wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
            },
            wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4],
            },
        ];
        let mesh_p = pipe("vs_mesh", "fs_mesh", &[&l0], &vb, &[HDR, HDR], true, false);
        let panel = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Panel>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32],
        }];
        let picture_p = pipe("vs_picture", "fs_picture", &[&l0, &l_tex], &panel, &[HDR, HDR], true, false);
        let light_p = pipe("vs_full", "fs_light", &[&l0, &l_light], &[], &[HDR], false, true);
        let bright_p = pipe("vs_full", "fs_bright", &[&l0, &l_tex], &[], &[HDR], false, false);
        let h_p = pipe("vs_full", "fs_blurh", &[&l0, &l_tex], &[], &[HDR], false, false);
        let v_p = pipe("vs_full", "fs_blurv", &[&l0, &l_tex], &[], &[HDR], false, false);
        let post_p = pipe("vs_full", "fs_post", &[&l0, &l_tex], &[], &[out], false, false);

        let samp = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let smooth = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // The default is not to blend anything.
        let near = device.create_sampler(&Default::default());
        Ok(Gpu {
            info,
            format: out,
            views: vec![],
            picture_p, smooth,
            device, queue, mesh_p, light_p, bright_p, h_p, v_p, post_p, l0, l_light, l_tex, samp, near,
        })
    }

    fn make_view(&self) -> View {
        let ubuf = buffer(&self.device, SLOT * MAX_PASSES, wgpu::BufferUsages::UNIFORM);
        let bg0 = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.l0,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &ubuf,
                    offset: 0,
                    size: std::num::NonZeroU64::new(std::mem::size_of::<Globals>() as u64),
                }),
            }],
        });
        let none = |usage| buffer(&self.device, 0, usage);
        View {
            bg0,
            ubuf,
            vbuf: none(wgpu::BufferUsages::VERTEX),
            ibuf: none(wgpu::BufferUsages::INDEX),
            inst: none(wgpu::BufferUsages::VERTEX),
            uploaded: 0,
            textures: HashMap::new(),
            panels: none(wgpu::BufferUsages::VERTEX),
            targets: None,
            framed: None,
        }
    }

    /// Let go of everything from this level on.
    pub fn forget(&mut self, level: usize) {
        self.views.truncate(level);
    }

    /// Something to draw on that can then be a picture.
    fn make_frame(&self, w: u32, h: u32) -> (wgpu::TextureView, wgpu::BindGroup) {
        let view = self.canvas(w, h, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let entry = |b| wgpu::BindGroupEntry { binding: b, resource: wgpu::BindingResource::TextureView(&view) };
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.l_tex,
            entries: &[entry(3), entry(4), wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.smooth) }],
        });
        (view, bg)
    }

    /// Somewhere to draw what nobody will see.
    pub fn scratch(&self, w: u32, h: u32) -> wgpu::TextureView {
        self.canvas(w, h, wgpu::TextureUsages::RENDER_ATTACHMENT)
    }

    fn canvas(&self, w: u32, h: u32, usage: wgpu::TextureUsages) -> wgpu::TextureView {
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage,
            view_formats: &[],
        });
        tex.create_view(&Default::default())
    }

    fn make_targets(&self, w: u32, h: u32, qi: usize) -> Targets {
        let max = self.device.limits().max_texture_dimension_2d;
        let ss = QUALITY[qi].ss;
        let size = (((w as f32 * ss) as u32).clamp(1, max), ((h as f32 * ss) as u32).clamp(1, max));
        let tex = |w: u32, h: u32, format| {
            self.device
                .create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let (col, nrm) = (tex(size.0, size.1, HDR), tex(size.0, size.1, HDR));
        let dep = tex(size.0, size.1, DEPTH);
        let hdr = tex(size.0, size.1, HDR);
        let (b1, b2) = (tex(w / 4, h / 4, HDR), tex(w / 4, h / 4, HDR));
        let view = |b, v| wgpu::BindGroupEntry { binding: b, resource: wgpu::BindingResource::TextureView(v) };
        let pair = |a, b| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.l_tex,
                entries: &[
                    view(3, a),
                    view(4, b),
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.samp) },
                ],
            })
        };
        Targets {
            key: (w, h, qi),
            size,
            bg_light: self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.l_light,
                entries: &[
                    view(0, &col),
                    view(1, &nrm),
                    view(2, &dep),
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(&self.near) },
                ],
            }),
            bg_bright: pair(&hdr, &hdr),
            bg_h: pair(&b1, &b1),
            bg_v: pair(&b2, &b2),
            bg_post: pair(&hdr, &b1),
            col, nrm, dep, hdr, b1, b2,
        }
    }

    fn upload(&self, p: &Picture, shrunk: bool) -> wgpu::BindGroup {
        // Smaller copies take time, and a video has none to spare.
        let levels = if shrunk { p.w.max(p.h).ilog2() + 1 } else { 1 };
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: p.w, height: p.h, depth_or_array_layers: 1 },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let (mut w, mut h) = (p.w, p.h);
        let mut small = vec![];
        for level in 0..levels {
            let px = if level == 0 { &p.rgba } else { &small };
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo { mip_level: level, ..tex.as_image_copy() },
                px,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: None },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
            if level + 1 < levels {
                small = halve(px, w as usize, h as usize);
            }
            (w, h) = ((w / 2).max(1), (h / 2).max(1));
        }
        let view = tex.create_view(&Default::default());
        let entry = |b| wgpu::BindGroupEntry { binding: b, resource: wgpu::BindingResource::TextureView(&view) };
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.l_tex,
            entries: &[entry(3), entry(4), wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.smooth) }],
        })
    }

    /// `groups` is indexed by mesh id. Without an `out`, the result becomes a picture in the scene one level up.
    /// Draw the innermost first.
    pub fn render(&mut self, level: usize, out: Option<&wgpu::TextureView>, w: u32, h: u32, qi: usize, lib: &Library, groups: &[Vec<Instance>], pictures: &[Shown], g: Globals) {
        while self.views.len() <= level {
            self.views.push(self.make_view());
        }
        // So that it can be changed while the rest of us is being used.
        let mut views = std::mem::take(&mut self.views);
        let (v, inner) = views[level..].split_first_mut().unwrap();
        let inner = inner.first().and_then(|i| i.framed.as_ref()).map(|(_, _, bg)| bg);
        self.render_view(v, inner, out, w, h, qi, lib, groups, pictures, g);
        self.views = views;
    }

    #[allow(clippy::too_many_arguments)]
    fn render_view(&self, v: &mut View, inner: Option<&wgpu::BindGroup>, out: Option<&wgpu::TextureView>, w: u32, h: u32, qi: usize, lib: &Library, groups: &[Vec<Instance>], pictures: &[Shown], mut g: Globals) {
        if out.is_none() && v.framed.as_ref().map(|f| f.0) != Some((w, h)) {
            let (view, bg) = self.make_frame(w, h);
            v.framed = Some(((w, h), view, bg));
        }
        if v.targets.as_ref().map(|t| t.key) != Some((w, h, qi)) {
            v.targets = None; // free before allocating: 5090 mode is hungry
            v.targets = Some(self.make_targets(w, h, qi));
        }
        if lib.verts.len() != v.uploaded {
            v.uploaded = lib.verts.len();
            v.vbuf = buffer(&self.device, (lib.verts.len() * 24) as u64, wgpu::BufferUsages::VERTEX);
            v.ibuf = buffer(&self.device, (lib.indices.len() * 4) as u64, wgpu::BufferUsages::INDEX);
            self.queue.write_buffer(&v.vbuf, 0, bytemuck::cast_slice(&lib.verts));
            self.queue.write_buffer(&v.ibuf, 0, bytemuck::cast_slice(&lib.indices));
        }
        let all: Vec<Instance> = groups.iter().flatten().copied().collect();
        let need = (all.len() * std::mem::size_of::<Instance>()) as u64;
        if need > v.inst.size() {
            v.inst = buffer(&self.device, need * 3 / 2, wgpu::BufferUsages::VERTEX);
        }
        self.queue.write_buffer(&v.inst, 0, bytemuck::cast_slice(&all));

        v.textures.retain(|uid, _| pictures.iter().any(|p| p.picture.uid == *uid));
        for p in pictures {
            if p.picture.uid != Shown::INNER && !v.textures.contains_key(&p.picture.uid) {
                v.textures.insert(p.picture.uid, self.upload(&p.picture, p.shrunk));
            }
        }
        // Just behind the letters, each a hair in front of the one before.
        let panels: Vec<Panel> = pictures.iter().enumerate().map(|(i, p)| Panel { at: [p.at[0], p.at[1] + p.off, p.at[2], p.at[3] + p.off], part: p.part, depth: -0.22 + 0.1 * i as f32 / pictures.len() as f32 }).collect();
        let need = std::mem::size_of_val(&panels[..]) as u64;
        if need > v.panels.size() {
            v.panels = buffer(&self.device, need * 3 / 2, wgpu::BufferUsages::VERTEX);
        }
        self.queue.write_buffer(&v.panels, 0, bytemuck::cast_slice(&panels));

        let t = v.targets.as_ref().unwrap();
        let q = &QUALITY[qi];
        let base = g.cam[3] * 60.0 % 10000.0;
        for p in 0..q.passes {
            g.res = [t.size.0 as f32, t.size.1 as f32, q.spp as f32, 1.0 / q.passes as f32];
            g.q = [q.steps as f32, q.bounces as f32, q.octaves as f32, (base as u32 * 37 + p) as f32];
            self.queue.write_buffer(&v.ubuf, p as u64 * SLOT, bytemuck::bytes_of(&g));
        }

        let att = |view, load| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })
        };
        let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[att(&t.col, clear), att(&t.nrm, clear)],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.dep,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            rp.set_pipeline(&self.mesh_p);
            rp.set_bind_group(0, &v.bg0, &[0]);
            rp.set_vertex_buffer(0, v.vbuf.slice(..));
            rp.set_vertex_buffer(1, v.inst.slice(..));
            rp.set_index_buffer(v.ibuf.slice(..), wgpu::IndexFormat::Uint32);
            let mut first = 0u32;
            for (id, group) in groups.iter().enumerate() {
                let n = group.len() as u32;
                if n > 0 {
                    let m = lib.meshes[id];
                    rp.draw_indexed(m.first..m.first + m.count, 0, first..first + n);
                    first += n;
                }
            }
            if !pictures.is_empty() {
                rp.set_pipeline(&self.picture_p);
                rp.set_vertex_buffer(0, v.panels.slice(..));
                for (i, p) in (0..).zip(pictures) {
                    let bg = if p.picture.uid == Shown::INNER { inner } else { v.textures.get(&p.picture.uid) };
                    let Some(bg) = bg else { continue };
                    rp.set_bind_group(1, bg, &[]);
                    rp.draw(0..6, i..i + 1);
                }
            }
        }
        // Each path tracing pass goes out in strips as separate submissions, so a GPU that
        // is nowhere near a 5090 gets slow instead of getting reset by the Windows watchdog.
        let strips = if q.passes > 2 { 4 } else { 1 };
        for p in 0..q.passes {
            for s in 0..strips {
                {
                    let load = if p == 0 && s == 0 { clear } else { wgpu::LoadOp::Load };
                    let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        color_attachments: &[att(&t.hdr, load)],
                        ..Default::default()
                    });
                    let (y0, y1) = (t.size.1 * s / strips, t.size.1 * (s + 1) / strips);
                    if y1 > y0 {
                        rp.set_scissor_rect(0, y0, t.size.0, y1 - y0);
                        rp.set_pipeline(&self.light_p);
                        rp.set_bind_group(0, &v.bg0, &[p * SLOT as u32]);
                        rp.set_bind_group(1, &t.bg_light, &[]);
                        rp.draw(0..3, 0..1);
                    }
                }
                if strips > 1 {
                    let done = std::mem::replace(&mut enc, self.device.create_command_encoder(&Default::default()));
                    self.queue.submit([done.finish()]);
                }
            }
        }
        let out = out.unwrap_or_else(|| &v.framed.as_ref().unwrap().1);
        for (view, pipe, bg) in [
            (&t.b1, &self.bright_p, &t.bg_bright),
            (&t.b2, &self.h_p, &t.bg_h),
            (&t.b1, &self.v_p, &t.bg_v),
            (out, &self.post_p, &t.bg_post),
        ] {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[att(view, clear)],
                ..Default::default()
            });
            rp.set_pipeline(pipe);
            rp.set_bind_group(0, &v.bg0, &[0]);
            rp.set_bind_group(1, bg, &[]);
            rp.draw(0..3, 0..1);
        }
        self.queue.submit([enc.finish()]);
    }
}

/// The same pixels at half the size, for looking at from far away.
fn halve(px: &[u8], w: usize, h: usize) -> Vec<u8> {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        let (a, b) = (&px[y * 2 * w * 4..], &px[(y * 2 + 1).min(h - 1) * w * 4..]);
        for x in 0..nw {
            let (l, r) = (x * 8, (x * 2 + 1).min(w - 1) * 4);
            out.extend((0..4).map(|k| ((a[l + k] as u32 + a[r + k] as u32 + b[l + k] as u32 + b[r + k] as u32 + 2) / 4) as u8));
        }
    }
    out
}

/// Somewhere to render when there is no window, and a way to get the pixels back.
pub struct Offscreen {
    tex: wgpu::Texture,
    pub view: wgpu::TextureView,
    buf: wgpu::Buffer,
    w: u32,
    stride: u32,
}

impl Offscreen {
    pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

    pub fn new(gpu: &Gpu, w: u32, h: u32) -> Self {
        let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Self::FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let stride = (w * 4).div_ceil(256) * 256;
        let buf = buffer(&gpu.device, (stride * h) as u64, wgpu::BufferUsages::MAP_READ);
        Offscreen { view: tex.create_view(&Default::default()), tex, buf, w, stride }
    }

    /// Tightly packed RGBA. Waits for the GPU to finish.
    pub fn read(&self, gpu: &Gpu) -> Vec<u8> {
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            self.tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.stride), rows_per_image: None },
            },
            self.tex.size(),
        );
        gpu.queue.submit([enc.finish()]);
        self.buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        gpu.device.poll(wgpu::Maintain::Wait);
        let mut px = Vec::with_capacity((self.w * 4 * self.tex.height()) as usize);
        for row in self.buf.slice(..).get_mapped_range().chunks(self.stride as usize).take(self.tex.height() as usize) {
            px.extend_from_slice(&row[..self.w as usize * 4]);
        }
        self.buf.unmap();
        px
    }
}
