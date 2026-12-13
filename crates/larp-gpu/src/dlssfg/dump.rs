//! `LARP_FG_DUMP=1`: a key (F11, or `LARP_FG_DUMP_KEY=<virtual key>`)
//! writes what FSR frame generation is given and makes for the next
//! [`FRAMES`] generations: the title's motion vectors and depth (our copies
//! of them), its picture and the generated one. Raw rows, without the
//! padding, one file each, and a `fgdump-<n>.txt` describing them; in the
//! log file's folder (`LARP_LOG_FILE`), else the working folder. Made to
//! find what in the title's inputs draws a mark in the generated pictures.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_HEAP_FLAG_NONE, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_READBACK, D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    D3D12_RESOURCE_DESC, D3D12_RESOURCE_DIMENSION_BUFFER, D3D12_RESOURCE_STATE_COPY_DEST,
    D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATES, D3D12_TEXTURE_COPY_LOCATION,
    D3D12_TEXTURE_COPY_LOCATION_0, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
    D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ID3D12GraphicsCommandList, ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

use crate::host::transition;

/// Generations written for one press: the generated picture of a frame
/// sits between two of the title's, so a few in a row show the mark move.
const FRAMES: u32 = 3;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetAsyncKeyState(key: i32) -> i16;
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("LARP_FG_DUMP").is_ok_and(|v| v.trim() == "1");
        if on {
            tracing::info!(
                key = format_args!("{:#x}", key()),
                folder = %folder().display(),
                "frame generation: a press of the key writes the next {FRAMES} generations' inputs and pictures \
                 (LARP_FG_DUMP=1)"
            );
        }
        on
    })
}

fn key() -> i32 {
    static KEY: OnceLock<i32> = OnceLock::new();
    *KEY.get_or_init(|| {
        std::env::var("LARP_FG_DUMP_KEY")
            .ok()
            .and_then(|v| {
                let v = v.trim();
                v.strip_prefix("0x").map_or_else(|| v.parse().ok(), |hex| i32::from_str_radix(hex, 16).ok())
            })
            .unwrap_or(0x7A)
    })
}

fn folder() -> PathBuf {
    std::env::var_os("LARP_LOG_FILE")
        .filter(|p| !p.is_empty())
        .and_then(|p| PathBuf::from(p).parent().map(PathBuf::from))
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("."))
}

static LEFT: AtomicU32 = AtomicU32::new(0);
static WAS_DOWN: AtomicBool = AtomicBool::new(false);
static PRESSES: AtomicU32 = AtomicU32::new(0);

/// A dump for this generation, if one is under way or the key was just
/// pressed; `meta` describes the frame's inputs for the text file.
pub(super) fn this_frame(meta: impl FnOnce() -> String) -> Option<Dump> {
    if !on() {
        return None;
    }
    // SAFETY: a plain query of the keyboard's state.
    let down = unsafe { GetAsyncKeyState(key()) } < 0;
    if down && !WAS_DOWN.swap(true, Relaxed) && LEFT.load(Relaxed) == 0 {
        LEFT.store(FRAMES, Relaxed);
        PRESSES.fetch_add(1, Relaxed);
    } else if !down {
        WAS_DOWN.store(false, Relaxed);
    }
    let left = LEFT.load(Relaxed);
    if left == 0 {
        return None;
    }
    LEFT.store(left - 1, Relaxed);
    let name = format!("fgdump-{}-{}", PRESSES.load(Relaxed), FRAMES - left);
    Some(Dump { name, meta: meta(), items: Vec::new() })
}

struct Item {
    what: &'static str,
    buffer: ID3D12Resource,
    footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    rows: u32,
    row_bytes: u64,
}

/// Readback copies recorded on a list; written when dropped, which the
/// list's retirement does once it has run.
pub(super) struct Dump {
    name: String,
    meta: String,
    items: Vec<Item>,
}

