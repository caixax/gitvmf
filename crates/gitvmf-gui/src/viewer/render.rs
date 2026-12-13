//! Draws the 3D scene with wgpu. The scene is rendered into a texture of
//! its own (with multisampling and a depth buffer), which is then copied
//! into the egui frame where the viewport is. This works the same in the
//! window and in offscreen test rendering, whatever egui's own frame has.

use std::sync::Arc;

use eframe::egui;
use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, RenderState, ScreenDescriptor};
use eframe::wgpu;
use gitvmf_core::scene::{Scene, Status};

const SAMPLES: u32 = 4;
const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Bytes per vertex: position, normal, color, object index.
const VERTEX_SIZE: usize = 32;
/// Bytes of the uniform block.
const UNIFORM_SIZE: usize = 96;

const SHADER: &str = r#"
struct Uniforms {
    view_proj: mat4x4<f32>,
    light: vec4<f32>,
    selected: vec4<u32>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) object: u32,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) object: u32,
};

@vertex
fn vs_main(v: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip = u.view_proj * vec4<f32>(v.position, 1.0);
    out.normal = v.normal;
    out.color = v.color;
    out.object = v.object;
    return out;
}

@fragment
fn fs_main(v: VertexOut) -> @location(0) vec4<f32> {
    let n = normalize(v.normal);
    let lit = abs(dot(n, normalize(u.light.xyz)));
    let shade = 0.45 + 0.4 * lit + 0.15 * abs(n.z);
    var color = v.color.rgb * shade;
    var alpha = v.color.a;
    if (v.object == u.selected.x) {
        color = mix(color, vec3<f32>(1.0, 1.0, 1.0), 0.45);
        alpha = max(alpha, 0.85);
    }
    return vec4<f32>(color, alpha);
}

struct BlitOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_blit(@builtin(vertex_index) index: u32) -> BlitOut {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: BlitOut;
    out.clip = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    return out;
}

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var picture_sampler: sampler;

@fragment
fn fs_blit(v: BlitOut) -> @location(0) vec4<f32> {
    return textureSample(picture, picture_sampler, v.uv);
}

@fragment
fn fs_blit_srgb(v: BlitOut) -> @location(0) vec4<f32> {
    let c = textureSample(picture, picture_sampler, v.uv);
    return vec4<f32>(pow(c.rgb, vec3<f32>(2.2)), c.a);
}
"#;

/// A scene turned into vertices, ready to upload.
pub struct Mesh {
    /// Changes when the scene changes, so the buffer is uploaded again.
    pub generation: u64,
    bytes: Vec<u8>,
    /// Vertices of changed objects, drawn solid, at the start.
    solid: u32,
    /// Vertices of where moved objects were, drawn see-through, next.
    before: u32,
    /// Vertices of unchanged objects, drawn see-through, last.
    ghost: u32,
}

impl Mesh {
    pub fn new(scene: &Scene, generation: u64) -> Mesh {
        let mut bytes = Vec::with_capacity(scene.triangles.len() * 3 * VERTEX_SIZE);
        let (mut solid, mut before) = (0, 0);
        for triangle in &scene.triangles {
            let status = scene.objects[triangle.object].status;
            let color = color(status);
            match status {
                Status::Unchanged => {}
                Status::Before => before += 3,
                _ => solid += 3,
            }
            for corner in triangle.corners {
                for value in corner.iter().chain(&triangle.normal) {
                    bytes.extend(value.to_le_bytes());
                }
                bytes.extend(color);
                bytes.extend((triangle.object as u32).to_le_bytes());
            }
        }
        let total = (bytes.len() / VERTEX_SIZE) as u32;
        Mesh {
            generation,
            bytes,
            solid,
            before,
            ghost: total - solid - before,
        }
    }
}

/// The color of a status, as RGBA bytes.
pub fn color(status: Status) -> [u8; 4] {
    match status {
        Status::Added => [63, 185, 80, 255],
        Status::Removed => [229, 72, 77, 255],
        Status::Modified => [222, 166, 40, 255],
        Status::Before => [222, 166, 40, 64],
        Status::Unchanged => [150, 158, 170, 46],
    }
}

/// What one frame of the viewport needs.
pub struct Frame {
    pub mesh: Arc<Mesh>,
    pub view_proj: [[f32; 4]; 4],
    pub light: [f32; 3],
    pub selected: Option<usize>,
    pub show_unchanged: bool,
    pub background: egui::Color32,
    pub rect: egui::Rect,
}

struct Target {
    size: [u32; 2],
    color: wgpu::TextureView,
    resolved: wgpu::TextureView,
    depth: wgpu::TextureView,
    blit: wgpu::BindGroup,
}

struct Resources {
    solid: wgpu::RenderPipeline,
    ghost: wgpu::RenderPipeline,
    blit: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    uniform_group: wgpu::BindGroup,
    blit_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    vertices: Option<(u64, wgpu::Buffer)>,
    target: Option<Target>,
}

