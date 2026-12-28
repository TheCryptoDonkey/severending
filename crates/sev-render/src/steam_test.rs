//! The steam's edge, measured by running the shader's own code.

use crate::renderer::{noise_texels, NOISE_SIZE};
use wgpu::util::DeviceExt;

const RUN: &str = "
@group(0) @binding(0) var<storage, read> inputs: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> outputs: array<f32>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let n = id.x;
    if (n >= arrayLength(&outputs)) {
        return;
    }
    let at = inputs[n * 2u];
    outputs[n] = steam_at_floor(at.xy, inputs[n * 2u + 1u], at.z).x;
}
";

/// Half metres across and down the hall and a little beyond.
const ACROSS: usize = 101;
const DOWN: usize = 77;

fn spot(x: usize, z: usize) -> (f32, f32) {
    (x as f32 * 0.5 - 25.0, z as f32 * 0.5 - 19.0)
}

/// How much of the floor the steam hides, at every half metre, for each pair of quarters and time.
fn run(cases: &[([f32; 4], f32)]) -> Vec<Vec<f32>> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        pollster::block_on(instance.request_adapter(&Default::default())).expect("adapter");
    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default())).expect("device");
    let noise = device.create_texture_with_data(
        &queue,
        &wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: NOISE_SIZE,
                height: NOISE_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &noise_texels(),
    );
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let mut inputs: Vec<[f32; 4]> = Vec::new();
    for &(thick, time) in cases {
        for z in 0..DOWN {
            for x in 0..ACROSS {
                let (px, pz) = spot(x, z);
                inputs.push([px, pz, time, 0.0]);
                inputs.push(thick);
            }
        }
    }
    let size = (inputs.len() / 2 * 4) as u64;
    let input = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&inputs),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let buffer = |usage| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage,
            mapped_at_creation: false,
        })
    };
    let output = buffer(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
    let back = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(format!("{}\n{RUN}", crate::shaders::STEAM).into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let view = noise.create_view(&Default::default());
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: input.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: output.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups((inputs.len() as u32 / 2).div_ceil(64), 1, 1);
    }
    encoder.copy_buffer_to_buffer(&output, 0, &back, 0, size);
    queue.submit([encoder.finish()]);
    back.slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    let data = back.slice(..).get_mapped_range();
    let all: &[f32] = bytemuck::cast_slice(&data);
    all.chunks(ACROSS * DOWN).map(<[f32]>::to_vec).collect()
}

#[test]
fn the_steam_has_a_soft_edge_round_the_whole_of_its_quarter() {
    // One quarter full, one thickening, two facing each other, and a change from one to the next; at several times.
    let fills = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 0.5, 0.0, 0.0],
        [1.0, 0.0, 1.0, 0.0],
        [0.0, 0.3, 0.7, 0.0],
    ];
    let cases: Vec<([f32; 4], f32)> = fills
        .iter()
        .flat_map(|&f| [0.0, 7.3, 41.0, 233.0].map(|t| (f, t)))
        .collect();
    // Widest step between neighbours in the open hall, and anywhere: the water, the bridge mouths and the walls included.
    let (mut open, mut anywhere) = (0.0f32, 0.0f32);
    for (field, &(thick, _)) in run(&cases).iter().zip(&cases) {
        let at = |x: usize, z: usize| field[z * ACROSS + x];
        for z in 0..DOWN - 1 {
            for x in 0..ACROSS - 1 {
                let step = (at(x, z) - at(x + 1, z))
                    .abs()
                    .max((at(x, z) - at(x, z + 1)).abs());
                anywhere = anywhere.max(step);
                let (px, pz) = spot(x, z);
                if px.abs() > 10.0 || pz.abs() > 7.0 {
                    open = open.max(step);
                }
                // The rules' quarter lies inside what looks like steam, up to the walls and clear of the pool.
                let quarter = match (px < 0.0, pz < 0.0) {
                    (true, true) => 0,
                    (false, true) => 1,
                    (false, false) => 2,
                    (true, false) => 3,
                };
                let inside =
                    px.abs() <= 22.0 && pz.abs() <= 16.0 && (px.abs() >= 9.0 || pz.abs() >= 6.0);
                if inside && thick[quarter] >= 1.0 {
                    assert!(at(x, z) > 0.34, "{thick:?} at {px}, {pz}: {}", at(x, z));
                }
                // Two bridges, clear from end to end.
                if (px.abs() - 4.0).abs() <= 1.2 && pz.abs() <= 5.0 {
                    assert!(at(x, z) == 0.0, "{px}, {pz}: {}", at(x, z));
                }
            }
        }
    }
    println!("widest step over half a metre: {open:.3} in the open hall, {anywhere:.3} anywhere");
    assert!(open < 0.11, "{open}");
    assert!(anywhere < 0.31, "{anywhere}");
}