impl Dump {
    /// Records a copy of `texture`'s first subresource (the depth plane of
    /// a depth and stencil) into a readback buffer, from `state` and back.
    ///
    /// # Safety
    /// `list` is open and `texture` is in `state`; the list runs before
    /// `self` is dropped.
    pub(super) unsafe fn copy(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        what: &'static str,
        texture: &ID3D12Resource,
        state: D3D12_RESOURCE_STATES,
    ) {
        let Some(host) = crate::host::host() else {
            return;
        };
        // SAFETY: a live resource.
        let desc = unsafe { texture.GetDesc() };
        let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
        let (mut rows, mut row_bytes, mut size) = (0u32, 0u64, 0u64);
        // SAFETY: a plain query writing one footprint.
        unsafe {
            host.device.GetCopyableFootprints(
                &desc,
                0,
                1,
                0,
                Some(&mut footprint),
                Some(&mut rows),
                Some(&mut row_bytes),
                Some(&mut size),
            );
        }
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
        let buffer_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: size.max(1),
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut buffer: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a readback buffer.
        let made = unsafe {
            host.device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &buffer_desc,
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut buffer,
            )
        };
        let Some(buffer) = buffer.filter(|_| made.is_ok()) else {
            tracing::warn!(what, "frame generation dump: no readback buffer");
            return;
        };
        // SAFETY (each): the location borrows a live resource for the
        // call, without a reference of its own (as `host.rs` does).
        let from = D3D12_TEXTURE_COPY_LOCATION {
            pResource: unsafe { std::mem::transmute_copy(texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        let to = D3D12_TEXTURE_COPY_LOCATION {
            pResource: unsafe { std::mem::transmute_copy(&buffer) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
        };
        let readable = state.0 & D3D12_RESOURCE_STATE_COPY_SOURCE.0 != 0;
        // SAFETY: as the caller promises; both resources live.
        unsafe {
            if !readable {
                list.ResourceBarrier(&[transition(texture, state, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            }
            list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
            if !readable {
                list.ResourceBarrier(&[transition(texture, D3D12_RESOURCE_STATE_COPY_SOURCE, state)]);
            }
        }
        self.items.push(Item { what, buffer, footprint, rows, row_bytes });
    }
}

impl Drop for Dump {
    fn drop(&mut self) {
        let mut files = Vec::new();
        let mut text = self.meta.clone();
        for item in &self.items {
            let f = item.footprint.Footprint;
            let mut bytes = Vec::with_capacity(item.row_bytes as usize * item.rows as usize);
            let mut data = std::ptr::null_mut();
            // SAFETY: a readback buffer the finished list wrote, mapped
            // whole and read row by row within its footprint.
            unsafe {
                if item.buffer.Map(0, None, Some(&mut data)).is_err() {
                    continue;
                }
                let base = data.cast::<u8>().add(item.footprint.Offset as usize);
                for row in 0..item.rows as usize {
                    bytes.extend_from_slice(std::slice::from_raw_parts(
                        base.add(row * f.RowPitch as usize),
                        item.row_bytes as usize,
                    ));
                }
                item.buffer.Unmap(0, None);
            }
            let file = format!("{}-{}.raw", self.name, item.what);
            let _ = writeln!(
                text,
                "{} file={file} width={} height={} dxgi_format={} row_bytes={}",
                item.what, f.Width, item.rows, f.Format.0, item.row_bytes
            );
            files.push((file, bytes));
        }
        let name = std::mem::take(&mut self.name);
        let folder = folder();
        // Off the presenting thread: some tens of MB.
        std::thread::spawn(move || {
            let mut failed = None;
            for (file, bytes) in files {
                if let Err(e) = std::fs::write(folder.join(&file), bytes) {
                    failed = Some(e);
                }
            }
            if let Err(e) = std::fs::write(folder.join(format!("{name}.txt")), text) {
                failed = Some(e);
            }
            match failed {
                None => tracing::info!(name, folder = %folder.display(), "frame generation: dump written"),
                Some(error) => tracing::warn!(name, %error, "frame generation: dump not fully written"),
            }
        });
    }
}