/// Prepares the pipelines once, when the window is created.
pub fn install(render_state: &RenderState) {
    let device = &render_state.device;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("gitvmf viewer"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("gitvmf viewer uniforms"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gitvmf viewer uniforms"),
        size: UNIFORM_SIZE as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let uniform_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("gitvmf viewer uniforms"),
        layout: &uniform_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: uniforms.as_entire_binding(),
        }],
    });
    let scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("gitvmf viewer"),
        bind_group_layouts: &[Some(&uniform_layout)],
        immediate_size: 0,
    });
    let attributes = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x3,
        2 => Unorm8x4,
        3 => Uint32
    ];
    let scene_pipeline = |label: &str, depth_write: bool, blend: Option<wgpu::BlendState>| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&scene_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: VERTEX_SIZE as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(depth_write),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: SAMPLES,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let solid = scene_pipeline("gitvmf viewer solid", true, None);
    let ghost = scene_pipeline(
        "gitvmf viewer ghost",
        false,
        Some(wgpu::BlendState::ALPHA_BLENDING),
    );

    let blit_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("gitvmf viewer picture"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let blit_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("gitvmf viewer picture"),
        bind_group_layouts: &[Some(&blit_layout)],
        immediate_size: 0,
    });
    let blit = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("gitvmf viewer picture"),
        layout: Some(&blit_pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_blit"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some(if render_state.target_format.is_srgb() {
                "fs_blit_srgb"
            } else {
                "fs_blit"
            }),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: render_state.target_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("gitvmf viewer picture"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    render_state
        .renderer
        .write()
        .callback_resources
        .insert(Resources {
            solid,
            ghost,
            blit,
            uniforms,
            uniform_group,
            blit_layout,
            sampler,
            vertices: None,
            target: None,
        });
}

/// Adds the viewport to the painter.
pub fn paint(ui: &egui::Ui, frame: Frame) {
    let rect = frame.rect;
    ui.painter()
        .add(egui_wgpu::Callback::new_paint_callback(rect, frame));
}

impl Resources {
    fn ensure_target(&mut self, device: &wgpu::Device, size: [u32; 2]) {
        if self
            .target
            .as_ref()
            .is_none_or(|target| target.size != size)
        {
            let texture = |format, samples, usage| {
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some("gitvmf viewer"),
                        size: wgpu::Extent3d {
                            width: size[0],
                            height: size[1],
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: samples,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            };
            let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
            let resolved = texture(
                COLOR_FORMAT,
                1,
                attachment | wgpu::TextureUsages::TEXTURE_BINDING,
            );
            let blit = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("gitvmf viewer picture"),
                layout: &self.blit_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&resolved),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.target = Some(Target {
                size,
                color: texture(COLOR_FORMAT, SAMPLES, attachment),
                resolved,
                depth: texture(DEPTH_FORMAT, SAMPLES, attachment),
                blit,
            });
        }
    }
}

impl CallbackTrait for Frame {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(resources) = resources.get_mut::<Resources>() else {
            return Vec::new();
        };
        let size = [
            ((self.rect.width() * screen.pixels_per_point).round() as u32).max(1),
            ((self.rect.height() * screen.pixels_per_point).round() as u32).max(1),
        ];
        if resources
            .vertices
            .as_ref()
            .is_none_or(|(generation, _)| *generation != self.mesh.generation)
        {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("gitvmf viewer scene"),
                size: (self.mesh.bytes.len() as u64).max(VERTEX_SIZE as u64),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, &self.mesh.bytes);
            resources.vertices = Some((self.mesh.generation, buffer));
        }
        let mut uniforms = Vec::with_capacity(UNIFORM_SIZE);
        for column in self.view_proj {
            for value in column {
                uniforms.extend(value.to_le_bytes());
            }
        }
        for value in self.light.iter().chain(&[0.0]) {
            uniforms.extend(value.to_le_bytes());
        }
        let selected = self.selected.map_or(u32::MAX, |index| index as u32);
        for value in [selected, 0, 0, 0] {
            uniforms.extend(value.to_le_bytes());
        }
        queue.write_buffer(&resources.uniforms, 0, &uniforms);

        resources.ensure_target(device, size);
        let (Some(target), Some((_, vertices))) =
            (resources.target.as_ref(), resources.vertices.as_ref())
        else {
            return Vec::new();
        };
        let [r, g, b, _] = self.background.to_normalized_gamma_f32();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("gitvmf viewer"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.color,
                depth_slice: None,
                resolve_target: Some(&target.resolved),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: f64::from(r),
                        g: f64::from(g),
                        b: f64::from(b),
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &resources.uniform_group, &[]);
        pass.set_vertex_buffer(0, vertices.slice(..));
        if self.mesh.solid > 0 {
            pass.set_pipeline(&resources.solid);
            pass.draw(0..self.mesh.solid, 0..1);
        }
        let see_through = self.mesh.solid + self.mesh.before;
        if self.mesh.before > 0 {
            pass.set_pipeline(&resources.ghost);
            pass.draw(self.mesh.solid..see_through, 0..1);
        }
        if self.show_unchanged && self.mesh.ghost > 0 {
            pass.set_pipeline(&resources.ghost);
            pass.draw(see_through..see_through + self.mesh.ghost, 0..1);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        resources: &CallbackResources,
    ) {
        let Some(resources) = resources.get::<Resources>() else {
            return;
        };
        let Some(target) = &resources.target else {
            return;
        };
        render_pass.set_pipeline(&resources.blit);
        render_pass.set_bind_group(0, &target.blit, &[]);
        render_pass.draw(0..3, 0..1);
    }
}
