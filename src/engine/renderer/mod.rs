//! Hardware-accelerated 2D batch renderer and 16:9 PSX post-processing compositor on wgpu.

mod draw;
mod pipeline;
pub mod types;

use std::sync::Arc;
use glam::Vec2;
use winit::window::Window;
use crate::engine::Texture;

pub use types::{
    GraphicsBackendOption, MAX_LIGHTS, PointLight, RenderPhase, ShaderMode, UI_VIEWPORT_SIZE,
    WORLD_VIEWPORT_SIZE,
};
pub(crate) use types::{
    FrameCompositePlan, choose_composite_plan, compute_aspect_viewport, select_visible_lights,
    should_upload_camera_uniform,
};

use types::{DrawBatch, LightUniforms, PsxUniforms, Vertex, ortho_projection};

pub struct WgpuRenderer {
    pub window: Arc<Window>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub surface: wgpu::Surface<'static>,
    pub surface_config: wgpu::SurfaceConfiguration,
    pub texture_bind_group_layout: wgpu::BindGroupLayout,
    pub active_backend_name: String,
    pub supported_present_modes: Vec<wgpu::PresentMode>,
    pub shader_mode: ShaderMode,
    pub lighting_enabled: bool,
    pub phase: RenderPhase,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    ui_camera_bind_group: wgpu::BindGroup,
    render_pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    vertex_buffer_capacity: usize,
    vertices: Vec<Vertex>,
    world_batches: Vec<DrawBatch>,
    overlay_batches: Vec<DrawBatch>,
    ui_batches: Vec<DrawBatch>,
    psx_uniform_buffer: wgpu::Buffer,
    lighting_only_psx_uniform_buffer: wgpu::Buffer,
    light_uniform_buffer: wgpu::Buffer,
    disabled_light_uniform_buffer: wgpu::Buffer,
    psx_bind_group_layout: wgpu::BindGroupLayout,
    psx_bind_group: wgpu::BindGroup,
    lighting_only_bind_group: wgpu::BindGroup,
    shader_only_bind_group: wgpu::BindGroup,
    psx_pipeline: wgpu::RenderPipeline,
    offscreen_view: wgpu::TextureView,
    compositor_view: wgpu::TextureView,
    offscreen_sampler: wgpu::Sampler,
    offscreen_size: (u32, u32),
    pub default_white: Texture,
    pub debug_font_texture: Texture,
    active_camera_pos: Vec2,
    active_camera_is_ui: bool,
    uploaded_viewport_size: Option<Vec2>,
}

