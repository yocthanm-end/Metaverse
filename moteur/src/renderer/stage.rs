//! La scène sur la carte graphique (`scene.rs`, `scene.wgsl`) : plusieurs objets dans la même image, chacun
//! à sa place. Leur lumière se calcule une fois (`light.wgsl`), puis se relit à chaque image : l'ombre du
//! soleil dans une image, et la part du ciel que voit chaque sommet dans une table.

use super::*;
use crate::scene::{from_light, skies, spots, Piece, Place, SKIES};

/// Le côté de l'image d'une direction du ciel ; et combien de directions se calculent à chaque image.
const SKY_SIDE: u32 = 512;
const AT_ONCE: usize = 8;
/// Les ombres se dessinent avec des objets un peu simplifiés, en mètres d'écart.
const SUN_ERROR: f32 = 0.002;
const SKY_ERROR: f32 = 0.01;
/// Une carte graphique lit ses réglages par pas de 256 octets.
const STEP: usize = 256;
/// La table du ciel : 512 cases par ligne (`light.wgsl` et `scene.wgsl` comptent pareil).
const ROW: u32 = 512;
const TABLE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Un objet à dessiner, pour `scene.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    rows: [[f32; 4]; 3],
    state: [f32; 4],
}
const INSTANCE: u64 = std::mem::size_of::<Instance>() as u64;
const ROWS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x4];

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Lights {
    sun: [[f32; 4]; 4],
    soft: [f32; 4],
    bounce: [f32; 4],
    guest: Guest,
}

/// Le visiteur (`Visitor`, ADR-127), tel que `scene.wgsl` le lit : tout à 0 quand il n'y en a pas.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Guest {
    /// Le milieu de son point lumineux, et la force de sa lumière.
    pub lamp: [f32; 4],
    /// Le pied de son avatar, et la moitié de sa largeur.
    pub foot: [f32; 4],
    /// Où il va, et 1 tant qu'il y va.
    pub goal: [f32; 4],
    /// Ce que mesure son point lumineux.
    pub body: [f32; 4],
}

/// Un objet posé : son numéro, sa place, et sa première case dans la table du ciel. Un avatar bouge : il n'en
/// a pas, et ne cache pas le ciel aux autres. `here` : il est dans la pièce (`Piece`).
struct Placed {
    object: usize,
    place: Place,
    first: Option<u32>,
    here: bool,
}

/// La part du ciel que reçoit un avatar, où qu'il soit.
const OUTSIDE: f32 = 0.8;

/// La table du ciel : ce qu'elle contient d'objets posés.
struct Table {
    view: wgpu::TextureView,
    placed: usize,
    /// Ce qu'il faut lire pendant qu'on la calcule.
    reading: Option<wgpu::BindGroup>,
}

pub(super) struct Stage {
    pipeline: wgpu::RenderPipeline,
    passing: wgpu::RenderPipeline,
    glow: wgpu::RenderPipeline,
    caster: wgpu::RenderPipeline,
    gatherer: wgpu::RenderPipeline,
    /// Le soleil, puis chaque direction du ciel.
    casting: wgpu::BindGroupLayout,
    casters: wgpu::BindGroup,
    /// Ce que voit celle qu'on calcule, et de quoi le lire.
    map: wgpu::TextureView,
    seeing: wgpu::BindGroupLayout,
    lights: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    /// La boule que voient les lumières.
    ball: (Vec3, f32),
    /// La lumière que la pièce renvoie (`Room::glow`).
    bounce: Vec3,
    side: u32,
    sun: wgpu::TextureView,
    /// La table qu'on lit, celle qu'on calcule, et où l'on en est.
    front: Table,
    back: Option<Table>,
    next: usize,
    /// Des objets viennent d'arriver : leur lumière reste à calculer. `soft` : l'appareil sait le faire.
    stale: bool,
    soft: bool,
    pub(super) objects: Vec<Object>,
    placed: Vec<Placed>,
    /// Une case par sommet, ceux de la pièce d'abord : où il est, et de quel côté il regarde.
    spots: Vec<[Vec3; 2]>,
    /// Où est chaque chose, pour la lumière ; puis ce qu'on en montre, qui change à chaque image.
    fixed: wgpu::Buffer,
    shown: wgpu::Buffer,
}

fn depth_map(device: &wgpu::Device, side: u32) -> wgpu::TextureView {
    texture(device, DEPTH, side, side)
}

fn texture(device: &wgpu::Device, format: wgpu::TextureFormat, width: u32, height: u32) -> wgpu::TextureView {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("lumière"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    }).create_view(&Default::default())
}

fn closer(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor { label: Some("ombres"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, compare: Some(wgpu::CompareFunction::LessEqual), ..Default::default() })
}

fn vertices(device: &wgpu::Device, contents: &[Instance]) -> wgpu::Buffer {
    use wgpu::util::DeviceExt;
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("les places"), contents: bytemuck::cast_slice(contents), usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST })
}

impl Stage {
    /// `ball` : la boule qui contient la pièce ; `bounce` : la lumière qu'elle renvoie ; `spots` : ses sommets ; `soft` : l'appareil sait remplir la
    /// table du ciel ; sinon, il n'y a que l'ombre du soleil.
    pub(super) fn new(device: &wgpu::Device, format: wgpu::TextureFormat, [frame, images]: [&wgpu::BindGroupLayout; 2], (ball, bounce): ((Vec3, f32), Vec3), spots: Vec<[Vec3; 2]>, side: u32, soft: bool) -> Stage {
        use wgpu::ShaderStages;
        let module = |label, source: String| device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(source.into()) });
        let shader = module("scène", [include_str!("../solid.wgsl"), include_str!("../scene.wgsl")].concat());
        let light = module("lumière", include_str!("../light.wgsl").into());
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let uniform = |has_dynamic_offset, size| wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset, min_binding_size: wgpu::BufferSize::new(size) };
        let image = |sample_type| wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let comparing = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison);
        let group = |label, entries: &[wgpu::BindGroupLayoutEntry]| device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries });
        let layout = group("lumière", &[
            entry(0, ShaderStages::VERTEX_FRAGMENT, uniform(false, std::mem::size_of::<Lights>() as u64)),
            entry(1, ShaderStages::FRAGMENT, image(wgpu::TextureSampleType::Depth)),
            entry(2, ShaderStages::VERTEX, image(wgpu::TextureSampleType::Float { filterable: false })),
            entry(3, ShaderStages::FRAGMENT, comparing),
        ]);
        let casting = group("une lumière", &[entry(0, ShaderStages::VERTEX_FRAGMENT, uniform(true, 80))]);
        let seeing = group("ce qu'elle voit", &[
            entry(0, ShaderStages::FRAGMENT, image(wgpu::TextureSampleType::Depth)),
            entry(1, ShaderStages::FRAGMENT, comparing),
            entry(2, ShaderStages::FRAGMENT, image(wgpu::TextureSampleType::Float { filterable: false })),
        ]);
        let pipelines = |groups: &[&wgpu::BindGroupLayout]| device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("scène"), bind_group_layouts: groups, push_constant_ranges: &[] });
        let buffers = [
            wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &ATTRIBUTES },
            wgpu::VertexBufferLayout { array_stride: INSTANCE, step_mode: wgpu::VertexStepMode::Instance, attributes: &ROWS },
        ];
        let drawing = |label, layout: &wgpu::PipelineLayout, module: &wgpu::ShaderModule, (start, end): (&str, Option<&str>), buffers: &[wgpu::VertexBufferLayout], targets: &[Option<wgpu::ColorTargetState>], primitive, depth: Option<(bool, wgpu::DepthBiasState)>, multisample| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState { module, entry_point: Some(start), compilation_options: Default::default(), buffers },
            fragment: end.map(|end| wgpu::FragmentState { module, entry_point: Some(end), compilation_options: Default::default(), targets }),
            primitive,
            depth_stencil: depth.map(|(depth_write_enabled, bias)| wgpu::DepthStencilState { format: DEPTH, depth_write_enabled, depth_compare: wgpu::CompareFunction::Less, stencil: Default::default(), bias }),
            multisample,
            multiview: None,
            cache: None,
        });
        let scene = pipelines(&[frame, images, &layout]);
        // Un mur vu de dehors ne se dessine pas : on regarde dans la pièce.
        let objects = |entry| drawing("scène", &scene, &shader, ("vs_scene", Some(entry)), &buffers, &[Some(format.into())], wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), ..Default::default() }, Some((true, Default::default())), SMOOTH);
        let glow = wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL };
        let glow = drawing("visiteur", &scene, &shader, ("vs_glow", Some("fs_glow")), &[], &[Some(glow)], wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() }, Some((false, Default::default())), SMOOTH);
        // Une feuille de plante n'a pas d'épaisseur : elle fait de l'ombre des deux côtés. Et sans cet écart,
        // une surface se ferait de l'ombre à elle-même, en rayures.
        let caster = drawing("ombres", &pipelines(&[&casting]), &light, ("vs", None), &buffers, &[], Default::default(), Some((true, wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 })), Default::default());
        // Chaque direction s'ajoute aux précédentes.
        let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let target = wgpu::ColorTargetState { format: TABLE, blend: Some(wgpu::BlendState { color: add, alpha: add }), write_mask: wgpu::ColorWrites::ALL };
        let gatherer = drawing("table du ciel", &pipelines(&[&casting, &seeing]), &light, ("vs_table", Some("fs_table")), &[], &[Some(target)], Default::default(), None, Default::default());
        let lights = device.create_buffer(&wgpu::BufferDescriptor { label: Some("lumière"), size: std::mem::size_of::<Lights>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let sun = depth_map(device, side);
        let front = Table { view: texture(device, wgpu::TextureFormat::Rgba8Unorm, 1, 1), placed: 0, reading: None };
        let bind_group = lit(device, &layout, &lights, &sun, &front.view);
        let mut stage = Stage {
            pipeline: objects("fs_scene"),
            passing: objects("fs_scene_passing"),
            glow,
            caster,
            gatherer,
            casters: casters(device, &casting, ball, 1),
            casting,
            map: depth_map(device, SKY_SIDE),
            seeing,
            lights,
            layout,
            bind_group,
            ball,
            bounce,
            side,
            sun,
            front,
            back: None,
            next: 0,
            stale: true,
            soft,
            objects: Vec::new(),
            placed: Vec::new(),
            spots,
            fixed: vertices(device, &[]),
            shown: vertices(device, &[]),
        };
        stage.arrange(device);
        stage
    }

    fn relight(&mut self, device: &wgpu::Device) {
        self.bind_group = lit(device, &self.layout, &self.lights, &self.sun, &self.front.view);
    }

    /// Pose cet objet (`mesh`, sa forme) ici. Posé plusieurs fois, ses triangles et ses images ne prennent
    /// la mémoire qu'une fois. `mesh` : rien pour un avatar, qui bouge.
    pub(super) fn put(&mut self, device: &wgpu::Device, object: usize, mesh: Option<&Mesh>, place: Place) {
        self.placed.push(Placed { object, place, first: mesh.map(|_| self.spots.len() as u32), here: true });
        self.spots.extend(mesh.map(|mesh| spots(mesh, place)).unwrap_or_default());
        self.arrange(device);
    }

    /// La pièce, puis chaque objet posé.
    fn arrange(&mut self, device: &wgpu::Device) {
        let all: Vec<Instance> = std::iter::once(Place::default()).chain(self.placed.iter().map(|placed| placed.place)).map(fixed).collect();
        self.fixed = vertices(device, &all);
        self.shown = vertices(device, &all.repeat(2));
        (self.stale, self.back) = (true, None);
    }

    pub(super) fn memory(&self) -> u64 {
        self.objects.iter().map(|object| object.shape + object.images).sum::<u64>() + u64::from(self.side).pow(2) * 4 + u64::from(SKY_SIDE).pow(2) * 4 + self.spots.len() as u64 * 40
    }

    /// Combien d'images encore avant que la lumière soit finie.
    pub(super) fn unlit(&self) -> usize {
        match (self.stale, &self.back) {
            (true, _) => SKIES / AT_ONCE + 1,
            (false, Some(_)) => (SKIES - self.next).div_ceil(AT_ONCE),
            (false, None) => 0,
        }
    }

    /// L'appareil change de palier : une image de l'ombre du soleil plus fine, ou plus légère.
    pub(super) fn sharpen(&mut self, device: &wgpu::Device, side: u32) {
        if side != self.side {
            self.side = side;
            self.sun = depth_map(device, side);
            self.relight(device);
            (self.stale, self.back) = (true, None);
        }
    }

    /// Calcule la lumière quand des objets viennent d'arriver : l'ombre du soleil tout de suite, le ciel en
    /// quelques images. Les murs n'en cachent rien : elle entre comme dans une maison de poupée.
    pub(super) fn shade(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, pieces: &[Piece]) {
        // Un avatar qui bouge ne change que l'ombre du soleil.
        let mut moved = false;
        for ((placed, piece), slot) in self.placed.iter_mut().zip(pieces).zip(1u64..) {
            if (placed.place, placed.here) != (piece.place, piece.here) {
                (placed.place, placed.here, moved) = (piece.place, piece.here, true);
                queue.write_buffer(&self.fixed, slot * INSTANCE, bytemuck::bytes_of(&fixed(piece.place)));
            }
        }
        if !self.stale && self.back.is_none() && !moved {
            return;
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        if std::mem::take(&mut self.stale) {
            let ((center, radius), [red, green, blue]) = (self.ball, self.bounce);
            // Le bord d'une ombre s'étale sur un centimètre et demi environ, quelle que soit la finesse.
            let lights = Lights { sun: from_light(sky::SUN, center, radius), soft: [1.3 / self.side as f32, if self.side > 1024 { 4.0 } else { 3.0 }, 0.0, 0.0], bounce: [red, green, blue, 1.0], guest: Guest::default() };
            queue.write_buffer(&self.lights, 0, bytemuck::bytes_of(&lights));
            if self.soft {
                let rows = (self.spots.len() as u32).div_ceil(ROW).max(1);
                self.casters = casters(device, &self.casting, self.ball, rows);
                self.back = Some(Table { view: texture(device, TABLE, ROW, rows), placed: self.placed.len(), reading: Some(self.reading(device, queue, rows)) });
                self.next = 0;
            }
            moved = true;
        }
        if moved {
            self.cast(&mut encoder, &self.sun, 0, SUN_ERROR, pieces);
        }
        if let Some(back) = &self.back {
            let until = (self.next + AT_ONCE).min(SKIES);
            for sky in self.next..until {
                self.cast(&mut encoder, &self.map, sky + 1, SKY_ERROR, pieces);
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("table du ciel"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &back.view, resolve_target: None, ops: wgpu::Operations { load: if sky == 0 { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_pipeline(&self.gatherer);
                pass.set_bind_group(0, &self.casters, &[((sky + 1) * STEP) as u32]);
                pass.set_bind_group(1, back.reading.as_ref(), &[]);
                pass.draw(0..3, 0..1);
            }
            self.next = until;
        }
        queue.submit(Some(encoder.finish()));
        if self.next == SKIES {
            if let Some(back) = self.back.take() {
                self.front = Table { reading: None, ..back };
                self.relight(device);
            }
        }
    }

    /// Où est chaque sommet, dans une image de nombres, à côté de ce que voit une lumière.
    fn reading(&self, device: &wgpu::Device, queue: &wgpu::Queue, rows: u32) -> wgpu::BindGroup {
        use wgpu::util::DeviceExt;
        // Les places d'abord, sur `rows` lignes, puis les côtés.
        let whole = (ROW * rows) as usize;
        let mut numbers = vec![[0f32; 4]; whole * 2];
        for (i, [[x, y, z], [nx, ny, nz]]) in self.spots.iter().enumerate() {
            (numbers[i], numbers[whole + i]) = ([*x, *y, *z, 0.0], [*nx, *ny, *nz, 0.0]);
        }
        let spots = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("où est chaque sommet"),
                size: wgpu::Extent3d { width: ROW, height: rows * 2, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&numbers),
        ).create_view(&Default::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ce qu'elle voit"),
            layout: &self.seeing,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&self.map) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&closer(device)) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&spots) },
            ],
        })
    }

    /// Dessine ce que voit cette lumière, en profondeur.
    fn cast(&self, encoder: &mut wgpu::CommandEncoder, map: &wgpu::TextureView, light: usize, error: f32, pieces: &[Piece]) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ombres"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: map, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&self.caster);
        pass.set_bind_group(0, &self.casters, &[(light * STEP) as u32]);
        for ((placed, piece), slot) in self.placed.iter().zip(pieces).zip(1..).filter(|((placed, piece), _)| if light == 0 { piece.here } else { placed.first.is_some() }) {
            let object = &self.objects[placed.object];
            place(&mut pass, object, &self.fixed, slot);
            for part in &object.levels[Piece::shading(&piece.shapes, error)] {
                pass.draw_indexed(part.range.clone(), 0, 0..1);
            }
        }
    }

    /// Ce qu'on montre de chaque chose à cette image : tout, puis de nouveau tout, pour ce qui s'en va.
    pub(super) fn write(&self, queue: &wgpu::Queue, room: &Object, pieces: &[Piece], guest: &Guest) {
        queue.write_buffer(&self.lights, std::mem::offset_of!(Lights, guest) as u64, bytemuck::bytes_of(guest));
        let shown = |object: &Object, at: Place, first: f32, leaving: Option<(usize, f32)>, gone: f32| Instance {
            rows: at.rows(),
            state: [if object.painted { 1.0 } else { 0.0 }, leaving.map_or(1.0, |(_, progress)| progress), gone, first],
        };
        // Un objet arrivé après la dernière table n'a pas encore de lumière à y lire.
        let lit = |i: usize, first: Option<u32>| first.map_or(-OUTSIDE, |first| if i < self.front.placed { first as f32 } else { -1.0 });
        let all: Vec<Instance> = [0.0, 1.0].into_iter().flat_map(|gone| {
            let ready = self.front.placed > 0;
            std::iter::once(shown(room, Place::default(), if ready { 0.0 } else { -1.0 }, None, gone)).chain(self.placed.iter().zip(pieces).enumerate().map(move |(i, (placed, piece))| shown(&self.objects[placed.object], placed.place, lit(i, placed.first), piece.leaving, gone)))
        }).collect();
        queue.write_buffer(&self.shown, 0, bytemuck::cast_slice(&all));
    }

    pub(super) fn draw(&self, pass: &mut wgpu::RenderPass, room: &Object, pieces: &[Piece], lens: &Lens) {
        pass.set_bind_group(0, &lens.bind_group, &[]);
        pass.set_bind_group(2, &self.bind_group, &[]);
        let gone = self.placed.len() as u64 + 1;
        let all = || self.placed.iter().zip(pieces).zip(1u64..).filter(|((_, piece), _)| piece.seen).map(|((placed, piece), slot)| (&self.objects[placed.object], piece, slot));
        // Les meubles d'abord : ce qu'ils cachent du sol et des murs n'est pas calculé.
        pass.set_pipeline(&self.pipeline);
        for (object, piece, slot) in all().filter(|(_, piece, _)| piece.leaving.is_none()) {
            self.show(pass, object, piece.level, slot);
        }
        self.show(pass, room, 0, 0);
        pass.set_pipeline(&self.passing);
        for (object, piece, slot) in all() {
            if let Some((level, _)) = piece.leaving {
                self.show(pass, object, piece.level, slot);
                self.show(pass, object, level, slot + gone);
            }
        }
    }

    /// Le point lumineux du visiteur, et l'endroit où il va : par-dessus tout le reste, ciel compris.
    pub(super) fn glow(&self, pass: &mut wgpu::RenderPass, room: &Object, guest: &Guest) {
        let Some(part) = room.levels.first().and_then(|parts| parts.first()) else { return };
        pass.set_pipeline(&self.glow);
        pass.set_bind_group(1, &part.images, &[]);
        pass.set_bind_group(2, &self.bind_group, &[]);
        for (size, ring) in [guest.body[0], guest.goal[3]].into_iter().zip(0u32..) {
            if size > 0.0 {
                pass.draw(0..4, ring..ring + 1);
            }
        }
    }

    fn show(&self, pass: &mut wgpu::RenderPass, object: &Object, level: usize, slot: u64) {
        place(pass, object, &self.shown, slot);
        for part in &object.levels[level] {
            pass.set_bind_group(1, &part.images, &[]);
            pass.draw_indexed(part.range.clone(), 0, 0..1);
        }
    }
}

/// Où est une chose, pour la lumière.
fn fixed(place: Place) -> Instance {
    Instance { rows: place.rows(), state: [0.0; 4] }
}

/// Prépare le dessin d'un objet, là où il est posé.
fn place(pass: &mut wgpu::RenderPass, object: &Object, places: &wgpu::Buffer, slot: u64) {
    pass.set_vertex_buffer(0, object.vertices.slice(..));
    pass.set_vertex_buffer(1, places.slice(slot * INSTANCE..(slot + 1) * INSTANCE));
    pass.set_index_buffer(object.indices.slice(..), wgpu::IndexFormat::Uint32);
}

fn lit(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, lights: &wgpu::Buffer, sun: &wgpu::TextureView, table: &wgpu::TextureView) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("lumière"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: lights.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(sun) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(table) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&closer(device)) },
        ],
    })
}

/// Le soleil, puis chaque direction du ciel, une par pas. `rows` : les lignes de la table du ciel.
fn casters(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, (center, radius): (Vec3, f32), rows: u32) -> wgpu::BindGroup {
    use wgpu::util::DeviceExt;
    let mut each = vec![0u8; STEP * (1 + SKIES)];
    for (light, room) in std::iter::once(sky::SUN).chain(skies()).zip(each.chunks_exact_mut(STEP)) {
        room[..64].copy_from_slice(bytemuck::bytes_of(&from_light(light, center, radius)));
        room[64..80].copy_from_slice(bytemuck::bytes_of(&[light[0], light[1], light[2], rows as f32]));
    }
    let each = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("les lumières, une à une"), contents: &each, usage: wgpu::BufferUsages::UNIFORM });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("une lumière"),
        layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &each, offset: 0, size: wgpu::BufferSize::new(80) }) }],
    })
}
