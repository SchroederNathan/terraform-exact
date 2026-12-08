//! Gladecraft render hooks: live GPU heightfield texture, custom displaced terrain,
//! volumetric 3D raymarched clouds, and dense wind-blown grass blades.
mod clouds;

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

    cloud_tex: Option<wgpu::Texture>,
    cloud_view: Option<wgpu::TextureView>,
    cloud_sampler: Option<wgpu::Sampler>,
    sky_layout: Option<wgpu::BindGroupLayout>,
    sky_group: Option<wgpu::BindGroup>,
    sky_pipe: Pipelines<wgpu::RenderPipeline>,
    frame_group: Option<wgpu::BindGroup>,

    materials_pipe: Pipelines<Vec<CustomMaterial>>,
    uploaded_rev: u64,
}

impl Passes {
    fn ensure_resources(&mut self, gpu: &HookGpu<'_>) {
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

            // 3D volumetric Perlin-Worley cloud noise texture.
            let cn = clouds::CLOUD_TEX_SIZE;
            let cloud_bytes = clouds::build_cloud_volume_rgba8();
            let cloud_tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("glade volumetric cloud noise"),
                size: wgpu::Extent3d {
                    width: cn,
                    height: cn,
                    depth_or_array_layers: cn,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &cloud_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &cloud_bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(cn * 4),
                    rows_per_image: Some(cn),
                },
                wgpu::Extent3d {
                    width: cn,
                    height: cn,
                    depth_or_array_layers: cn,
                },
            );
            let cloud_view = cloud_tex.create_view(&Default::default());
            let cloud_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("glade cloud sampler"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                address_mode_w: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            });
            let sky_layout = gpu
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("glade sky clouds layout"),
                    entries: &[
                        wgpu::BindGroupLayoutEntry {
                            binding: 0,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Uniform,
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 1,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Texture {
                                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                                view_dimension: wgpu::TextureViewDimension::D3,
                                multisampled: false,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 2,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                            count: None,
                        },
                    ],
                });
            let sky_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glade sky clouds group"),
                layout: &sky_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&cloud_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&cloud_sampler),
                    },
                ],
            });

            self.uniform = Some(uniform);
            self.terrain_tex = Some(tex);
            self.terrain_view = Some(view);
            self.field_layout = Some(layout);
            self.field_group = Some(group);
            self.cloud_tex = Some(cloud_tex);
            self.cloud_view = Some(cloud_view);
            self.cloud_sampler = Some(cloud_sampler);
            self.sky_layout = Some(sky_layout);
            self.sky_group = Some(sky_group);
            self.uploaded_rev = 0;
        }
    }

    fn prepare_custom_materials(&mut self, gpu: &HookGpu<'_>, generation: u32) {
        let Some(materials) = gpu.materials.as_ref() else {
            return;
        };
        let Some(terrain_mat) = materials.material("terrain.model", 0) else {
            return;
        };
        let Some(grass_mat) = materials.material("grass_patch.model", 0) else {
            return;
        };
        let ready = [
            shaders::terrain_forward::NAME,
            shaders::terrain_shadow::NAME,
            shaders::grass_forward::NAME,
            shaders::grass_shadow::NAME,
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
        let terrain_group = group.clone();
        let grass_group = group.clone();
        self.materials_pipe.update(gpu.device, generation, || {
            let t_fwd = gpu
                .device
                .create_shader_module(shaders::terrain_forward::module());
            let t_shd = gpu
                .device
                .create_shader_module(shaders::terrain_shadow::module());
            let g_fwd = gpu
                .device
                .create_shader_module(shaders::grass_forward::module());
            let g_shd = gpu
                .device
                .create_shader_module(shaders::grass_shadow::module());
            vec![
                CustomMaterial {
                    material: terrain_mat,
                    forward: materials.pipeline(
                        &t_fwd,
                        layout,
                        shaders::terrain_forward::entry::TERRAIN_VS,
                        Some(shaders::terrain_forward::entry::TERRAIN_FS),
                        false,
                    ),
                    shadow: materials.pipeline(
                        &t_shd,
                        layout,
                        shaders::terrain_shadow::entry::TERRAIN_SHADOW,
                        None,
                        true,
                    ),
                    resources: terrain_group,
                },
                CustomMaterial {
                    material: grass_mat,
                    forward: materials.pipeline(
                        &g_fwd,
                        layout,
                        shaders::grass_forward::entry::GRASS_VS,
                        Some(shaders::grass_forward::entry::GRASS_FS),
                        false,
                    ),
                    shadow: materials.pipeline(
                        &g_shd,
                        layout,
                        shaders::grass_shadow::entry::GRASS_SHADOW,
                        None,
                        true,
                    ),
                    resources: grass_group,
                },
            ]
        });
    }

    fn prepare_sky(&mut self, gpu: &HookGpu<'_>, view: &FrameView<'_>) {
        if exact_gpu::shaders::shader_source(shaders::sky_clouds::NAME).is_none() {
            return;
        }
        let Some(sky_layout) = self.sky_layout.as_ref() else {
            return;
        };
        self.sky_pipe
            .update(gpu.device, view.time.shader_generation, || {
                let module = gpu.device.create_shader_module(shaders::sky_clouds::module());
                let layout = gpu
                    .device
                    .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: Some("glade volumetric sky"),
                        bind_group_layouts: &[Some(gpu.frame_layout), Some(sky_layout)],
                        immediate_size: 0,
                    });
                gpu.device
                    .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                        label: Some("glade volumetric sky"),
                        layout: Some(&layout),
                        vertex: wgpu::VertexState {
                            module: &module,
                            entry_point: Some(shaders::sky_clouds::entry::SKY_VS),
                            buffers: &[],
                            compilation_options: Default::default(),
                        },
                        fragment: Some(wgpu::FragmentState {
                            module: &module,
                            entry_point: Some(shaders::sky_clouds::entry::SKY_FS),
                            targets: &[Some(view.color_format.into())],
                            compilation_options: Default::default(),
                        }),
                        primitive: Default::default(),
                        depth_stencil: Some(wgpu::DepthStencilState {
                            format: view.depth_format,
                            depth_write_enabled: Some(false),
                            depth_compare: Some(wgpu::CompareFunction::LessEqual),
                            stencil: Default::default(),
                            bias: Default::default(),
                        }),
                        multisample: wgpu::MultisampleState {
                            count: view.sample_count,
                            ..Default::default()
                        },
                        multiview_mask: None,
                        cache: None,
                    })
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
        self.ensure_resources(gpu);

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

        self.prepare_custom_materials(gpu, view.time.shader_generation);
        self.prepare_sky(gpu, view);
        self.frame_group = Some(gpu.frame_binding.clone());
        Ok(())
    }

    fn needs(&self) -> Needs {
        if self.materials_pipe.pending() || self.sky_pipe.pending() {
            Needs::ANIMATE | Needs::PENDING
        } else {
            Needs::ANIMATE
        }
    }

    fn pending_reason(&self) -> &str {
        "glade terrain, grass, and volumetric cloud shaders compiling"
    }

    fn error(&self) -> Option<&str> {
        self.sky_pipe.error().or(self.materials_pipe.error())
    }

    fn materials(&self) -> &[CustomMaterial] {
        self.materials_pipe.get().map_or(&[], Vec::as_slice)
    }

    fn background(
        &mut self,
        pass: &mut wgpu::RenderPass<'_>,
        _: &FrameView<'_>,
    ) -> Result<(), RenderError> {
        if let (Some(pipe), Some(frame), Some(sky_group)) =
            (self.sky_pipe.get(), &self.frame_group, &self.sky_group)
        {
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, frame, &[]);
            pass.set_bind_group(1, sky_group, &[]);
            pass.draw(0..3, 0..1);
        }
        Ok(())
    }
}
