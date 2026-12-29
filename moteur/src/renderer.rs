//! Rendu : dessine la liste de `Sprite` avec wgpu, en WebGPU ou, à défaut, en WebGL 2.
//! Le même code servira plus tard au navigateur natif (ADR-010).

use crate::detail;
use crate::navigation::Sprite;
use crate::scene::{Piece, Place};
use crate::sky;
use crate::solid::{Camera, Mesh, Paint, Vec3, Vertex, NO_IMAGE};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::HtmlCanvasElement;

mod stage;
pub use stage::Guest;
use stage::Stage;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    position: [f32; 2],
    radius: f32,
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    aspect: f32,
    time: f32,
    reserve: [f32; 2],
}

/// Ce que `solid.wgsl` lit pour chaque image : la caméra et les lumières.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Frame {
    view_projection: [[f32; 4]; 4],
    eye: [f32; 4],
    sun: [f32; 4],
    sun_color: [f32; 4],
    rays: [[f32; 4]; 3],
    matter: [f32; 4],
    tint: [f32; 4],
}

/// Les triangles qui portent les mêmes images : ils se dessinent ensemble.
struct Part {
    range: std::ops::Range<u32>,
    worn: [u8; 3],
    images: wgpu::BindGroup,
}

/// Un objet sur la carte graphique, avec tous ses niveaux de détail.
struct Object {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Pour chaque niveau, une part par groupe d'images.
    levels: Vec<Vec<Part>>,
    /// Ses images sont prêtes ; sinon, sa matière unie.
    painted: bool,
    /// Ce qu'il occupe dans la mémoire de la carte graphique, en octets : sa forme, ses images.
    shape: u64,
    images: u64,
}

/// La caméra et les lumières d'un dessin.
struct Lens {
    frame: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

/// L'étape des objets pleins (ADR-049, § 4), fabriquée seulement quand un objet est posé : une page
/// de points n'en paie rien, et se dessine exactement comme avant.
struct Solids {
    pipeline: wgpu::RenderPipeline,
    /// Pendant le passage d'un niveau au suivant.
    passing: wgpu::RenderPipeline,
    /// Le ciel, derrière l'objet ; puis par-dessus, quand l'objet s'efface au loin.
    behind: wgpu::RenderPipeline,
    veil: wgpu::RenderPipeline,
    /// Dans la matière, quand elle se traverse : ses parois, puis ses points.
    inside: Option<[wgpu::RenderPipeline; 2]>,
    images_layout: wgpu::BindGroupLayout,
    lens_layout: wgpu::BindGroupLayout,
    /// Ce qu'on voit ; le niveau qui s'en va ; la petite image des points.
    lenses: [Lens; 3],
    object: Object,
    /// Le même objet, plus riche ou plus léger, en attendant ses images.
    next: Option<Object>,
    /// Celui qu'il vient de remplacer, le temps du passage de l'un à l'autre.
    old: Option<Object>,
    /// L'image avant qu'elle soit lissée, et sa profondeur, à la taille de la zone de dessin.
    screen: Screen,
    far: FarPoints,
    /// Les objets posés autour de celui-ci, quand c'est une pièce.
    stage: Option<Stage>,
}

const ATTRIBUTES: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x2, 4 => Float32x2, 5 => Uint8x4];

/// Les bords sont lisses : chaque pixel de l'écran est la moyenne de quatre échantillons.
const SAMPLES: u32 = 4;
const SMOOTH: wgpu::MultisampleState = wgpu::MultisampleState { count: SAMPLES, mask: !0, alpha_to_coverage_enabled: false };

struct Screen {
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
}

