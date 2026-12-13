//! Rendu hors écran avec la carte graphique, ou à défaut le moteur logiciel du système.
//!
//! Une image transparente est dessinée avec des bords lissés (MSAA 4x), puis relue pour être
//! posée sur le dessin à plat.

use std::{
    future::Future,
    pin::pin,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, PoisonError,
    },
    task::{Context, Poll, Waker},
};

use wgpu::util::DeviceExt;

use super::mesh::Mesh;
use crate::{Error, Result};

pub type Mat4 = [[f32; 4]; 4];

const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;

/// Les cibles sont gardées d'une image à l'autre : leur taille va par paliers.
const STEP: u32 = 64;
const SPARE: usize = 16;

/// Choix de la carte, pour les essais : `software` ou `none`.
const CHOICE: &str = "KADRA_GPU";

pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    name: String,

    solid: wgpu::RenderPipeline,
    shade: wgpu::RenderPipeline,
    items: wgpu::BindGroupLayout,
    pictures: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    blank: wgpu::BindGroup,

    targets: Mutex<Vec<Target>>,

    /// La carte a refusé un travail ou a disparu : il faut la redemander.
    broken: Arc<AtomicBool>,
}

/// Image où dessiner, et de quoi la relire.
struct Target {
    size: (u32, u32),
    smooth: wgpu::TextureView,
    depth: wgpu::TextureView,
    plain: wgpu::Texture,
    plain_view: wgpu::TextureView,
    out: wgpu::Buffer,
}

/// Image envoyée à la carte.
pub struct Picture(wgpu::BindGroup);

/// Forme envoyée à la carte.
pub struct Shape {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    pub mesh: Mesh,
}

/// Réglages d'un morceau, dans l'ordre du shader.
#[derive(Debug, Clone, Copy)]
pub struct Item {
    pub clip: Mat4,
    pub model: Mat4,
    pub eye: [f32; 4],
    pub light: [f32; 4],
    pub color: [f32; 4],
    pub finish: [f32; 4],
    pub extra: [f32; 4],
    pub span: [f32; 4],
}

/// Morceau d'une forme à dessiner.
pub struct Part<'a> {
    pub shape: &'a Shape,
    pub range: std::ops::Range<u32>,
    pub picture: Option<&'a Picture>,
    pub item: Item,
}

impl Item {
    fn bytes(&self) -> Vec<u8> {
        let matrices = self.clip.iter().chain(&self.model);
        let rest = [
            &self.eye,
            &self.light,
            &self.color,
            &self.finish,
            &self.extra,
            &self.span,
        ];
        matrices
            .chain(rest)
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect()
    }
}

/// Sur un ordinateur, `wgpu` répond tout de suite : pas besoin d'un exécuteur.
fn wait<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
        std::thread::yield_now();
    }
}

fn failed(error: impl std::fmt::Display) -> Error {
    Error::invalid(format!("le dessin en volume a échoué : {error}"))
}

impl Gpu {
    /// La même pour toutes les scènes : la préparer prend du temps.
    pub fn shared() -> Result<Arc<Self>> {
        static SHARED: Mutex<Option<Arc<Gpu>>> = Mutex::new(None);

        let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(gpu) = shared.as_ref().filter(|gpu| !gpu.is_broken()) {
            return Ok(gpu.clone());
        }

        let choice = std::env::var(CHOICE).unwrap_or_default();
        let gpu = Arc::new(Self::open(&choice)?);
        tracing::info!("dessin en volume : {}", gpu.name);
        *shared = Some(gpu.clone());
        Ok(gpu)
    }

