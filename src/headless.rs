//! Scripted, windowless sessions: a real shell and real rendering, output to PNG.
//!
//!   type <text>      type text, one character every 60ms
//!   key <enter|backspace|ctrl-l|ctrl-c>
//!   wait <seconds>   let the simulation and the shell run
//!   quality <0-4> / material <0-4> / calm / meteor / hole / quake
//!   shot <file.png>  save a frame
//!   bench <frames>   print average frame time at the current quality
//!   expect <text>    fail unless the screen contains text
use crate::{default_quality, gpu::{Gpu, QUALITY}, Core, Opts};
use std::time::{Duration, Instant};

const FMT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

pub fn run(o: Opts) -> Result<(), String> {
    let path = o.script.clone().unwrap();
    let script = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    let (w, h) = o.size;
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .ok_or("no GPU found")?;
    let mut gpu = Gpu::new(&adapter, FMT)?;
    println!("adapter: {} ({:?}, {:?})", gpu.info.name, gpu.info.device_type, gpu.info.backend);
    let mut quality = o.quality.unwrap_or_else(|| default_quality(&gpu.info));
    let mut core = Core::new(&o, w, h)?;
    println!("grid: {}x{}", core.term.cols, core.term.rows);
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FMT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&Default::default());

    fn wait(core: &mut Core, secs: f32) {
        let n = (secs * 60.0).round().max(1.0) as u32;
        for _ in 0..n {
            core.tick(1.0 / 60.0);
            std::thread::sleep(Duration::from_millis(16));
        }
    }
    fn draw(core: &mut Core, gpu: &mut Gpu, view: &wgpu::TextureView, w: u32, h: u32, q: usize) {
        core.sim.hud = format!("{} -- FPS (HEADLESS)", QUALITY[q].name);
        let inst = core.sim.instances(&mut core.lib);
        let g = core.sim.globals(w, h);
        gpu.render(view, w, h, q, &core.lib, &inst, g);
    }

    for (no, line) in script.lines().enumerate() {
        let line = line.trim();
        let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
        let bad = || format!("line {}: bad command: {line}", no + 1);
        let idx = || arg.parse::<usize>().ok().filter(|n| *n <= 4).ok_or_else(bad);
        match cmd {
            "" | "#" => {}
            "type" => {
                for c in arg.chars() {
                    core.send(c.to_string().as_bytes());
                    wait(&mut core, 0.06);
                }
            }
            "key" => {
                let b: &[u8] = match arg {
                    "enter" => b"\r",
                    "backspace" => b"\x7f",
                    "ctrl-l" => b"\x0c",
                    "ctrl-c" => b"\x03",
                    _ => return Err(bad()),
                };
                core.send(b);
            }
            "wait" => wait(&mut core, arg.parse().map_err(|_| bad())?),
            "quality" => quality = idx()?,
            "material" => core.sim.material = idx()?,
            "calm" => core.sim.toggle_calm(),
            "meteor" => core.sim.meteor(1),
            "hole" => core.sim.black_hole(&core.audio),
            "quake" => core.sim.earthquake(1.5),
            "scroll" => core.set_scroll(arg.parse().map_err(|_| bad())?),
            "resize" => {
                let (c, r) = arg.split_once('x').ok_or_else(bad)?;
                core.resize(r.parse().map_err(|_| bad())?, c.parse().map_err(|_| bad())?);
            }
            "shot" => {
                draw(&mut core, &mut gpu, &view, w, h, quality);
                save(&gpu, &tex, w, h, arg)?;
                println!("saved {arg}");
            }
            "bench" => {
                let n: u32 = arg.parse().map_err(|_| bad())?;
                draw(&mut core, &mut gpu, &view, w, h, quality);
                gpu.device.poll(wgpu::Maintain::Wait);
                let t = Instant::now();
                for _ in 0..n {
                    core.tick(1.0 / 60.0);
                    draw(&mut core, &mut gpu, &view, w, h, quality);
                    gpu.device.poll(wgpu::Maintain::Wait);
                }
                let ms = t.elapsed().as_secs_f32() * 1000.0 / n as f32;
                println!("{:<10} {ms:8.1} ms/frame  {:6.1} fps", QUALITY[quality].name, 1000.0 / ms);
            }
            "expect" => {
                let s = core.term.parser.screen().contents();
                if !s.contains(arg) {
                    return Err(format!("line {}: expected {arg:?} on screen, got:\n{s}", no + 1));
                }
                println!("ok: {arg}");
            }
            _ => return Err(bad()),
        }
    }
    Ok(())
}

fn save(gpu: &Gpu, tex: &wgpu::Texture, w: u32, h: u32, path: &str) -> Result<(), String> {
    let stride = (w * 4).div_ceil(256) * 256;
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (stride * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: None },
        },
        tex.size(),
    );
    gpu.queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    gpu.device.poll(wgpu::Maintain::Wait);
    let data = buf.slice(..).get_mapped_range();
    let px: Vec<u8> = data.chunks(stride as usize).flat_map(|r| &r[..w as usize * 4]).copied().collect();
    image::save_buffer(path, &px, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string())
}
