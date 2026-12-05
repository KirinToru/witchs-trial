//! Core renderer types, viewport constants, aspect-ratio math, and backend selection.

use std::cmp::Ordering;
use glam::Vec2;

// World camera virtual resolution (16:9 aspect, 1.25x zoom compared to 640x360)
pub const WORLD_VIEWPORT_SIZE: Vec2 = Vec2::new(512.0, 288.0);
// UI and diagnostic HUD virtual resolution (16:9 aspect so menus and HUD never clip)
pub const UI_VIEWPORT_SIZE: Vec2 = Vec2::new(640.0, 360.0);

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

impl Vertex {
    //------------[Describe vertex buffer layout]-------------------
    pub fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: std::mem::size_of::<[f32; 2]>() as wgpu::BufferAddress,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: (std::mem::size_of::<[f32; 2]>() * 2) as wgpu::BufferAddress,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CameraUniform {
    pub view_proj: [f32; 16],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PsxUniforms {
    pub resolution: [f32; 2],
    pub virtual_scale: f32,
    pub shader_mode: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShaderMode {
    Psx,
    Crt,
    Off,
}

impl ShaderMode {
    //------------[Cycle forward through shader modes: PSX -> CRT -> OFF -> PSX]-------------------
    pub fn next(self) -> Self {
        match self {
            Self::Psx => Self::Crt,
            Self::Crt => Self::Off,
            Self::Off => Self::Psx,
        }
    }

    //------------[Cycle backward through shader modes: PSX -> OFF -> CRT -> PSX]-------------------
    pub fn prev(self) -> Self {
        match self {
            Self::Psx => Self::Off,
            Self::Off => Self::Crt,
            Self::Crt => Self::Psx,
        }
    }

    //------------[Get short display label for settings menu]-------------------
    pub fn label(self) -> &'static str {
        match self {
            Self::Psx => "PSX",
            Self::Crt => "CRT",
            Self::Off => "OFF",
        }
    }

    //------------[Convert shader mode to WGSL uniform integer code]-------------------
    pub fn as_u32(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Psx => 1,
            Self::Crt => 2,
        }
    }

    //------------[Get lowercase config string for settings.cfg]-------------------
    pub fn config_value(self) -> &'static str {
        match self {
            Self::Psx => "psx",
            Self::Crt => "crt",
            Self::Off => "off",
        }
    }

    //------------[Parse shader mode from settings.cfg value]-------------------
    pub fn parse_config(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "psx" => Some(Self::Psx),
            "crt" => Some(Self::Crt),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderPhase {
    World,
    Ui,
}

// One contiguous slice of vertices sharing a single texture and camera space
pub(super) struct DrawBatch {
    pub(super) texture_id: usize,
    pub(super) start_vertex: u32,
    pub(super) count: u32,
    pub(super) bind_group: wgpu::BindGroup,
    pub(super) use_ui_camera: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicsBackendOption {
    Auto,
    Vulkan,
    DirectX12,
    OpenGL,
    Metal,
}

impl GraphicsBackendOption {
    //------------[Convert option to wgpu backend flags]-------------------
    pub fn to_wgpu(self) -> wgpu::Backends {
        match self {
            Self::Auto => wgpu::Backends::all(),
            Self::Vulkan => wgpu::Backends::VULKAN,
            Self::DirectX12 => wgpu::Backends::DX12,
            Self::OpenGL => wgpu::Backends::GL,
            Self::Metal => wgpu::Backends::METAL,
        }
    }

    //------------[Get human-readable backend name]-------------------
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Vulkan => "Vulkan",
            Self::DirectX12 => "DirectX 12",
            Self::OpenGL => "OpenGL",
            Self::Metal => "Metal",
        }
    }

    //------------[List backends supported on current OS]-------------------
    pub fn available_backends() -> &'static [GraphicsBackendOption] {
        #[cfg(target_os = "windows")]
        {
            &[
                GraphicsBackendOption::Auto,
                GraphicsBackendOption::DirectX12,
                GraphicsBackendOption::Vulkan,
                GraphicsBackendOption::OpenGL,
            ]
        }
        #[cfg(target_os = "macos")]
        {
            &[
                GraphicsBackendOption::Auto,
                GraphicsBackendOption::Metal,
            ]
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            &[
                GraphicsBackendOption::Auto,
                GraphicsBackendOption::Vulkan,
                GraphicsBackendOption::OpenGL,
            ]
        }
    }

    //------------[Cycle to next backend option]-------------------
    pub fn next(self) -> Self {
        let available = Self::available_backends();
        if let Some(pos) = available.iter().position(|&b| b == self) {
            available[(pos + 1) % available.len()]
        } else {
            available[0]
        }
    }

    //------------[Cycle to previous backend option]-------------------
    pub fn prev(self) -> Self {
        let available = Self::available_backends();
        if let Some(pos) = available.iter().position(|&b| b == self) {
            if pos == 0 {
                available[available.len() - 1]
            } else {
                available[pos - 1]
            }
        } else {
            available[0]
        }
    }
}

//------------[Check whether camera uniform upload is required]-------------------
pub(crate) fn should_upload_camera_uniform(uploaded: Option<Vec2>, current: Vec2) -> bool {
    uploaded != Some(current)
}

//------------[Build 2D orthographic projection for virtual viewport]-------------------
pub(super) fn ortho_projection(viewport_size: Vec2) -> CameraUniform {
    // Guard against zero or negative sizes to prevent division by zero
    let right = viewport_size.x.max(1.0);
    let bottom = viewport_size.y.max(1.0);
    CameraUniform {
        view_proj: [
            2.0 / right, 0.0, 0.0, 0.0,
            0.0, -2.0 / bottom, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            -1.0, 1.0, 0.0, 1.0,
        ],
    }
}

//------------[Compute centered 16:9 viewport rectangle inside physical window]-------------------
pub(crate) fn compute_aspect_viewport(
    window_width: u32,
    window_height: u32,
) -> (f32, f32, f32, f32) {
    if window_width == 0 || window_height == 0 {
        return (0.0, 0.0, 0.0, 0.0);
    }

    // Compare aspect ratios using exact integer math so 1280x720 and 1920x1080 never get bars
    let w64 = window_width as u64;
    let h64 = window_height as u64;
    let (vp_w, vp_h) = match (w64 * 9).cmp(&(h64 * 16)) {
        Ordering::Equal => (window_width, window_height),
        Ordering::Greater => {
            // Window is wider than 16:9 (for example 21:9): add left and right pillarbox bars
            let scaled_w = ((h64 * 16 + 4) / 9).clamp(1, w64) as u32;
            (scaled_w, window_height)
        }
        Ordering::Less => {
            // Window is taller than 16:9 (for example 16:10 or 4:3): add top and bottom letterbox bars
            let scaled_h = ((w64 * 9 + 8) / 16).clamp(1, h64) as u32;
            (window_width, scaled_h)
        }
    };

    let vp_x = (window_width - vp_w) / 2;
    let vp_y = (window_height - vp_h) / 2;
    (vp_x as f32, vp_y as f32, vp_w as f32, vp_h as f32)
}
