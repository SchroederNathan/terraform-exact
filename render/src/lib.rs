//! Gladecraft render hooks: live GPU heightfield texture, custom displaced terrain,
//! volumetric clouds, dense wind-blown grass, and painterly foliage canopies.
use exact_game_render::hooks::{CustomMaterial, Pipelines};
use exact_game_render::{FrameView, HookGpu, Hooks, Needs, RenderError, RenderWorld};
use exact_gpu::wgpu;
use terraform_exact_logic::{GladeRenderData, GladeState, GRID_N, WATER_LEVEL, WORLD_HALF};

/// The reflected shader registry of render/shaders.
pub mod shaders {
    include!(concat!(env!("OUT_DIR"), "/shaders.rs"));
}

#[derive(Default)]
pub struct Passes {
    uniform: Option<wgpu::Buffer>,
    terrain_tex: Option<wgpu::Texture>,
    terrain_view: Option<wgpu::TextureView>,
    field_layout: Option<wgpu::BindGroupLayout>,
    field_group: Option<wgpu::BindGroup>,
    terrain_mat: Pipelines<Vec<CustomMaterial>>,
    uploaded_rev: u64,
}

impl Passes {
    fn ensure_field_resources(&mut self, gpu: &HookGpu<'_>) {
        if self.uniform.is_none() {
            let uniform = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glade uniform"),
                size: 48,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("glade terrain field"),
                size: wgpu::Extent3d {
                    width: GRID_N as u32,
                    height: GRID_N as u32,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = tex.create_view(&Default::default());
            let layout = gpu
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("glade field layout"),
                    entries: &[
                        wgpu::BindGroupLayoutEntry {
                            binding: 0,
                            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Uniform,
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 1,
                            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                            ty: wgpu::BindingType::Texture {
                                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                                view_dimension: wgpu::TextureViewDimension::D2,
                                multisampled: false,
                            },
                            count: None,
                        },
                    ],
                });
            let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glade field group"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                ],
            });
            self.uniform = Some(uniform);
            self.terrain_tex = Some(tex);
            self.terrain_view = Some(view);
            self.field_layout = Some(layout);
            self.field_group = Some(group);
            self.uploaded_rev = 0;
        }
    }

    fn prepare_terrain(&mut self, gpu: &HookGpu<'_>, generation: u32) {
        let Some(materials) = gpu.materials.as_ref() else {
            return;
        };
        let Some(material) = materials.material("terrain.model", 0) else {
            return;
        };
        let ready = [
            shaders::terrain_forward::NAME,
            shaders::terrain_shadow::NAME,
        ]
        .iter()
        .all(|name| exact_gpu::shaders::shader_source(name).is_some());
        if !ready {
            return;
        }
        let Some(layout) = self.field_layout.as_ref() else {
            return;
        };
        let Some(group) = self.field_group.as_ref() else {
            return;
        };
        let group = group.clone();
        self.terrain_mat.update(gpu.device, generation, || {
            let forward = gpu
                .device
                .create_shader_module(shaders::terrain_forward::module());
            let shadow = gpu
                .device
                .create_shader_module(shaders::terrain_shadow::module());
            vec![CustomMaterial {
                material,
                forward: materials.pipeline(
                    &forward,
                    layout,
                    shaders::terrain_forward::entry::TERRAIN_VS,
                    Some(shaders::terrain_forward::entry::TERRAIN_FS),
                    false,
                ),
                shadow: materials.pipeline(
                    &shadow,
                    layout,
                    shaders::terrain_shadow::entry::TERRAIN_SHADOW,
                    None,
                    true,
                ),
                resources: group,
            }]
        });
    }
}

impl Hooks for Passes {
    fn prepare(
        &mut self,
        gpu: &HookGpu<'_>,
        view: &FrameView<'_>,
        world: &RenderWorld<'_>,
    ) -> Result<(), RenderError> {
        self.ensure_field_resources(gpu);

        // Upload live terrain heightmap + clear/path masks whenever sculpted.
        let render_data = world
            .get::<GladeRenderData>("atmosphere")
            .map(|r| *r)
            .unwrap_or_default();

        if let (Some(tex), Some(state)) = (&self.terrain_tex, world.resource::<GladeState>()) {
            if self.uploaded_rev != state.terrain_rev {
                let packed = state.terrain.pack_gpu_rgba32f();
                let mut bytes = Vec::with_capacity(packed.len() * 4);
                for f in packed {
                    bytes.extend_from_slice(&f.to_le_bytes());
                }
                gpu.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &bytes,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some((GRID_N * 16) as u32),
                        rows_per_image: Some(GRID_N as u32),
                    },
                    wgpu::Extent3d {
                        width: GRID_N as u32,
                        height: GRID_N as u32,
                        depth_or_array_layers: 1,
                    },
                );
                self.uploaded_rev = state.terrain_rev;
            }
        }

        if let Some(uniform) = &self.uniform {
            let time = (world.tick() as f32 + view.frame.alpha) / world.hz() as f32;
            let words = [
                time,
                render_data.wind_strength.max(0.5),
                WORLD_HALF,
                GRID_N as f32,
                WATER_LEVEL,
                render_data.time_mode,
                render_data.cloud_coverage.max(0.4),
                0.0,
                render_data.brush_x,
                render_data.brush_z,
                render_data.brush_radius.max(0.5),
                render_data.brush_active,
            ];
            let mut bytes = Vec::with_capacity(words.len() * 4);
            for w in words {
                bytes.extend_from_slice(&w.to_le_bytes());
            }
            gpu.queue.write_buffer(uniform, 0, &bytes);
        }

        self.prepare_terrain(gpu, view.time.shader_generation);
        Ok(())
    }

    fn needs(&self) -> Needs {
        if self.terrain_mat.pending() {
            Needs::ANIMATE | Needs::PENDING
        } else {
            Needs::ANIMATE
        }
    }

    fn pending_reason(&self) -> &str {
        "glade terrain shaders compiling"
    }

    fn error(&self) -> Option<&str> {
        self.terrain_mat.error()
    }

    fn materials(&self) -> &[CustomMaterial] {
        self.terrain_mat.get().map_or(&[], Vec::as_slice)
    }
}