    /// La carte graphique, sinon le moteur logiciel du système.
    pub fn open(choice: &str) -> Result<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let ask = |software: bool| {
            wait(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: software,
                ..wgpu::RequestAdapterOptions::default()
            }))
            .ok()
        };
        let adapter = match choice {
            "none" => None,
            "software" => ask(true),
            _ => ask(false).or_else(|| ask(true)),
        };
        let Some(adapter) = adapter else {
            return Err(Error::invalid(
                "cet ordinateur ne peut pas dessiner en volume : utilise les mêmes éléments à \
                 plat avec transform3d",
            ));
        };

        let (device, queue) = wait(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("kadra"),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..wgpu::DeviceDescriptor::default()
        }))
        .map_err(failed)?;

        let broken = Arc::new(AtomicBool::new(false));
        let mark = broken.clone();
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            tracing::error!("carte graphique : {error}");
            mark.store(true, Ordering::Relaxed);
        }));
        let mark = broken.clone();
        device.set_device_lost_callback(move |_, reason| {
            tracing::warn!("carte graphique perdue : {reason}");
            mark.store(true, Ordering::Relaxed);
        });

        Ok(Self::prepare(
            device,
            queue,
            adapter.get_info().name,
            broken,
        ))
    }

    fn prepare(
        device: wgpu::Device,
        queue: wgpu::Queue,
        name: String,
        broken: Arc<AtomicBool>,
    ) -> Self {
        let items = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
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
        let pictures = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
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

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            // Une face presque de chant reste lisible.
            anisotropy_clamp: 16,
            ..wgpu::SamplerDescriptor::default()
        });

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("solid"),
            source: wgpu::ShaderSource::Wgsl(include_str!("solid.wgsl").into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&items), Some(&pictures)],
            ..wgpu::PipelineLayoutDescriptor::default()
        });
        let pipeline = |entry: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("place"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: 24,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    // L'écran a son y vers le haut, la scène vers le bas.
                    front_face: wgpu::FrontFace::Cw,
                    cull_mode: Some(wgpu::Face::Back),
                    ..wgpu::PrimitiveState::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: SAMPLES,
                    ..wgpu::MultisampleState::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: COLOR,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let (solid, shade) = (pipeline("paint"), pipeline("shade"));

        let blank = picture(&device, &queue, &pictures, &sampler, &[0; 4], (1, 1));
        Self {
            solid,
            shade,
            items,
            sampler,
            blank,
            pictures,
            targets: Mutex::default(),
            broken,
            name,
            device,
            queue,
        }
    }

    fn is_broken(&self) -> bool {
        self.broken.load(Ordering::Relaxed)
    }

    /// `pixels` : RGBA prémultiplié.
    pub fn picture(&self, pixels: &[u8], size: (u32, u32)) -> Picture {
        Picture(picture(
            &self.device,
            &self.queue,
            &self.pictures,
            &self.sampler,
            pixels,
            size,
        ))
    }

    pub fn shape(&self, mesh: Mesh) -> Shape {
        let vertices: Vec<u8> = mesh
            .vertices
            .iter()
            .flat_map(|v| v.position.into_iter().chain(v.normal))
            .flat_map(f32::to_le_bytes)
            .collect();
        let indices: Vec<u8> = mesh.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let buffer = |contents: &[u8], usage| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: None,
                    contents,
                    usage,
                })
        };

        Shape {
            vertices: buffer(&vertices, wgpu::BufferUsages::VERTEX),
            indices: buffer(&indices, wgpu::BufferUsages::INDEX),
            mesh,
        }
    }

    /// Dessine sur du vide ; retourne les pixels, RGBA prémultiplié. `shade` : en silhouette.
    pub fn draw(&self, size: (u32, u32), parts: &[Part], shade: bool) -> Result<Vec<u8>> {
        let target = self.target(size);

        let groups: Vec<wgpu::BindGroup> = parts
            .iter()
            .map(|part| {
                let buffer = self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: None,
                        contents: &part.item.bytes(),
                        usage: wgpu::BufferUsages::UNIFORM,
                    });
                self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &self.items,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: buffer.as_entire_binding(),
                    }],
                })
            })
            .collect();

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.smooth,
                    depth_slice: None,
                    resolve_target: Some(&target.plain_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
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
                ..wgpu::RenderPassDescriptor::default()
            });
            // La cible peut être plus grande que l'image demandée.
            pass.set_viewport(0.0, 0.0, size.0 as f32, size.1 as f32, 0.0, 1.0);
            pass.set_scissor_rect(0, 0, size.0, size.1);
            pass.set_pipeline(if shade { &self.shade } else { &self.solid });

            for (part, group) in parts.iter().zip(&groups) {
                pass.set_bind_group(0, group, &[]);
                pass.set_bind_group(1, part.picture.map_or(&self.blank, |p| &p.0), &[]);
                pass.set_vertex_buffer(0, part.shape.vertices.slice(..));
                pass.set_index_buffer(part.shape.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(part.range.clone(), 0, 0..1);
            }
        }

        let stride = target.size.0 * 4;
        encoder.copy_texture_to_buffer(
            target.plain.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &target.out,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            extent(size),
        );
        let sent = self.queue.submit([encoder.finish()]);

        let pixels = self.read(&target, size, sent)?;
        self.keep(target);
        Ok(pixels)
    }

    fn read(
        &self,
        target: &Target,
        size: (u32, u32),
        sent: Option<wgpu::SubmissionIndex>,
    ) -> Result<Vec<u8>> {
        let stride = u64::from(target.size.0 * 4);
        let used = stride * u64::from(size.1);
        let (done, ready) = mpsc::channel();
        target
            .out
            .map_async(wgpu::MapMode::Read, ..used, move |result| {
                let _ = done.send(result);
            });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: sent,
                timeout: None,
            })
            .map_err(failed)?;
        ready.recv().map_err(failed)?.map_err(failed)?;
        if self.is_broken() {
            return Err(Error::invalid("la carte graphique ne répond plus"));
        }

        let mut pixels = Vec::with_capacity((size.0 * size.1 * 4) as usize);
        {
            let mapped = target.out.get_mapped_range(..used).map_err(failed)?;
            for row in mapped.chunks_exact(stride as usize) {
                pixels.extend_from_slice(&row[..size.0 as usize * 4]);
            }
        }
        target.out.unmap();
        Ok(pixels)
    }

    fn target(&self, size: (u32, u32)) -> Target {
        let size = (size.0.next_multiple_of(STEP), size.1.next_multiple_of(STEP));
        let mut spare = self.targets.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(index) = spare.iter().position(|target| target.size == size) {
            return spare.swap_remove(index);
        }
        drop(spare);

        let texture = |format, sample_count, usage| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: extent(size),
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let plain = texture(COLOR, 1, drawn | wgpu::TextureUsages::COPY_SRC);

        Target {
            size,
            smooth: view(&texture(COLOR, SAMPLES, drawn)),
            depth: view(&texture(DEPTH, SAMPLES, drawn)),
            plain_view: view(&plain),
            plain,
            out: self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(size.0) * u64::from(size.1) * 4,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }),
        }
    }

    fn keep(&self, target: Target) {
        let mut spare = self.targets.lock().unwrap_or_else(PoisonError::into_inner);
        if spare.len() >= SPARE {
            spare.remove(0);
        }
        spare.push(target);
    }
}