/// L'objet au loin, en points (`far.wgsl`).
struct FarPoints {
    small_pipeline: wgpu::RenderPipeline,
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    small: wgpu::TextureView,
    depth: wgpu::TextureView,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FarUniforms {
    square: [f32; 2],
    least: f32,
    encode: f32,
    grids: [[f32; 2]; 2],
    side: [f32; 4],
}

/// Ce qu'on montre d'un objet à cette image.
pub struct Look {
    pub level: usize,
    /// Le niveau qui s'en va, et où en est le passage, de 0 à 1.
    pub leaving: Option<(usize, f32)>,
    pub far: detail::Far,
    /// La demi-hauteur de l'écran, en pixels de la page.
    pub half_height: f32,
    /// De tout près, la matière se montre en points (`detail::grain`).
    pub grain: bool,
    /// L'œil est dans la matière.
    pub inside: Option<Inside>,
    /// Les objets d'une scène, le côté de l'image de leurs ombres, et celui qui la visite.
    pub scene: Option<(Vec<Piece>, u32, Guest)>,
}

/// La matière vue du dedans (ADR-124).
pub struct Inside {
    /// La couleur de l'endroit où l'on est entré, et sa place sur les images.
    pub skin: (Vec3, Paint),
    /// Ce qui sépare deux points, en mètres, et combien on en dessine dans chaque sens.
    pub apart: f32,
    pub beads: u32,
}

/// Quatre points de la petite image par point de la grille la plus fine, dans chaque sens : les
/// barreaux fins ne clignotent pas.
const FINE: u32 = 4;
const SMALL: u32 = detail::GRID_MAX * FINE;
const SMALL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Présente partout, en WebGPU comme en WebGL 2.
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;

/// Assez pour une mosaïque : un écran de 4 K découpé en points de 6 pixels.
const INSTANCES_MAX: u64 = 262_144;

pub struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    instances: wgpu::Buffer,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    solids: Option<Solids>,
    /// L'appareil sait additionner dans une image de nombres : la lumière du ciel se calcule (`stage.rs`).
    adds: bool,
    pub backend: &'static str,
}

/// Les trois familles d'images compressées : téléphones (ETC2, ASTC) et ordinateurs (BC).
const COMPRESSED: wgpu::Features = wgpu::Features::TEXTURE_COMPRESSION_ETC2.union(wgpu::Features::TEXTURE_COMPRESSION_BC).union(wgpu::Features::TEXTURE_COMPRESSION_ASTC);

/// Les formats d'images possibles, du meilleur au dernier recours : la couleur, le relief, la surface.
/// ETC2 d'abord : les images y passent sans perte, et la moitié moins lourdes. `rgba`, sans
/// compression, marche partout.
fn image_formats(name: &str) -> Option<(wgpu::Features, [wgpu::TextureFormat; 3])> {
    use wgpu::{AstcBlock, AstcChannel, Features, TextureFormat};
    let astc = |channel| TextureFormat::Astc { block: AstcBlock::B4x4, channel };
    Some(match name {
        "etc2" => (Features::TEXTURE_COMPRESSION_ETC2, [TextureFormat::Etc2Rgb8UnormSrgb, TextureFormat::Etc2Rgba8Unorm, TextureFormat::Etc2Rgb8Unorm]),
        "bc" => (Features::TEXTURE_COMPRESSION_BC, [TextureFormat::Bc7RgbaUnormSrgb, TextureFormat::Bc7RgbaUnorm, TextureFormat::Bc7RgbaUnorm]),
        "astc" => (Features::TEXTURE_COMPRESSION_ASTC, [astc(AstcChannel::UnormSrgb), astc(AstcChannel::Unorm), astc(AstcChannel::Unorm)]),
        "rgba" => (Features::empty(), [TextureFormat::Rgba8UnormSrgb, TextureFormat::Rgba8Unorm, TextureFormat::Rgba8Unorm]),
        _ => return None,
    })
}

impl Solids {
    fn exchange(&mut self) {
        if let Some(next) = self.next.take() {
            self.old = Some(std::mem::replace(&mut self.object, next));
        }
    }
}

impl Renderer {
    /// Essaie WebGPU, puis WebGL 2. Rend aussi la zone de dessin réellement utilisée : une
    /// zone qui a reçu un contexte WebGPU ne peut plus en recevoir un autre, le repli en
    /// crée donc une neuve à la même place.
    pub async fn new_one(canvas: HtmlCanvasElement) -> Result<(Renderer, HtmlCanvasElement), JsValue> {
        let mut canvas = canvas;
        let mut last_error = String::from("aucune carte graphique accessible");
        // Pour mesurer le mode de secours sur un appareil qui a WebGPU : la page pose
        // `window.__holoWithoutWebGPU` (adresse en « ?webgl »), et l'on passe directement à WebGL 2.
        let without_webgpu = web_sys::window()
            .and_then(|window| js_sys::Reflect::get(&window, &JsValue::from_str("__holoWithoutWebGPU")).ok())
            .is_some_and(|value| value.is_truthy());
        for (backends, name) in [(wgpu::Backends::BROWSER_WEBGPU, "WebGPU"), (wgpu::Backends::GL, "WebGL 2")] {
            if without_webgpu && name == "WebGPU" {
                continue;
            }
            match Renderer::with(backends, canvas.clone()).await {
                Ok(renderer) => return Ok((renderer, canvas)),
                Err(e) => {
                    web_sys::console::warn_1(&JsValue::from_str(&format!("{name} indisponible : {e}")));
                    last_error = format!("{name} : {e}");
                    let fresh: HtmlCanvasElement = canvas.clone_node()?.dyn_into()?;
                    canvas.replace_with_with_node_1(&fresh)?;
                    canvas = fresh;
                }
            }
        }
        Err(JsValue::from_str(&format!("ni WebGPU ni WebGL 2 ne sont utilisables ({last_error})")))
    }

