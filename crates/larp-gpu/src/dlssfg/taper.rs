//! The motion vectors FSR frame generation is given, eased off at the
//! screen's edges (`LARP_FG_EDGE_TAPER`, on by default).
//!
//! FSR's interpolation (`computeInterpolatedColor` in the FidelityFX SDK's
//! `ffx_frameinterpolation.h`, the same in its latest release) blends the
//! previous and the current picture half and half, until the motion says a
//! pixel's content is off the screen in one of them (`bPosOutside`,
//! `bNegOutside`): from there it takes the other picture alone. The switch
//! is a hard one, at about half a frame's motion in from the edges, so when
//! the camera moves fast at a low frame rate it draws a frame around the
//! picture's bottom and sides wherever the two pictures differ there. In
//! this title they do, always: it darkens the picture toward the bottom and
//! the sides, fixed to the screen, while the road moves under that.
//!
//! Here each vector is shortened, keeping its direction, just enough that
//! half of it, both ways, stays on the screen. Away from the edges the
//! vectors are the title's; at the edges the blend stays half and half, and
//! the content there moves a little slower in the generated pictures than
//! it should, with no line where the blend would have switched.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::{INPUT_REST, held, texture};
use crate::host::transition;

const GROUP_DIM: u32 = 8;
/// Root constants: the used part's size, the vectors' scale to pixels, and
/// the texture's size.
const CONSTANTS: u32 = 6;
/// Pairs of views (the title's vectors, ours) used in turn: more than the
/// generation lists that can be recorded and not yet run.
const PAIRS: u32 = 16;

const SOURCE: &str = r"
cbuffer Params : register(b0) {
    uint used_x;
    uint used_y;
    float scale_x;
    float scale_y;
    uint width;
    uint height;
};
Texture2D<float2> vectors : register(t0);
RWTexture2D<float2> eased : register(u0);

float fits(float half_motion, float room) {
    return half_motion > room ? room / max(half_motion, 0.000001) : 1.0;
}

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= width || id.y >= height) {
        return;
    }
    float2 v = vectors[id.xy];
    if (id.x >= used_x || id.y >= used_y) {
        eased[id.xy] = v;
        return;
    }
    // Half the motion, in pixels, is how far the interpolated picture's
    // samples are from this pixel, one each way.
    float hx = abs(0.5 * v.x * scale_x);
    float hy = abs(0.5 * v.y * scale_y);
    float ax = float(id.x) + 0.5;
    float ay = float(id.y) + 0.5;
    float rx = min(ax, float(used_x) - ax);
    float ry = min(ay, float(used_y) - ay);
    eased[id.xy] = v * min(fits(hx, rx), fits(hy, ry));
}
";

/// Whether the vectors are eased off at the edges: `LARP_FG_EDGE_TAPER=0`
/// gives FSR the title's own.
pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = !std::env::var("LARP_FG_EDGE_TAPER").is_ok_and(|v| matches!(v.trim(), "0" | "off"));
        tracing::info!(
            on,
            "FSR frame generation: motion vectors eased off at the screen's edges, against the line where FSR \
             switches to one picture (LARP_FG_EDGE_TAPER=0 for the title's own)"
        );
        on
    })
}

static GIVEN_UP: AtomicBool = AtomicBool::new(false);

fn give_up(why: String) {
    if !GIVEN_UP.swap(true, Relaxed) {
        tracing::warn!("FSR frame generation: the motion vectors are given as the title's, not eased off at the edges: {why}");
    }
}

struct Pass {
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

fn pass(device: &ID3D12Device) -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| Pass::new(device).map_err(|e| give_up(format!("its pass could not be made ({e})"))).ok())
        .as_ref()
}

impl Pass {
    fn new(device: &ID3D12Device) -> windows::core::Result<Pass> {
        use windows::core::s;
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let range = |kind, at| D3D12_DESCRIPTOR_RANGE {
            RangeType: kind,
            NumDescriptors: 1,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: at,
        };
        let ranges = [range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 0), range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, 1)];
        let params = [
            crate::host::root_param_constants(0, CONSTANTS),
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                        NumDescriptorRanges: ranges.len() as u32,
                        pDescriptorRanges: ranges.as_ptr(),
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 0,
            pStaticSamplers: std::ptr::null(),
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        let code = crate::host::compile(SOURCE, s!("main"), s!("cs_5_1"))?;
        // SAFETY: the descriptions point at live parameters, ranges and
        // code; the blob's bytes are used before it is dropped.
        unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let blob = blob.ok_or_else(windows::core::Error::empty)?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
            let pipeline = device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            })?;
            let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: PAIRS * 2,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?;
            Ok(Pass {
                cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                step: device.GetDescriptorHandleIncrementSize(kind),
                views,
                root,
                pipeline,
                next: AtomicU32::new(0),
            })
        }
    }
}

/// The typed format a shader reads and writes the vectors as.
fn typed(format: DXGI_FORMAT) -> Option<DXGI_FORMAT> {
    match format {
        DXGI_FORMAT_R16G16_FLOAT | DXGI_FORMAT_R16G16_TYPELESS => Some(DXGI_FORMAT_R16G16_FLOAT),
        DXGI_FORMAT_R32G32_FLOAT | DXGI_FORMAT_R32G32_TYPELESS => Some(DXGI_FORMAT_R32G32_FLOAT),
        _ => None,
    }
}