impl WgpuRenderer {
    //------------[Create renderer with chosen graphics backend]-------------------
    pub fn new_with_backend(window: Arc<Window>, backend_opt: GraphicsBackendOption) -> Self {
        let size = window.inner_size();
        let width = size.width.max(1);
        let height = size.height.max(1);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: backend_opt.to_wgpu(),
            flags: wgpu::InstanceFlags::default(),
            backend_options: wgpu::BackendOptions::default(),
            display: None,
            memory_budget_thresholds: Default::default(),
        });
        let surface = instance
            .create_surface(window.clone())
            .expect("Failed to create wgpu surface");

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .expect("Failed to find supported graphics adapter");

        let active_backend_name = format!("{:?}", adapter.get_info().backend);

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("engine_device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::default(),
            trace: wgpu::Trace::Off,
            experimental_features: Default::default(),
        }))
        .expect("Failed to create wgpu device and command queue");

        let surface_caps = surface.get_capabilities(&adapter);
        let surface_format = surface_caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .or_else(|| surface_caps.formats.first().copied())
            .expect("Surface reported no supported texture formats");
        let alpha_mode = surface_caps
            .alpha_modes
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Auto);

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            color_space: Default::default(),
            width,
            height,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_config);

        // Allocate world camera buffer (uploaded lazily) and fixed 640x360 UI camera buffer
        let camera_layout = pipeline::create_camera_bind_group_layout(&device);
        let (camera_buffer, camera_bind_group) = pipeline::create_camera_buffer_and_bind_group(
            &device,
            &queue,
            &camera_layout,
            "camera_uniform_buffer",
            None,
        );
        let (_ui_camera_buffer, ui_camera_bind_group) =
            pipeline::create_camera_buffer_and_bind_group(
                &device,
                &queue,
                &camera_layout,
                "ui_camera_uniform_buffer",
                Some(UI_VIEWPORT_SIZE),
            );

        let texture_bind_group_layout = pipeline::create_texture_bind_group_layout(&device);
        let default_white = Texture::white_1x1(&device, &queue, &texture_bind_group_layout);
        let font_rgba = crate::engine::debug_font::create_font_bitmap_rgba();
        let debug_font_texture = Texture::from_rgba(
            &device,
            &queue,
            128,
            64,
            &font_rgba,
            &texture_bind_group_layout,
        );

        let render_pipeline = pipeline::create_world_pipeline(
            &device,
            surface_config.format,
            &camera_layout,
            &texture_bind_group_layout,
        );

        let initial_capacity = 4096;
        let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("engine_vertex_buffer"),
            size: (initial_capacity * std::mem::size_of::<Vertex>()) as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // Size both offscreen targets strictly to the active 16:9 content rectangle
        let (_, _, vp_w, vp_h) = compute_aspect_viewport(width, height);
        let content_w = (vp_w as u32).max(1);
        let content_h = (vp_h as u32).max(1);
        let offscreen_view = pipeline::create_offscreen_view(
            &device,
            surface_config.format,
            content_w,
            content_h,
            "offscreen_scene_texture",
        );
        // Intermediate lit target used only when full-bright overlays need PSX/CRT shading
        let compositor_view = pipeline::create_offscreen_view(
            &device,
            surface_config.format,
            content_w,
            content_h,
            "compositor_scene_texture",
        );
        let offscreen_sampler = pipeline::create_offscreen_sampler(&device);

        let default_shader_mode = ShaderMode::Psx;
        let psx_uniforms = pipeline::build_psx_uniforms(content_w, content_h, default_shader_mode);
        let psx_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("psx_uniform_buffer"),
            size: std::mem::size_of::<PsxUniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&psx_uniform_buffer, 0, bytemuck::cast_slice(&[psx_uniforms]));

        // Fixed shader_mode = 0u buffer for lighting-only passes without mid-frame overwrites
        let lighting_only_psx_uniforms =
            pipeline::build_psx_uniforms(content_w, content_h, ShaderMode::Off);
        let lighting_only_psx_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lighting_only_psx_uniform_buffer"),
            size: std::mem::size_of::<PsxUniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(
            &lighting_only_psx_uniform_buffer,
            0,
            bytemuck::cast_slice(&[lighting_only_psx_uniforms]),
        );

        let light_uniforms = LightUniforms::disabled();
        let light_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("light_uniform_buffer"),
            size: std::mem::size_of::<LightUniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(
            &light_uniform_buffer,
            0,
            bytemuck::cast_slice(&[light_uniforms]),
        );

        // Static disabled-lighting buffer uploaded once for the shader-only compositor pass
        let disabled_light_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("disabled_light_uniform_buffer"),
            size: std::mem::size_of::<LightUniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(
            &disabled_light_uniform_buffer,
            0,
            bytemuck::cast_slice(&[LightUniforms::disabled()]),
        );

        let psx_bind_group_layout = pipeline::create_psx_bind_group_layout(&device);
        let psx_bind_group = pipeline::create_psx_bind_group(
            &device,
            &psx_bind_group_layout,
            "psx_bind_group",
            &psx_uniform_buffer,
            &offscreen_view,
            &offscreen_sampler,
            &light_uniform_buffer,
        );
        let lighting_only_bind_group = pipeline::create_psx_bind_group(
            &device,
            &psx_bind_group_layout,
            "lighting_only_bind_group",
            &lighting_only_psx_uniform_buffer,
            &offscreen_view,
            &offscreen_sampler,
            &light_uniform_buffer,
        );
        let shader_only_bind_group = pipeline::create_psx_bind_group(
            &device,
            &psx_bind_group_layout,
            "shader_only_bind_group",
            &psx_uniform_buffer,
            &compositor_view,
            &offscreen_sampler,
            &disabled_light_uniform_buffer,
        );
        let psx_pipeline =
            pipeline::create_psx_pipeline(&device, surface_config.format, &psx_bind_group_layout);

        Self {
            window,
            device,
            queue,
            surface,
            surface_config,
            texture_bind_group_layout,
            active_backend_name,
            supported_present_modes: surface_caps.present_modes,
            shader_mode: default_shader_mode,
            lighting_enabled: false,
            phase: RenderPhase::World,
            camera_buffer,
            camera_bind_group,
            ui_camera_bind_group,
            render_pipeline,
            vertex_buffer,
            vertex_buffer_capacity: initial_capacity,
            vertices: Vec::with_capacity(initial_capacity),
            world_batches: Vec::new(),
            overlay_batches: Vec::new(),
            ui_batches: Vec::new(),
            psx_uniform_buffer,
            lighting_only_psx_uniform_buffer,
            light_uniform_buffer,
            disabled_light_uniform_buffer,
            psx_bind_group_layout,
            psx_bind_group,
            lighting_only_bind_group,
            shader_only_bind_group,
            psx_pipeline,
            offscreen_view,
            compositor_view,
            offscreen_sampler,
            offscreen_size: (content_w, content_h),
            default_white,
            debug_font_texture,
            active_camera_pos: Vec2::ZERO,
            active_camera_is_ui: false,
            uploaded_viewport_size: None,
        }
    }

    //------------[Reconfigure swapchain and offscreen targets after surface loss]-------------------
    pub fn reconfigure_surface(&mut self) {
        let current_size = self.window.inner_size();
        if current_size.width == 0 || current_size.height == 0 {
            return;
        }

        let size_changed = current_size.width != self.surface_config.width
            || current_size.height != self.surface_config.height;

        if size_changed {
            self.resize(current_size);
        } else {
            self.surface.configure(&self.device, &self.surface_config);
        }
    }

    //------------[Resize swapchain and rebuild 16:9 offscreen target if needed]-------------------
    pub fn resize(&mut self, new_size: winit::dpi::PhysicalSize<u32>) {
        if new_size.width == 0 || new_size.height == 0 {
            return;
        }

        self.surface_config.width = new_size.width;
        self.surface_config.height = new_size.height;
        self.surface.configure(&self.device, &self.surface_config);

        let (_, _, vp_w, vp_h) = compute_aspect_viewport(new_size.width, new_size.height);
        let content_size = ((vp_w as u32).max(1), (vp_h as u32).max(1));

        // Rebuild offscreen scene, compositor target, and bind groups only when 16:9 size changes
        if content_size != self.offscreen_size {
            self.offscreen_size = content_size;
            self.offscreen_view = pipeline::create_offscreen_view(
                &self.device,
                self.surface_config.format,
                content_size.0,
                content_size.1,
                "offscreen_scene_texture",
            );
            self.compositor_view = pipeline::create_offscreen_view(
                &self.device,
                self.surface_config.format,
                content_size.0,
                content_size.1,
                "compositor_scene_texture",
            );
            self.psx_bind_group = pipeline::create_psx_bind_group(
                &self.device,
                &self.psx_bind_group_layout,
                "psx_bind_group",
                &self.psx_uniform_buffer,
                &self.offscreen_view,
                &self.offscreen_sampler,
                &self.light_uniform_buffer,
            );
            self.lighting_only_bind_group = pipeline::create_psx_bind_group(
                &self.device,
                &self.psx_bind_group_layout,
                "lighting_only_bind_group",
                &self.lighting_only_psx_uniform_buffer,
                &self.offscreen_view,
                &self.offscreen_sampler,
                &self.light_uniform_buffer,
            );
            self.shader_only_bind_group = pipeline::create_psx_bind_group(
                &self.device,
                &self.psx_bind_group_layout,
                "shader_only_bind_group",
                &self.psx_uniform_buffer,
                &self.compositor_view,
                &self.offscreen_sampler,
                &self.disabled_light_uniform_buffer,
            );

            let uniforms =
                pipeline::build_psx_uniforms(content_size.0, content_size.1, self.shader_mode);
            self.queue
                .write_buffer(&self.psx_uniform_buffer, 0, bytemuck::cast_slice(&[uniforms]));

            let lighting_only_uniforms =
                pipeline::build_psx_uniforms(content_size.0, content_size.1, ShaderMode::Off);
            self.queue.write_buffer(
                &self.lighting_only_psx_uniform_buffer,
                0,
                bytemuck::cast_slice(&[lighting_only_uniforms]),
            );
        }
    }

    //------------[Get current physical window size]-------------------
    pub fn window_size(&self) -> Vec2 {
        Vec2::new(
            self.surface_config.width as f32,
            self.surface_config.height as f32,
        )
    }

    //------------[Update VSync present mode]-------------------
    pub fn set_vsync(&mut self, enabled: bool) {
        let mode = if enabled {
            if self.supported_present_modes.contains(&wgpu::PresentMode::Fifo) {
                wgpu::PresentMode::Fifo
            } else {
                wgpu::PresentMode::AutoVsync
            }
        } else if self
            .supported_present_modes
            .contains(&wgpu::PresentMode::Immediate)
        {
            wgpu::PresentMode::Immediate
        } else if self
            .supported_present_modes
            .contains(&wgpu::PresentMode::Mailbox)
        {
            wgpu::PresentMode::Mailbox
        } else {
            wgpu::PresentMode::AutoNoVsync
        };

        if self.surface_config.present_mode != mode {
            self.surface_config.present_mode = mode;
            self.surface.configure(&self.device, &self.surface_config);
        }
    }

    //------------[Select active camera offset and virtual projection space]-------------------
    pub fn set_camera(&mut self, camera_pos: Vec2, viewport_size: Vec2) {
        self.active_camera_pos = camera_pos;

        // Use the pre-uploaded 640x360 UI camera bind group without touching camera_buffer
        if viewport_size == UI_VIEWPORT_SIZE {
            self.active_camera_is_ui = true;
            return;
        }

        self.active_camera_is_ui = false;
        // Upload world projection matrix only when viewport size changes (camera_pos is applied on CPU)
        if should_upload_camera_uniform(self.uploaded_viewport_size, viewport_size) {
            let uniform = ortho_projection(viewport_size);
            self.queue.write_buffer(
                &self.camera_buffer,
                0,
                bytemuck::cast_slice(&[uniform]),
            );
            self.uploaded_viewport_size = Some(viewport_size);
        }
    }

    //------------[Begin new frame batch collection]-------------------
    pub fn begin_frame(&mut self) {
        self.phase = RenderPhase::World;
        self.vertices.clear();
        self.world_batches.clear();
        self.overlay_batches.clear();
        self.ui_batches.clear();
    }

    //------------[Switch draw queue to full-bright overlay phase routed through PSX/CRT]-------------------
    pub fn begin_overlay_phase(&mut self) {
        self.phase = RenderPhase::Overlay;
    }

    //------------[Switch draw queue to raw swapchain UI phase]-------------------
    pub fn begin_ui_phase(&mut self) {
        self.phase = RenderPhase::Ui;
    }

    //------------[Update post-processing shader mode and upload uniform only when changed]-------------------
    pub fn set_shader_mode(&mut self, mode: ShaderMode) {
        if self.shader_mode == mode {
            return;
        }
        self.shader_mode = mode;
        let uniforms = pipeline::build_psx_uniforms(
            self.offscreen_size.0,
            self.offscreen_size.1,
            self.shader_mode,
        );
        self.queue.write_buffer(
            &self.psx_uniform_buffer,
            0,
            bytemuck::cast_slice(&[uniforms]),
        );
    }

    //------------[Update world 2D point lights without redundant GPU writes when disabled]-------------------
    pub fn set_world_lights(
        &mut self,
        enabled: bool,
        camera_pos: Vec2,
        viewport_size: Vec2,
        lights: &[PointLight],
    ) {
        // Avoid writing the uniform buffer every frame when lighting remains off (e.g. menus)
        if !enabled && !self.lighting_enabled {
            return;
        }
        self.lighting_enabled = enabled;
        let uniforms = if enabled {
            let visible = select_visible_lights(camera_pos, viewport_size, lights, MAX_LIGHTS);
            LightUniforms::from_visible(camera_pos, viewport_size, &visible)
        } else {
            LightUniforms::disabled()
        };
        self.queue.write_buffer(
            &self.light_uniform_buffer,
            0,
            bytemuck::cast_slice(&[uniforms]),
        );
    }

    //------------[Encode one batch list into a render pass with optional 16:9 viewport]-------------------
    fn encode_batch_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        label: &str,
        target_view: &wgpu::TextureView,
        load_op: wgpu::LoadOp<wgpu::Color>,
        viewport: Option<(f32, f32, f32, f32)>,
        batches: &[DrawBatch],
    ) {
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: load_op,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        if let Some((x, y, w, h)) = viewport {
            render_pass.set_viewport(x, y, w, h, 0.0, 1.0);
            render_pass.set_scissor_rect(x as u32, y as u32, w as u32, h as u32);
        }

        render_pass.set_pipeline(&self.render_pipeline);
        render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));

        let mut bound_ui_camera: Option<bool> = None;
        for batch in batches {
            if bound_ui_camera != Some(batch.use_ui_camera) {
                let camera_group = if batch.use_ui_camera {
                    &self.ui_camera_bind_group
                } else {
                    &self.camera_bind_group
                };
                render_pass.set_bind_group(0, camera_group, &[]);
                bound_ui_camera = Some(batch.use_ui_camera);
            }
            render_pass.set_bind_group(1, &batch.bind_group, &[]);
            render_pass.draw(batch.start_vertex..(batch.start_vertex + batch.count), 0..1);
        }
    }

    //------------[Encode one fullscreen post-processing or lighting pass]-------------------
    fn encode_fullscreen_post_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        label: &str,
        target_view: &wgpu::TextureView,
        load_op: wgpu::LoadOp<wgpu::Color>,
        viewport: Option<(f32, f32, f32, f32)>,
        bind_group: &wgpu::BindGroup,
    ) {
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: load_op,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        if let Some((x, y, w, h)) = viewport {
            render_pass.set_viewport(x, y, w, h, 0.0, 1.0);
            render_pass.set_scissor_rect(x as u32, y as u32, w as u32, h as u32);
        }
        render_pass.set_pipeline(&self.psx_pipeline);
        render_pass.set_bind_group(0, bind_group, &[]);
        render_pass.draw(0..3, 0..1);
    }

    //------------[Draw batch lists directly onto swapchain inside centered 16:9 viewport]-------------------
    fn encode_direct_sequence(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        swapchain_view: &wgpu::TextureView,
        black_clear: wgpu::LoadOp<wgpu::Color>,
        aspect_vp: (f32, f32, f32, f32),
        include_world: bool,
    ) {
        let mut drawn = false;
        if include_world && !self.world_batches.is_empty() {
            self.encode_batch_pass(
                encoder,
                "world_direct_render_pass",
                swapchain_view,
                black_clear,
                Some(aspect_vp),
                &self.world_batches,
            );
            drawn = true;
        }
        if !self.overlay_batches.is_empty() {
            let load_op = if drawn { wgpu::LoadOp::Load } else { black_clear };
            self.encode_batch_pass(
                encoder,
                "overlay_direct_render_pass",
                swapchain_view,
                load_op,
                Some(aspect_vp),
                &self.overlay_batches,
            );
            drawn = true;
        }
        if !self.ui_batches.is_empty() {
            let load_op = if drawn { wgpu::LoadOp::Load } else { black_clear };
            self.encode_batch_pass(
                encoder,
                "ui_direct_render_pass",
                swapchain_view,
                load_op,
                Some(aspect_vp),
                &self.ui_batches,
            );
            drawn = true;
        }
        if !drawn {
            let _ = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clear_render_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: swapchain_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: black_clear,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        }
    }

    //------------[Submit frame batches to GPU and present swapchain]-------------------
    pub fn end_frame(&mut self) -> bool {
        // Acquire swapchain frame BEFORE writing vertex staging buffers
        let (output, suboptimal) = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(tex) => (tex, false),
            wgpu::CurrentSurfaceTexture::Suboptimal(tex) => (tex, true),
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                log::warn!("Swapchain outdated or lost; reconfiguring surface");
                self.reconfigure_surface();
                let _ = self.device.poll(wgpu::PollType::Poll);
                return false;
            }
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => {
                let _ = self.device.poll(wgpu::PollType::Poll);
                return false;
            }
        };
        let swapchain_view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        if !self.vertices.is_empty() {
            if self.vertices.len() > self.vertex_buffer_capacity {
                self.vertex_buffer_capacity = self.vertices.len() * 2;
                self.vertex_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("engine_vertex_buffer_expanded"),
                    size: (self.vertex_buffer_capacity * std::mem::size_of::<Vertex>())
                        as wgpu::BufferAddress,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            }

            self.queue.write_buffer(
                &self.vertex_buffer,
                0,
                bytemuck::cast_slice(&self.vertices),
            );
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("engine_render_encoder"),
            });

        let black_clear = wgpu::LoadOp::Clear(wgpu::Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        });
        let aspect_vp =
            compute_aspect_viewport(self.surface_config.width, self.surface_config.height);
        let has_valid_vp = aspect_vp.2 >= 1.0 && aspect_vp.3 >= 1.0;

        if has_valid_vp {
            let plan = choose_composite_plan(
                self.shader_mode,
                self.lighting_enabled,
                !self.overlay_batches.is_empty(),
            );
            match plan {
                FrameCompositePlan::Direct => {
                    // Draw World, Overlay, and Ui directly inside centered 16:9 area
                    self.encode_direct_sequence(
                        &mut encoder,
                        &swapchain_view,
                        black_clear,
                        aspect_vp,
                        true,
                    );
                }
                FrameCompositePlan::SinglePostPass => {
                    // Draw World (and any unlit Overlay) to offscreen, then run one post pass
                    let mut offscreen_drawn = false;
                    if !self.world_batches.is_empty() {
                        self.encode_batch_pass(
                            &mut encoder,
                            "world_offscreen_render_pass",
                            &self.offscreen_view,
                            black_clear,
                            None,
                            &self.world_batches,
                        );
                        offscreen_drawn = true;
                    }
                    if !self.overlay_batches.is_empty() {
                        let load_op = if offscreen_drawn {
                            wgpu::LoadOp::Load
                        } else {
                            black_clear
                        };
                        self.encode_batch_pass(
                            &mut encoder,
                            "overlay_offscreen_render_pass",
                            &self.offscreen_view,
                            load_op,
                            None,
                            &self.overlay_batches,
                        );
                        offscreen_drawn = true;
                    }

                    if offscreen_drawn {
                        self.encode_fullscreen_post_pass(
                            &mut encoder,
                            "psx_post_render_pass",
                            &swapchain_view,
                            black_clear,
                            Some(aspect_vp),
                            &self.psx_bind_group,
                        );
                        if !self.ui_batches.is_empty() {
                            self.encode_batch_pass(
                                &mut encoder,
                                "ui_render_pass",
                                &swapchain_view,
                                wgpu::LoadOp::Load,
                                Some(aspect_vp),
                                &self.ui_batches,
                            );
                        }
                    } else {
                        self.encode_direct_sequence(
                            &mut encoder,
                            &swapchain_view,
                            black_clear,
                            aspect_vp,
                            false,
                        );
                    }
                }
                FrameCompositePlan::LightingThenDirectOverlay => {
                    // Light World onto swapchain without retro shader, then draw bright Overlay and Ui
                    if !self.world_batches.is_empty() {
                        self.encode_batch_pass(
                            &mut encoder,
                            "world_offscreen_render_pass",
                            &self.offscreen_view,
                            black_clear,
                            None,
                            &self.world_batches,
                        );
                        self.encode_fullscreen_post_pass(
                            &mut encoder,
                            "lighting_only_present_pass",
                            &swapchain_view,
                            black_clear,
                            Some(aspect_vp),
                            &self.lighting_only_bind_group,
                        );
                        if !self.overlay_batches.is_empty() {
                            self.encode_batch_pass(
                                &mut encoder,
                                "overlay_direct_render_pass",
                                &swapchain_view,
                                wgpu::LoadOp::Load,
                                Some(aspect_vp),
                                &self.overlay_batches,
                            );
                        }
                        if !self.ui_batches.is_empty() {
                            self.encode_batch_pass(
                                &mut encoder,
                                "ui_render_pass",
                                &swapchain_view,
                                wgpu::LoadOp::Load,
                                Some(aspect_vp),
                                &self.ui_batches,
                            );
                        }
                    } else {
                        self.encode_direct_sequence(
                            &mut encoder,
                            &swapchain_view,
                            black_clear,
                            aspect_vp,
                            false,
                        );
                    }
                }
                FrameCompositePlan::SplitLightingAndShader => {
                    // Step 1+2: Render World to offscreen and apply lighting only into compositor_view
                    let mut compositor_drawn = false;
                    if !self.world_batches.is_empty() {
                        self.encode_batch_pass(
                            &mut encoder,
                            "world_offscreen_render_pass",
                            &self.offscreen_view,
                            black_clear,
                            None,
                            &self.world_batches,
                        );
                        self.encode_fullscreen_post_pass(
                            &mut encoder,
                            "lighting_to_compositor_pass",
                            &self.compositor_view,
                            black_clear,
                            None,
                            &self.lighting_only_bind_group,
                        );
                        compositor_drawn = true;
                    }

                    // Step 3: Draw full-brightness overlays on top of lit world in compositor_view
                    let overlay_load = if compositor_drawn {
                        wgpu::LoadOp::Load
                    } else {
                        black_clear
                    };
                    self.encode_batch_pass(
                        &mut encoder,
                        "overlay_compositor_render_pass",
                        &self.compositor_view,
                        overlay_load,
                        None,
                        &self.overlay_batches,
                    );

                    // Step 4: Apply PSX/CRT shader onto swapchain with lighting disabled
                    self.encode_fullscreen_post_pass(
                        &mut encoder,
                        "shader_only_present_pass",
                        &swapchain_view,
                        black_clear,
                        Some(aspect_vp),
                        &self.shader_only_bind_group,
                    );

                    // Step 5: Draw raw [F3 DEBUG] text HUD directly on swapchain if present
                    if !self.ui_batches.is_empty() {
                        self.encode_batch_pass(
                            &mut encoder,
                            "ui_render_pass",
                            &swapchain_view,
                            wgpu::LoadOp::Load,
                            Some(aspect_vp),
                            &self.ui_batches,
                        );
                    }
                }
            }
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        self.queue.present(output);

        if suboptimal {
            self.reconfigure_surface();
        }
        // Poll without blocking so finished staging buffers are freed immediately
        let _ = self.device.poll(wgpu::PollType::Poll);
        true
    }
}
