//! The graphics device, the 3D renderer, egui painting on top of it, and offscreen capture.

use crate::game::Game;
use crate::render_glue::Renderer;
use crate::settings::Graphics;
use crate::stage_glue::Stage;
use sev_render::{Scene, Tier};
use sev_sim::Place;
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

pub fn instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
}

impl Gpu {
    pub async fn new(
        instance: wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Gpu, String> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: surface,
                force_fallback_adapter: false,
            })
            .await
            .map_err(|e| format!("no compatible graphics adapter: {e}"))?;
        let info = adapter.get_info();
        log::info!(
            "GPU: {} ({:?}, {:?})",
            info.name,
            info.backend,
            info.device_type
        );
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("severending"),
                required_features: sev_render::pick_adapter_features(&adapter),
                required_limits: sev_render::pick_adapter_limits(&adapter),
                ..Default::default()
            })
            .await
            .map_err(|e| format!("could not open the graphics device: {e}"))?;
        Ok(Gpu {
            instance,
            adapter,
            device,
            queue,
        })
    }

    pub fn headless() -> Result<Gpu, String> {
        pollster::block_on(Gpu::new(instance(), None))
    }
}

pub fn pick_format(formats: &[wgpu::TextureFormat]) -> wgpu::TextureFormat {
    formats
        .iter()
        .copied()
        .find(|f| f.is_srgb())
        .or_else(|| formats.first().copied())
        .unwrap_or(wgpu::TextureFormat::Bgra8UnormSrgb)
}

/// Picks tier and internal resolution. On Auto it gives up resolution first and the tier last, going by the
/// measured frame time, and tries a better picture again after keeping up for a while, less often each time that fails.
pub struct Quality {
    pub tier: Tier,
    pub scale: f32,
    step: usize,
    weak: bool,
    total: f32,
    frames: u32,
    settle: f32,
    /// Slow spells in a row.
    slow: u32,
    /// Seconds of keeping up since the last change.
    steady: f32,
    /// For each step, how long to keep up before trying it again. Doubles each time it turns out to be too much.
    patience: [f32; STEPS.len()],
    /// The last change was such a try.
    trying: bool,
}

const STEPS: [(Tier, f32); 6] = [
    (Tier::High, 1.0),
    (Tier::High, 0.85),
    (Tier::High, 0.72),
    (Tier::Medium, 0.72),
    (Tier::Low, 0.72),
    (Tier::Low, 0.6),
];

impl Quality {
    pub fn new(adapter: &wgpu::Adapter) -> Quality {
        let info = adapter.get_info();
        Quality::start(
            info.device_type == wgpu::DeviceType::Cpu || info.backend == wgpu::Backend::Gl,
        )
    }

    fn start(weak: bool) -> Quality {
        let step = Quality::best(weak);
        Quality {
            tier: STEPS[step].0,
            scale: STEPS[step].1,
            step,
            weak,
            total: 0.0,
            frames: 0,
            // The first seconds load and compile things, and say little about the rest.
            settle: 5.0,
            slow: 0,
            steady: 0.0,
            patience: [20.0; STEPS.len()],
            trying: false,
        }
    }

    fn best(weak: bool) -> usize {
        if weak {
            4
        } else if cfg!(target_os = "android") {
            // On a phone's fine screen nobody sees the difference, and the phone stays cooler. High still gives every pixel.
            1
        } else {
            0
        }
    }

    /// `interval` is the time between presented frames.
    pub fn update(&mut self, mode: Graphics, interval: f32) {
        let (tier, scale) = match mode {
            Graphics::Low => (Tier::Low, 0.7),
            Graphics::High => (Tier::High, 1.0),
            Graphics::Auto => {
                self.measure(interval);
                STEPS[self.step]
            }
        };
        self.tier = tier;
        self.scale = scale;
    }