/// Our eased vectors, like the title's in size and format; rests in
/// [`INPUT_REST`].
pub(super) struct Eased {
    texture: ID3D12Resource,
    format: DXGI_FORMAT,
    made_for: (u64, u32, i32),
}

static EASED: Mutex<Option<Arc<Eased>>> = Mutex::new(None);

impl Eased {
    pub(super) fn texture(&self) -> &ID3D12Resource {
        &self.texture
    }
}

/// Our texture for vectors like `like`, or `None` (said once) when they
/// cannot be eased.
pub(super) fn eased_for(like: &ID3D12Resource) -> Option<Arc<Eased>> {
    if GIVEN_UP.load(Relaxed) {
        return None;
    }
    // SAFETY: a live resource.
    let like = unsafe { like.GetDesc() };
    let made_for = (like.Width, like.Height, like.Format.0);
    let mut slot = held(&EASED);
    if let Some(made) = slot.as_ref().filter(|e| e.made_for == made_for) {
        return Some(made.clone());
    }
    let Some(format) = typed(like.Format) else {
        give_up(format!("their format {} is not one of two floats", like.Format.0));
        return None;
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: like.Width,
        Height: like.Height,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let Some(texture) = texture(&desc, INPUT_REST) else {
        give_up("our texture for them could not be made".to_owned());
        return None;
    };
    tracing::info!(
        size = format_args!("{}x{}", like.Width, like.Height),
        format = format.0,
        "FSR frame generation: the texture for the eased motion vectors made"
    );
    let made = Arc::new(Eased { texture, format, made_for });
    *slot = Some(made.clone());
    Some(made)
}

impl Eased {
    /// Records the easing of `vectors` (our copy of the title's, in
    /// [`INPUT_REST`]) into ours on `list`, which is left in [`INPUT_REST`]
    /// too. `used` is the part of the texture the frame uses; `scale` turns
    /// the vectors into its pixels. False when the pass could not be made:
    /// the title's vectors are to be given instead.
    ///
    /// # Safety
    /// `list` is open; whatever records it holds `self` and `vectors` until
    /// it has run.
    pub(super) unsafe fn record(
        &self,
        list: &ID3D12GraphicsCommandList,
        vectors: &ID3D12Resource,
        used: [u32; 2],
        scale: [f32; 2],
    ) -> bool {
        let Some(host) = crate::host::host() else {
            return false;
        };
        let Some(pass) = pass(&host.device) else {
            return false;
        };
        let (width, height) = (self.made_for.0 as u32, self.made_for.1);
        let slot = pass.next.fetch_add(1, Relaxed) % PAIRS * 2;
        let cpu = |at: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: pass.cpu + ((slot + at) * pass.step) as usize };
        let read = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: self.format,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, ..Default::default() },
            },
        };
        let write = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: self.format,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV { MipSlice: 0, PlaneSlice: 0 } },
        };
        let scale = scale.map(|v| if v == 0.0 { 1.0 } else { v });
        let constants: [u32; CONSTANTS as usize] = [
            used[0].min(width),
            used[1].min(height),
            scale[0].to_bits(),
            scale[1].to_bits(),
            width,
            height,
        ];
        // SAFETY: as the caller promises; slots of our heap, which no list
        // still to run uses ([`PAIRS`]); our pass lives for the process.
        unsafe {
            host.device.CreateShaderResourceView(vectors, Some(&read), cpu(0));
            crate::shows::wrote(cpu(0), Some(vectors), "as the edge easing's view of the title's motion vectors");
            host.device.CreateUnorderedAccessView(&self.texture, None::<&ID3D12Resource>, Some(&write), cpu(1));
            crate::shows::wrote(cpu(1), Some(&self.texture), "as the edge easing's view of its eased vectors");
            list.ResourceBarrier(&[transition(&self.texture, INPUT_REST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
            list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
            list.SetComputeRootSignature(&pass.root);
            list.SetPipelineState(&pass.pipeline);
            list.SetComputeRoot32BitConstants(0, CONSTANTS, constants.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(slot * pass.step) });
            list.Dispatch(width.div_ceil(GROUP_DIM), height.div_ceil(GROUP_DIM), 1);
            list.ResourceBarrier(&[transition(&self.texture, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, INPUT_REST)]);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_easing_shader_compiles() {
        use windows::core::s;
        let code = crate::host::compile(super::SOURCE, s!("main"), s!("cs_5_1"))
            .unwrap_or_else(|e| panic!("the easing shader did not compile: {e}"));
        assert!(!code.is_empty());
    }

    #[test]
    fn vectors_of_two_floats_are_eased() {
        use windows::Win32::Graphics::Dxgi::Common::*;
        assert_eq!(super::typed(DXGI_FORMAT_R16G16_TYPELESS), Some(DXGI_FORMAT_R16G16_FLOAT));
        assert_eq!(super::typed(DXGI_FORMAT_R32G32_FLOAT), Some(DXGI_FORMAT_R32G32_FLOAT));
        assert_eq!(super::typed(DXGI_FORMAT_R8G8_SNORM), None);
    }
}