    async fn with(backends: wgpu::Backends, canvas: HtmlCanvasElement) -> Result<Renderer, String> {
        let width = canvas.width().max(1);
        let height = canvas.height().max(1);

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends, ..Default::default() });
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|e| format!("surface : {e}"))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| String::from("aucun adaptateur"))?;
        let backend = match adapter.get_info().backend {
            wgpu::Backend::BrowserWebGpu => "WebGPU",
            wgpu::Backend::Gl => "WebGL 2",
            _ => "autre",
        };
        // Les limites ordinaires, ou celles de l'appareil s'il offre moins : une seule limite trop haute
        // fait refuser tout le dessin, même si le moteur ne s'en sert pas. Il ne dessine que dans une
        // surface à la fois ; WebGL 2 n'en garantit que quatre, et wgpu en demande huit.
        let real = adapter.limits();
        let usual = if backend == "WebGL 2" { wgpu::Limits::downlevel_webgl2_defaults() } else { wgpu::Limits::default() }.using_resolution(real.clone());
        let limits = if usual.check_limits(&real) { usual } else { real };
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("holo"),
                    // Les images compressées que l'appareil sait lire ; aucune n'est nécessaire.
                    required_features: adapter.features() & COMPRESSED,
                    required_limits: limits,
                    memory_hints: wgpu::MemoryHints::Performance,
                },
                None,
            )
            .await
            .map_err(|e| format!("device : {e}"))?;

        let mut config = surface
            .get_default_config(&adapter, width, height)
            .ok_or_else(|| String::from("surface incompatible avec la carte graphique"))?;
        config.present_mode = wgpu::PresentMode::Fifo;
        surface.configure(&device, &config);

        let numbers = adapter.get_texture_format_features(wgpu::TextureFormat::Rgba16Float);
        let adds = numbers.allowed_usages.contains(wgpu::TextureUsages::RENDER_ATTACHMENT) && numbers.flags.contains(wgpu::TextureFormatFeatureFlags::BLENDABLE);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("points"),
            source: wgpu::ShaderSource::Wgsl(include_str!("renderer.wgsl").into()),
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("uniformes"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instances"),
            size: INSTANCES_MAX * std::mem::size_of::<Instance>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("uniformes"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("uniformes"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("points"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });
        const ATTRIBUTES: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32, 2 => Float32x4];
        let additive = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("points"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &ATTRIBUTES,
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState { color: additive, alpha: additive }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        Ok(Renderer { surface, device, queue, config, pipeline, instances, uniforms, bind_group, solids: None, adds, backend })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 && (width != self.config.width || height != self.config.height) {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
            let screen = self.solids.is_some().then(|| self.screen());
            if let (Some(solids), Some(screen)) = (self.solids.as_mut(), screen) {
                solids.screen = screen;
            }
        }
    }

    fn screen(&self) -> Screen {
        let view = |label, format| target(&self.device, label, self.config.width, self.config.height, format, SAMPLES);
        Screen { color: view("avant lissage", self.config.format), depth: view("profondeur", DEPTH) }
    }

    /// Pose un objet plein, à la place du précédent s'il y en avait un. `mesh` contient tous ses
    /// niveaux, à la suite ; `shapes` dit où chacun s'arrête ; `crossed` : sa matière se traverse.
    pub fn place_solid(&mut self, mesh: &Mesh, shapes: &[detail::Shape], crossed: bool) {
        if self.solids.is_none() {
            self.solids = Some(self.solid_step(mesh, shapes, crossed));
        } else if let Some(solids) = &self.solids {
            let object = self.object(mesh, shapes, &solids.images_layout);
            self.solids.as_mut().unwrap().next = Some(object);
        }
    }

    /// Pose une pièce : l'objet déjà là en est les murs et le sol. `glow` : la lumière qu'elle renvoie
    /// (`Room::glow`) ; `spots` : ses sommets (`scene::spots`) ; `shadows` : le côté de l'image des ombres.
    pub fn open_stage(&mut self, ball: (Vec3, f32), glow: Vec3, spots: Vec<[Vec3; 2]>, shadows: u32) {
        if let Some(solids) = self.solids.as_mut() {
            solids.stage = Some(Stage::new(&self.device, self.config.format, [&solids.lens_layout, &solids.images_layout], (ball, glow), spots, shadows, self.adds));
        }
    }

    /// Un objet de plus pour la pièce ; il reste à le poser. Rend son numéro.
    pub fn add_piece(&mut self, mesh: &Mesh, shapes: &[detail::Shape]) -> Option<usize> {
        let object = self.object(mesh, shapes, &self.solids.as_ref()?.images_layout);
        let objects = &mut self.solids.as_mut()?.stage.as_mut()?.objects;
        objects.push(object);
        Some(objects.len() - 1)
    }
    /// `mesh` : la forme de l'objet, pour la lumière qu'il reçoit ; rien pour un avatar, qui bouge.
    pub fn put_piece(&mut self, object: usize, mesh: Option<&Mesh>, place: Place) {
        if let Some(stage) = self.solids.as_mut().and_then(|solids| solids.stage.as_mut()) {
            stage.put(&self.device, object, mesh, place);
        }
    }

    /// Combien d'images encore avant que la lumière de la scène soit finie.
    pub fn unlit(&self) -> usize {
        self.solids.as_ref().and_then(|solids| solids.stage.as_ref()).map_or(0, Stage::unlit)
    }

    fn object(&self, mesh: &Mesh, shapes: &[detail::Shape], images_layout: &wgpu::BindGroupLayout) -> Object {
        use wgpu::util::DeviceExt;
        let device = &self.device;
        let buffer = |label, contents: &[u8], usage| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage });
        let worn = |triangle: &[u32]| {
            let [color, relief, surface, _] = mesh.vertices[triangle[0] as usize].paint.images;
            [color, relief, surface]
        };
        // En attendant les images, un point blanc, que rien ne lit.
        let blank = blank(device, &self.queue);
        let images = image_group(device, images_layout, [&blank; 3]);
        let mut sorted: Vec<u32> = Vec::with_capacity(mesh.indices.len());
        let mut rest = &mesh.indices[..];
        let levels = shapes.iter().map(|shape| {
            let (level, others) = rest.split_at(shape.triangles * 3);
            rest = others;
            // Rangés par images ; dans chaque part, leur ordre ne change pas.
            let mut triangles: Vec<&[u32]> = level.chunks_exact(3).collect();
            triangles.sort_by_key(|triangle| worn(triangle));
            let mut parts: Vec<Part> = Vec::new();
            for triangle in triangles {
                let (start, worn) = (sorted.len() as u32, worn(triangle));
                sorted.extend(triangle);
                match parts.last_mut() {
                    Some(part) if part.worn == worn => part.range.end = start + 3,
                    _ => parts.push(Part { range: start..start + 3, worn, images: images.clone() }),
                }
            }
            parts
        }).collect();
        Object {
            vertices: buffer("sommets", bytemuck::cast_slice(&mesh.vertices), wgpu::BufferUsages::VERTEX),
            indices: buffer("triangles", bytemuck::cast_slice(&sorted), wgpu::BufferUsages::INDEX),
            levels,
            painted: false,
            shape: (std::mem::size_of_val(&mesh.vertices[..]) + sorted.len() * 4) as u64,
            images: 0,
        }
    }

    /// Tout ce qu'il faut pour dessiner des objets pleins : fabriqué une fois, au premier.
    fn solid_step(&self, mesh: &Mesh, shapes: &[detail::Shape], crossed: bool) -> Solids {
        use wgpu::util::DeviceExt;
        let device = &self.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("objets pleins"), source: wgpu::ShaderSource::Wgsl(include_str!("solid.wgsl").into()) });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("caméra et lumières"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let sky = device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: Some("ciel"),
                size: wgpu::Extent3d { width: sky::WIDTH as u32, height: sky::HEIGHT as u32, depth_or_array_layers: sky::LAYERS as u32 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&sky::image().into_iter().map(sky::half).collect::<Vec<u16>>()),
        );
        let sky = sky.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        // Le ciel fait le tour en largeur ; en hauteur, il s'arrête au zénith et au sol.
        let smooth_sky = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ciel"),
            address_mode_u: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let lenses = [(); 3].map(|()| {
            let frame = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("caméra et lumières"),
                size: std::mem::size_of::<Frame>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("caméra et lumières"),
                layout: &bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: frame.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&sky) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&smooth_sky) },
                ],
            });
            Lens { frame, bind_group }
        });
        let layout = |groups: &[&wgpu::BindGroupLayout]| device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("objets pleins"), bind_group_layouts: groups, push_constant_ranges: &[] });
        let image = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let images_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("images"),
            entries: &[image(0), image(1), image(2), wgpu::BindGroupLayoutEntry { binding: 3, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None }],
        });
        let solid = |entry: &str, format, multisample, hidden| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("objets pleins"),
            layout: Some(&layout(&[&bind_group_layout, &images_layout])),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &ATTRIBUTES }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            // Les faces tournées vers l'intérieur ne se dessinent pas : la moitié du travail en moins.
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, front_face: wgpu::FrontFace::Ccw, cull_mode: Some(hidden), ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: true, depth_compare: wgpu::CompareFunction::Less, stencil: Default::default(), bias: Default::default() }),
            multisample,
            multiview: None,
            cache: None,
        });
        let sky_drawing = |entry: &str, depth_compare, blend| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ciel"),
            layout: Some(&layout(&[&bind_group_layout])),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_sky"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: self.config.format, blend, write_mask: wgpu::ColorWrites::COLOR })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: false, depth_compare, stencil: Default::default(), bias: Default::default() }),
            multisample: SMOOTH,
            multiview: None,
            cache: None,
        });
        // Du dedans, ce sont les faces tournées vers l'extérieur qui ne se dessinent pas.
        let inside = crossed.then(|| [
            solid("fs_inside", self.config.format, SMOOTH, wgpu::Face::Front),
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("points de matière"),
                layout: Some(&layout(&[&bind_group_layout, &images_layout])),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_bead"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_bead"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format: self.config.format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                }),
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: true, depth_compare: wgpu::CompareFunction::Less, stencil: Default::default(), bias: Default::default() }),
                // Le bord d'un point couvre une partie des échantillons du pixel : il est lisse, sans rien trier.
                multisample: wgpu::MultisampleState { alpha_to_coverage_enabled: true, ..SMOOTH },
                multiview: None,
                cache: None,
            }),
        ]);
        Solids {
            pipeline: solid("fs", self.config.format, SMOOTH, wgpu::Face::Back),
            passing: solid("fs_passing", self.config.format, SMOOTH, wgpu::Face::Back),
            inside,
            // Au plus loin, et seulement là où l'objet n'est pas : ce qu'il cache n'est pas calculé.
            behind: sky_drawing("fs_sky", wgpu::CompareFunction::LessEqual, None),
            veil: sky_drawing("fs_veil", wgpu::CompareFunction::Always, Some(wgpu::BlendState::ALPHA_BLENDING)),
            object: self.object(mesh, shapes, &images_layout),
            next: None,
            old: None,
            screen: self.screen(),
            far: self.far_points(solid("fs", SMALL_FORMAT, Default::default(), wgpu::Face::Back)),
            images_layout,
            lens_layout: bind_group_layout,
            lenses,
            stage: None,
        }
    }

    fn far_points(&self, small_pipeline: wgpu::RenderPipeline) -> FarPoints {
        let device = &self.device;
        let small = target(device, "l'objet au loin", SMALL, SMALL, SMALL_FORMAT, 1);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor { label: Some("l'objet au loin"), size: std::mem::size_of::<FarUniforms>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("l'objet au loin"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::VERTEX, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
            ],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("l'objet au loin"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&small) }],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("l'objet au loin"), source: wgpu::ShaderSource::Wgsl(include_str!("far.wgsl").into()) });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("l'objet au loin"),
            layout: Some(&device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("l'objet au loin"), bind_group_layouts: &[&layout], push_constant_ranges: &[] })),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: self.config.format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::COLOR })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        FarPoints { small_pipeline, pipeline, uniforms, bind_group, small, depth: target(device, "profondeur au loin", SMALL, SMALL, DEPTH, 1) }
    }

    /// Le format des images d'un objet sur cet appareil : `wanted` s'il le lit, sinon le meilleur.
    pub fn image_format(&self, wanted: Option<&str>) -> &'static str {
        let reads = |name: &&&str| image_formats(name).is_some_and(|(needed, _)| self.device.features().contains(needed));
        let names = ["etc2", "bc", "astc", "rgba"];
        names.iter().filter(|name| wanted == Some(**name)).chain(&names).find(reads).copied().unwrap_or("rgba")
    }

    /// Pose les images de l'objet, ou de cet objet de la scène : par sorte, leur nombre, et toutes leurs
    /// tailles à la suite.
    pub fn place_images(&mut self, piece: Option<usize>, format: &str, side: u32, kinds: [(u32, &[u8]); 3]) -> Result<(), String> {
        let (needed, formats) = image_formats(format).ok_or("format d'image inconnu")?;
        let solids = self.solids.as_mut().ok_or("pas d'objet à couvrir")?;
        if !self.device.features().contains(needed) {
            return Err(format!("cet appareil ne lit pas les images {format}"));
        }
        for ((count, bytes), format) in kinds.iter().zip(formats) {
            if bytes.len() as u64 != u64::from(*count) * weight(format, side) {
                return Err("une image de l'objet n'a pas la taille attendue".into());
            }
        }
        let views = [0, 1, 2].map(|kind| {
            let (format, bytes) = (formats[kind], kinds[kind].1);
            bytes.chunks_exact(weight(format, side) as usize).map(|bytes| image_view(&self.device, &self.queue, format, side, bytes)).collect::<Vec<_>>()
        });
        let blank = blank(&self.device, &self.queue);
        let object = match piece {
            Some(piece) => solids.stage.as_mut().and_then(|stage| stage.objects.get_mut(piece)).ok_or("pas d'objet à couvrir")?,
            None => {
                // L'objet qui attendait ses images prend la place de l'autre d'un seul coup, habillé.
                solids.exchange();
                &mut solids.object
            }
        };
        for part in object.levels.iter_mut().flatten() {
            let worn = [0, 1, 2].map(|kind| views[kind].get(usize::from(part.worn[kind])).unwrap_or(&blank));
            part.images = image_group(&self.device, &solids.images_layout, worn);
        }
        object.painted = true;
        object.images = kinds.iter().map(|(_, bytes)| bytes.len() as u64).sum();
        Ok(())
    }

    /// L'objet qui attendait n'a pas d'images à attendre : il prend sa place.
    pub fn place_next(&mut self) {
        if let Some(solids) = self.solids.as_mut() {
            solids.exchange();
        }
    }

    /// Ce que le moteur a réservé sur la carte graphique, en octets : la zone de dessin (deux images ;
    /// avec un objet, quatre couleurs et quatre profondeurs par pixel), les points, et l'objet.
    pub fn memory(&self) -> u64 {
        let screen = u64::from(self.config.width) * u64::from(self.config.height) * 4;
        let solids = self.solids.as_ref().map_or(0, |solids| {
            let object = |o: &Object| o.shape + o.images;
            screen * 2 * u64::from(SAMPLES) + object(&solids.object) + [&solids.next, &solids.old].into_iter().flatten().map(object).sum::<u64>() + solids.stage.as_ref().map_or(0, Stage::memory) + u64::from(SMALL * SMALL) * 8 + (sky::WIDTH * sky::HEIGHT * sky::LAYERS * 8) as u64
        });
        screen * 2 + INSTANCES_MAX * std::mem::size_of::<Instance>() as u64 + solids
    }

    /// Rend tout à la carte graphique : plus rien ne se dessinera ici.
    pub fn release(&self) {
        self.device.destroy();
    }
    pub fn aspect(&self) -> f32 {
        self.config.width as f32 / self.config.height as f32
    }

    /// Dessine une image. Retourne le nombre de points dessinés.
    /// Avec une caméra et un objet posé, l'objet d'abord, puis les points par-dessus.
    pub fn draw(&mut self, sprites: &[Sprite], object: Option<(&Camera, &Look)>, time: f32) -> Result<usize, JsValue> {
        let instances: Vec<Instance> = sprites
            .iter()
            .take(INSTANCES_MAX as usize)
            .map(|s| Instance { position: [s.x, s.y], radius: s.radius, color: s.color })
            .collect();
        self.queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&Uniforms { aspect: self.aspect(), time, reserve: [0.0; 2] }));
        if !instances.is_empty() {
            self.queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&instances));
        }
        if let (Some((_, Look { leaving: None, .. })), Some(solids)) = (object, self.solids.as_mut()) {
            solids.old = None;
        }
        if let (Some((_, Look { scene: Some((pieces, shadows, guest)), .. })), Some(Solids { stage: Some(stage), object: room, .. })) = (object, self.solids.as_mut()) {
            stage.sharpen(&self.device, *shadows);
            stage.shade(&self.device, &self.queue, pieces);
            stage.write(&self.queue, room, pieces, guest);
        }
        let solid = object.zip(self.solids.as_ref());
        // L'écran attend du sRGB : s'il ne le code pas lui-même, c'est la dernière étape qui le fait.
        let encode = if self.config.format.is_srgb() { 0.0 } else { 1.0 };
        let points_shown = object.is_some_and(|(_, look)| look.far.points.iter().any(|(_, opacity)| *opacity > 0.0));
        if let Some(((camera, look), solids)) = solid {
            let [x, y, z] = camera.eye();
            let [sx, sy, sz] = sky::SUN;
            let [r, g, b] = sky::SUN_COLOR;
            let mut rays = camera.rays(self.aspect()).map(|[x, y, z]| [x, y, z, 0.0]);
            rays[0][3] = look.leaving.map_or(1.0, |(_, progress)| progress);
            // Le plus petit point de matière, en pixels de l'écran.
            rays[2][3] = if look.grain { detail::GRAIN * self.config.height as f32 / (look.half_height * 2.0) } else { 1e9 };
            let frame = Frame {
                view_projection: camera.view_projection(self.aspect()),
                eye: [x, y, z, look.far.solid],
                sun: [sx, sy, sz, encode],
                // Dans une scène, chaque objet dit lui-même s'il est habillé.
                sun_color: [r, g, b, if solids.object.painted || solids.stage.is_some() { 1.0 } else { 0.0 }],
                rays,
                matter: look.inside.as_ref().map_or([0.0; 4], |Inside { skin: (_, paint), apart, beads }| [paint.at[0], paint.at[1], *apart, *beads as f32]),
                tint: look.inside.as_ref().map_or([0.0; 4], |Inside { skin: ([r, g, b], paint), .. }| [*r, *g, *b, if paint.images[0] == NO_IMAGE { 0.0 } else { 1.0 }]),
            };
            let write = |lens: &Lens, frame: &Frame| self.queue.write_buffer(&lens.frame, 0, bytemuck::bytes_of(frame));
            write(&solids.lenses[0], &frame);
            if look.leaving.is_some() {
                let mut rays = frame.rays;
                rays[1][3] = 1.0;
                let painted = solids.old.as_ref().unwrap_or(&solids.object).painted;
                write(&solids.lenses[1], &Frame { rays, sun_color: [r, g, b, if painted { 1.0 } else { 0.0 }], ..frame });
            }
            if points_shown {
                // La petite image garde la lumière linéaire : une moyenne n'est juste qu'ainsi.
                write(&solids.lenses[2], &Frame { view_projection: camera.close_up(), sun: [sx, sy, sz, 0.0], ..frame });
                let (_, half) = camera.cone(self.aspect());
                let far = FarUniforms {
                    square: [half / self.aspect(), half],
                    // Un point seul se voit encore : deux pixels et demi de rayon.
                    least: if look.far.points[0].0 == 1 { 2.5 / look.half_height } else { 0.0 },
                    encode,
                    grids: look.far.points.map(|(side, opacity)| [side as f32, opacity]),
                    side: [(look.far.points[0].0 * FINE) as f32, 0.0, 0.0, 0.0],
                };
                self.queue.write_buffer(&solids.far.uniforms, 0, bytemuck::bytes_of(&far));
            }
        }

        let image = match self.surface.get_current_texture() {
            Ok(i) => i,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return Ok(0);
            }
            Err(e) => return Err(JsValue::from_str(&format!("image : {e}"))),
        };
        let view = image.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        if let Some(((_, look), solids)) = solid {
            let draw = |pass: &mut wgpu::RenderPass, object: &Object, level: usize, lens: &Lens| {
                pass.set_bind_group(0, &lens.bind_group, &[]);
                pass.set_vertex_buffer(0, object.vertices.slice(..));
                pass.set_index_buffer(object.indices.slice(..), wgpu::IndexFormat::Uint32);
                for part in object.levels.get(level).into_iter().flatten() {
                    pass.set_bind_group(1, &part.images, &[]);
                    pass.draw_indexed(part.range.clone(), 0, 0..1);
                }
            };
            let depth = |view| Some(wgpu::RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            });
            if points_shown {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("la petite image de l'objet"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &solids.far.small, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: depth(&solids.far.depth),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                let side = (look.far.points[0].0 * FINE) as f32;
                pass.set_viewport(0.0, 0.0, side, side, 0.0, 1.0);
                pass.set_pipeline(&solids.far.small_pipeline);
                draw(&mut pass, &solids.object, look.level, &solids.lenses[2]);
            }
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("objets pleins"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &solids.screen.color, resolve_target: Some(&view), ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Discard } })],
                depth_stencil_attachment: depth(&solids.screen.depth),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            if let Some((stage, (pieces, ..))) = solids.stage.as_ref().zip(look.scene.as_ref()) {
                stage.draw(&mut pass, &solids.object, pieces, &solids.lenses[0]);
            } else if let (Some(Inside { skin: (_, paint), beads, .. }), Some([walls, points])) = (&look.inside, &solids.inside) {
                pass.set_pipeline(walls);
                draw(&mut pass, &solids.object, look.level, &solids.lenses[0]);
                let parts = &solids.object.levels[look.level];
                if let Some(part) = parts.iter().find(|part| part.worn[0] == paint.images[0]).or(parts.first()) {
                    pass.set_pipeline(points);
                    pass.set_bind_group(1, &part.images, &[]);
                    pass.draw(0..3, 0..beads.pow(3));
                }
            } else if look.far.solid > 0.0 {
                pass.set_pipeline(if look.leaving.is_some() { &solids.passing } else { &solids.pipeline });
                draw(&mut pass, &solids.object, look.level, &solids.lenses[0]);
                if let Some((level, _)) = look.leaving {
                    draw(&mut pass, solids.old.as_ref().unwrap_or(&solids.object), level, &solids.lenses[1]);
                }
            }
            pass.set_bind_group(0, &solids.lenses[0].bind_group, &[]);
            pass.set_pipeline(&solids.behind);
            pass.draw(0..3, 0..1);
            if let Some((stage, (_, _, guest))) = solids.stage.as_ref().zip(look.scene.as_ref()) {
                stage.glow(&mut pass, &solids.object, guest);
            }
            if look.far.solid > 0.0 && look.far.solid < 1.0 {
                pass.set_pipeline(&solids.veil);
                pass.draw(0..3, 0..1);
            }
        }
        if let (true, Some(((_, look), solids))) = (points_shown, solid) {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("l'objet au loin"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&solids.far.pipeline);
            pass.set_bind_group(0, &solids.far.bind_group, &[]);
            pass.draw(0..6, 0..look.far.points.iter().map(|(side, _)| side * side).sum());
        }
        // Les points : seuls, comme avant ; par-dessus un objet, sans effacer ce qui est dessiné.
        if solid.is_none() || !instances.is_empty() {
            let mut passes = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("points"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: if solid.is_some() { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color::BLACK) }, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            passes.set_pipeline(&self.pipeline);
            passes.set_bind_group(0, &self.bind_group, &[]);
            passes.set_vertex_buffer(0, self.instances.slice(..));
            passes.draw(0..6, 0..instances.len() as u32);
        }
        self.queue.submit(Some(encoder.finish()));
        image.present();
        Ok(instances.len())
    }
}