    fn measure(&mut self, interval: f32) {
        if self.settle > 0.0 {
            self.settle -= interval;
            return;
        }
        // A hitch or a pause says nothing about the steady rate.
        if interval > 0.2 {
            return;
        }
        self.total += interval;
        self.frames += 1;
        if self.total < 2.5 {
            return;
        }
        let mean = self.total / self.frames as f32;
        // Too slow below the first number, with room to spare above the second. The high tier aims at the display's 60 a second: at 56 one
        // frame in five is late, and the medium tier costs less than that does. Below it a missing frame now and then is the smaller loss,
        // and a weak device is content with 30.
        let (slow, spare) = match STEPS[self.step].0 {
            _ if self.weak => (28.0, 28.0),
            Tier::High => (57.5, 58.0),
            _ => (53.0, 58.0),
        };
        let fps = 1.0 / mean;
        let spell = self.total;
        (self.total, self.frames) = (0.0, 0);
        if fps >= slow {
            self.slow = 0;
            if fps >= spare {
                self.steady += spell;
            }
            if self.step > Quality::best(self.weak) && self.steady >= self.patience[self.step - 1] {
                self.step -= 1;
                (self.settle, self.steady, self.trying) = (1.0, 0.0, true);
                log::info!(
                    "graphics: keeping up, trying {:?} at {:.2}",
                    STEPS[self.step].0,
                    STEPS[self.step].1
                );
            }
            return;
        }
        // One slow spell can be anything. Two in a row are the picture.
        self.slow += 1;
        if self.slow >= 2 && self.step + 1 < STEPS.len() {
            if self.trying && self.steady < 15.0 {
                self.patience[self.step] *= 2.0;
            }
            self.step += 1;
            (self.settle, self.steady, self.slow, self.trying) = (1.5, 0.0, 0, false);
            log::info!(
                "graphics: {:.1} ms a frame, stepping down to {:?} at {:.2}",
                mean * 1000.0,
                STEPS[self.step].0,
                STEPS[self.step].1
            );
        }
    }
}

/// Everything that draws, for one device and one target format.
pub struct Painter {
    pub renderer: Renderer,
    egui: EguiPainter,
    pub format: wgpu::TextureFormat,
    applied: Option<(Tier, f32)>,
    /// The place the renderer holds.
    place: Place,
    /// The next one, being got ready on a thread of its own.
    loading: Option<Loading>,
    /// The place last asked for, and how often it could not be loaded.
    failed: (Place, u8),
}

struct Loading {
    place: Place,
    thread: std::thread::JoinHandle<(Renderer, Stage)>,
}

/// A place that could not be loaded so often is not tried again until another has been asked for.
const TRIES: u8 = 2;

/// Reads a place and gets ready to draw it, on whatever thread it is called.
fn loader(
    gpu: &Gpu,
    format: wgpu::TextureFormat,
    tier: Tier,
    place: Place,
) -> impl FnOnce() -> (Renderer, Stage) + Send + 'static {
    let (device, queue) = (gpu.device.clone(), gpu.queue.clone());
    move || {
        let (library, store) = crate::render_glue::library(place);
        let stage = Stage::new(&library);
        let renderer = Renderer::of(&device, &queue, format, tier, place, &library, store);
        (renderer, stage)
    }
}