fn extent(size: (u32, u32)) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: size.0,
        height: size.1,
        depth_or_array_layers: 1,
    }
}

/// Envoie une image et ses réductions : vue de loin, elle ne scintille pas.
fn picture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    pixels: &[u8],
    size: (u32, u32),
) -> wgpu::BindGroup {
    let mut data = pixels.to_vec();
    let (mut level, mut from) = (size, 0);
    let mut levels = 1;
    while level != (1, 1) {
        let smaller = halved(&data[from..], level);
        from = data.len();
        data.extend(smaller);
        level = ((level.0 / 2).max(1), (level.1 / 2).max(1));
        levels += 1;
    }

    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: None,
            size: extent(size),
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &data,
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

/// Image deux fois plus petite : chaque pixel est la moyenne de quatre.
pub fn halved(pixels: &[u8], (width, height): (u32, u32)) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let (half_w, half_h) = ((w / 2).max(1), (h / 2).max(1));
    let mut small = Vec::with_capacity(half_w * half_h * 4);

    for y in 0..half_h {
        let rows = [(2 * y).min(h - 1), (2 * y + 1).min(h - 1)].map(|y| &pixels[y * w * 4..]);
        for x in 0..half_w {
            let (a, b) = ((2 * x).min(w - 1) * 4, (2 * x + 1).min(w - 1) * 4);
            for c in 0..4 {
                let sum: u32 = rows
                    .iter()
                    .map(|row| u32::from(row[a + c]) + u32::from(row[b + c]))
                    .sum();
                small.push(((sum + 2) / 4) as u8);
            }
        }
    }
    small
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_shrink_evenly() {
        let pixels: Vec<u8> = [0, 100, 200, 100]
            .into_iter()
            .flat_map(|v| [v, v, v, 255])
            .collect();
        assert_eq!(halved(&pixels, (2, 2)), [100, 100, 100, 255]);
        assert_eq!(halved(&pixels, (4, 1)).len(), 8);
        assert_eq!(halved(&pixels, (1, 4)).len(), 8);
    }

    #[test]
    fn without_a_card_the_message_says_what_to_do() {
        let Err(error) = Gpu::open("none") else {
            panic!("aucune carte demandée");
        };
        assert!(error.to_string().contains("transform3d"), "{error}");
    }
}