/// Ce que pèse une image carrée avec toutes ses tailles, jusqu'à un point.
fn weight(format: wgpu::TextureFormat, side: u32) -> u64 {
    let (block, bytes) = (format.block_dimensions().0, format.block_copy_size(None).unwrap_or(0));
    (0..=side.ilog2()).map(|level| u64::from((side >> level).div_ceil(block)).pow(2) * u64::from(bytes)).sum()
}

fn target(device: &wgpu::Device, label: &str, width: u32, height: u32, format: wgpu::TextureFormat, samples: u32) -> wgpu::TextureView {
    // Seule la petite image de l'objet au loin se relit.
    let read = if format == DEPTH || samples > 1 { wgpu::TextureUsages::empty() } else { wgpu::TextureUsages::TEXTURE_BINDING };
    let description = wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | read,
        view_formats: &[],
    };
    device.create_texture(&description).create_view(&Default::default())
}

fn image_view(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat, side: u32, bytes: &[u8]) -> wgpu::TextureView {
    use wgpu::util::DeviceExt;
    let description = wgpu::TextureDescriptor {
        label: Some("image"),
        size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        mip_level_count: side.ilog2() + 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    };
    device.create_texture_with_data(queue, &description, wgpu::util::TextureDataOrder::LayerMajor, bytes).create_view(&Default::default())
}

fn blank(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    image_view(device, queue, wgpu::TextureFormat::Rgba8Unorm, 1, &[255; 4])
}

/// Les trois images que lit une part de l'objet : la couleur, le relief, la surface.
fn image_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, images: [&wgpu::TextureView; 3]) -> wgpu::BindGroup {
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("images"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::FilterMode::Linear,
        // Nettes aussi sur une surface vue de biais.
        anisotropy_clamp: 4,
        ..Default::default()
    });
    let view = |i: usize| wgpu::BindGroupEntry { binding: i as u32, resource: wgpu::BindingResource::TextureView(images[i]) };
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("images"), layout, entries: &[view(0), view(1), view(2), wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&sampler) }] })
}