impl Painter {
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat, tier: Tier, place: Place) -> Painter {
        let renderer = Renderer::new(&gpu.device, &gpu.queue, format, tier, place);
        Painter::with(gpu, format, place, renderer)
    }

    /// The first painter, and the game's stage with it: whoever was last at the Bathhouse finds that behind the title.
    pub fn first(gpu: &Gpu, format: wgpu::TextureFormat, tier: Tier, game: &mut Game) -> Painter {
        let place = game.place();
        if place != game.stage_place() {
            let load = loader(gpu, format, tier, place);
            if let Ok((renderer, stage)) = catch_unwind(AssertUnwindSafe(load)) {
                game.take_stage(place, stage);
                return Painter::with(gpu, format, place, renderer);
            }
            log::error!("{place:?} could not be loaded");
        }
        Painter::new(gpu, format, tier, game.stage_place())
    }

    fn with(gpu: &Gpu, format: wgpu::TextureFormat, place: Place, renderer: Renderer) -> Painter {
        Painter {
            place,
            loading: None,
            failed: (place, 0),
            renderer,
            egui: EguiPainter::new(&gpu.device, format),
            format,
            applied: None,
        }
    }

    /// A surface in another format: pipelines are per format, egui's textures are kept.
    pub fn reformat(&mut self, gpu: &Gpu, format: wgpu::TextureFormat) {
        let tier = sev_render::Tier::High;
        self.renderer = Renderer::new(&gpu.device, &gpu.queue, format, tier, self.place);
        // What is on its way is for the old format.
        self.loading = None;
        self.egui.rebuild(&gpu.device, &gpu.queue, format);
        self.format = format;
        self.applied = None;
    }

    /// The game is to be somewhere else: get that place ready while the menus and the connection go on. Returns its stage once it is there;
    /// from then on the renderer draws that place. `now`: wait for it, the run is on.
    ///
    /// Reading a place takes one to three seconds on a phone, and after a second and a half without a word the others take us for lost.
    pub fn stand_in(&mut self, gpu: &Gpu, wanted: Place, now: bool) -> Option<(Place, Stage)> {
        if wanted != self.failed.0 {
            self.failed = (wanted, 0);
        }
        if wanted == self.place && self.loading.is_none() {
            return None;
        }
        // One at a time: whoever leafs through the places does not start four.
        if let Some(l) = self
            .loading
            .take_if(|l| l.thread.is_finished() || now && l.place == wanted)
        {
            let place = l.place;
            match l.thread.join() {
                Ok((renderer, stage)) if place == wanted => {
                    (self.renderer, self.place, self.applied) = (renderer, place, None);
                    return Some((place, stage));
                }
                Ok(_) => {}
                Err(_) => self.no_luck(place),
            }
        }
        if self.failed.1 >= TRIES {
            return None;
        }
        if wanted == self.place || self.loading.is_some() && !now {
            return None;
        }
        let tier = self.applied.map_or(Tier::High, |a| a.0);
        let load = loader(gpu, self.format, tier, wanted);
        if now {
            self.loading = None;
            let Ok((renderer, stage)) = catch_unwind(AssertUnwindSafe(load)) else {
                self.no_luck(wanted);
                return None;
            };
            (self.renderer, self.place, self.applied) = (renderer, wanted, None);
            return Some((wanted, stage));
        }
        match std::thread::Builder::new().name("place".into()).spawn(load) {
            Ok(thread) => {
                self.loading = Some(Loading {
                    place: wanted,
                    thread,
                })
            }
            Err(e) => log::warn!("no thread for {wanted:?}: {e}"),
        }
        None
    }

    fn no_luck(&mut self, place: Place) {
        let before = if self.failed.0 == place {
            self.failed.1
        } else {
            0
        };
        self.failed = (place, before + 1);
        log::error!("{place:?} could not be loaded");
    }

    /// The place that could not be loaded however often it was tried.
    pub fn given_up(&self) -> Option<Place> {
        (self.failed.1 >= TRIES).then_some(self.failed.0)
    }

    /// A frame that cannot be shown still has to hand egui's texture changes over.
    pub fn upload_only(&mut self, gpu: &Gpu, output: egui::FullOutput) {
        for (id, delta) in &output.textures_delta.set {
            self.egui.mirror(*id, delta);
            self.egui
                .renderer
                .update_texture(&gpu.device, &gpu.queue, *id, delta);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        gpu: &Gpu,
        view: &wgpu::TextureView,
        size: (u32, u32),
        quality: &Quality,
        scene: &Scene,
        ctx: &egui::Context,
        output: egui::FullOutput,
        ppp: f32,
    ) {
        self.renderer.resize(&gpu.device, size.0, size.1);
        if self.applied != Some((quality.tier, quality.scale)) {
            self.renderer
                .set_quality(&gpu.device, quality.tier, quality.scale);
            self.applied = Some((quality.tier, quality.scale));
        }
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        self.renderer
            .render(&gpu.device, &gpu.queue, &mut enc, view, scene);
        self.egui.paint(
            ctx,
            &gpu.device,
            &gpu.queue,
            &mut enc,
            view,
            size,
            ppp,
            output,
        );
        gpu.queue.submit(std::iter::once(enc.finish()));
    }
}

fn egui_renderer(device: &wgpu::Device, format: wgpu::TextureFormat) -> egui_wgpu::Renderer {
    egui_wgpu::Renderer::new(
        device,
        format,
        egui_wgpu::RendererOptions {
            msaa_samples: 1,
            depth_stencil_format: None,
            dithering: true,
            predictable_texture_filtering: false,
        },
    )
}

/// egui-wgpu with a CPU copy of every texture: egui sends the font atlas once and only patches it afterwards,
/// so a renderer rebuilt after Android takes the surface away must be given it whole.
pub struct EguiPainter {
    renderer: egui_wgpu::Renderer,
    textures: HashMap<egui::TextureId, (egui::ColorImage, egui::TextureOptions)>,
}

impl EguiPainter {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> EguiPainter {
        EguiPainter {
            renderer: egui_renderer(device, format),
            textures: HashMap::new(),
        }
    }

    fn rebuild(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) {
        self.renderer = egui_renderer(device, format);
        for (id, (image, options)) in &self.textures {
            self.renderer.update_texture(
                device,
                queue,
                *id,
                &egui::epaint::ImageDelta::full(image.clone(), *options),
            );
        }
    }

    fn mirror(&mut self, id: egui::TextureId, delta: &egui::epaint::ImageDelta) {
        let egui::ImageData::Color(image) = &delta.image;
        match delta.pos {
            None => {
                self.textures.insert(id, ((**image).clone(), delta.options));
            }
            Some([x0, y0]) => {
                let Some((dst, _)) = self.textures.get_mut(&id) else {
                    return;
                };
                let [w, h] = image.size;
                let [dw, dh] = dst.size;
                let n = w.min(dw.saturating_sub(x0));
                for y in 0..h.min(dh.saturating_sub(y0)) {
                    let d = (y0 + y) * dw + x0;
                    dst.pixels[d..d + n].copy_from_slice(&image.pixels[y * w..y * w + n]);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint(
        &mut self,
        ctx: &egui::Context,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        size: (u32, u32),
        ppp: f32,
        output: egui::FullOutput,
    ) {
        let desc = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [size.0, size.1],
            pixels_per_point: ppp,
        };
        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        for (id, delta) in &output.textures_delta.set {
            self.mirror(*id, delta);
            self.renderer.update_texture(device, queue, *id, delta);
        }
        self.renderer
            .update_buffers(device, queue, encoder, &jobs, &desc);
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.renderer
                .render(&mut pass.forget_lifetime(), &jobs, &desc);
        }
        for id in &output.textures_delta.free {
            self.textures.remove(id);
            self.renderer.free_texture(id);
        }
    }
}

/// Offscreen output format: sRGB, so the bytes read back are ready to save.
pub const SHOT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub struct Offscreen {
    texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    size: (u32, u32),
}

impl Offscreen {
    pub fn new(device: &wgpu::Device, w: u32, h: u32) -> Offscreen {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SHOT_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Offscreen {
            texture,
            view,
            size: (w, h),
        }
    }

    pub fn save_png(&self, gpu: &Gpu, path: &Path) -> Result<(), String> {
        let (w, h) = self.size;
        let row = (w * 4).div_ceil(256) * 256;
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue.submit(std::iter::once(enc.finish()));
        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let data = slice.get_mapped_range();
        let mut rgba: Vec<u8> = data
            .chunks(row as usize)
            .flat_map(|r| r[..(w * 4) as usize].iter().copied())
            .collect();
        drop(data);
        for px in rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut png = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        let mut writer = png.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(q: &mut Quality, seconds: f32, fps: f32) {
        for _ in 0..(seconds * fps) as u32 {
            q.update(Graphics::Auto, 1.0 / fps);
        }
    }

    /// A place is got ready beside the picture, never in its way; whoever changes their mind gets what they want in the end.
    #[test]
    fn a_place_is_read_while_the_picture_goes_on() {
        let Ok(gpu) = pollster::block_on(Gpu::new(instance(), None)) else {
            eprintln!("no graphics here: not tested");
            return;
        };
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let mut p = Painter::new(&gpu, format, Tier::Low, Place::Fair);
        let mut longest = 0.0f32;
        let mut ask = |p: &mut Painter, place, now| {
            let start = std::time::Instant::now();
            let got = p.stand_in(&gpu, place, now);
            if !now {
                longest = longest.max(start.elapsed().as_secs_f32());
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            got.map(|(place, _)| place)
        };
        assert_eq!(ask(&mut p, Place::Fair, false), None);
        assert!(p.loading.is_none(), "it is there already");
        let mut got = None;
        while got.is_none() {
            assert_eq!(p.place, Place::Fair);
            got = ask(&mut p, Place::Bath, false);
        }
        assert_eq!((got, p.place), (Some(Place::Bath), Place::Bath));
        // Off to the fair, and back again before it is there.
        assert_eq!(ask(&mut p, Place::Fair, false), None);
        while p.loading.is_some() {
            assert_eq!(ask(&mut p, Place::Bath, false), None);
        }
        assert_eq!(p.place, Place::Bath);
        // On its way when the run begins, and not even asked for.
        assert_eq!(ask(&mut p, Place::Fair, false), None);
        assert_eq!(ask(&mut p, Place::Fair, true), Some(Place::Fair));
        assert_eq!(ask(&mut p, Place::Bath, true), Some(Place::Bath));
        assert!(longest < 0.2, "the picture stood still for {longest} s");
    }

    #[test]
    fn a_rough_start_costs_nothing() {
        let mut q = Quality::start(false);
        q.update(Graphics::Auto, 0.9);
        run(&mut q, 6.0, 40.0);
        run(&mut q, 60.0, 60.0);
        assert_eq!(q.step, 0);
    }

    #[test]
    fn a_slow_phone_gets_a_lighter_picture_and_is_not_pestered() {
        let mut q = Quality::start(false);
        // Keeps up from the third step on.
        let mut slow = 0.0;
        for _ in 0..(600.0 * 50.0) as u32 {
            let interval = if q.step < 2 { 1.0 / 40.0 } else { 1.0 / 60.0 };
            q.update(Graphics::Auto, interval);
            if q.step < 2 {
                slow += interval;
            }
        }
        assert!(q.step == 2 || q.trying);
        assert!(slow < 60.0, "{slow} s of ten minutes too slow");
    }

    /// A OnePlus 8T in the busiest scene, as measured: only the medium tier keeps up with its display.
    #[test]
    fn a_phone_that_almost_keeps_up_gets_the_step_that_does() {
        let mut q = Quality::start(false);
        let mut smooth = 0.0;
        for _ in 0..(600.0 * 57.0) as u32 {
            let interval = 1.0 / [47.0, 48.0, 57.0, 59.1, 59.5, 59.5][q.step];
            q.update(Graphics::Auto, interval);
            if q.step == 3 {
                smooth += interval;
            }
        }
        assert!(
            smooth > 480.0,
            "only {smooth} s of ten minutes on the medium tier"
        );
    }

    /// The best step was too much for it twice. That says nothing about the way back up from the lowest.
    #[test]
    fn a_crowd_at_the_end_does_not_spoil_the_next_night() {
        let mut q = Quality::start(false);
        for _ in 0..(200.0 * 57.0) as u32 {
            let interval = 1.0 / if q.step == 0 { 48.0 } else { 60.0 };
            q.update(Graphics::Auto, interval);
        }
        while q.step < STEPS.len() - 1 {
            run(&mut q, 1.0, 45.0);
        }
        run(&mut q, 100.0, 60.0);
        assert!(q.step <= 1, "still at step {}", q.step);
    }

    #[test]
    fn the_picture_comes_back_after_a_busy_spell() {
        let mut q = Quality::start(false);
        run(&mut q, 13.0, 40.0);
        assert!(q.step > 0);
        run(&mut q, 90.0, 60.0);
        assert_eq!(q.step, 0);
    }
}
