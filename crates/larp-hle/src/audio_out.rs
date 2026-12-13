//! The title's audio output under Wine: how far ahead of the speakers its
//! mixer stays, and a wake that keeps it ahead.
//!
//! The title writes through `ISpatialAudioObjectRenderStream`, which Wine
//! builds on an event-driven shared `IAudioClient` of three periods (30 ms):
//! each wake gives the mixer exactly one period (10 ms) to write. Wine's
//! timer sets the event once a period. When the mixer is woken late, wakes
//! merge and the period it missed is never written back, so the stream runs
//! with less and less ahead until it runs dry, heard as crackle while the
//! XMA counts stay at 0.
//!
//! Hooked here, in the slots of Wine's shared vtables:
//! - `IAudioClient::Initialize`: the title's stream gets a larger buffer
//!   (`LARP_AUDIO_OUT_MS` + two periods).
//! - `IAudioClient::SetEventHandle` and `GetService`: which event and which
//!   render client belong to a stream.
//! - `IAudioRenderClient::GetBuffer` and `ReleaseBuffer`: after each write,
//!   how much is queued. While less than `LARP_AUDIO_OUT_MS` is queued, the
//!   mixer's event is set again, so it writes another period at once.
//!
//! `LARP_AUDIO_OUT_MS=0` keeps Wine's buffer and wakes; the counts stay.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use windows_sys::Win32::Foundation::{CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE};
use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetEvent};

type Hr = i32;
type Initialize =
    unsafe extern "system" fn(*mut c_void, i32, u32, i64, i64, *const c_void, *const c_void) -> Hr;
type SetEventHandle = unsafe extern "system" fn(*mut c_void, HANDLE) -> Hr;
type GetService = unsafe extern "system" fn(*mut c_void, *const [u8; 16], *mut *mut c_void) -> Hr;
type Frames = unsafe extern "system" fn(*mut c_void, *mut u32) -> Hr;
type GetDevicePeriod = unsafe extern "system" fn(*mut c_void, *mut i64, *mut i64) -> Hr;
type GetBuffer = unsafe extern "system" fn(*mut c_void, u32, *mut *mut u8) -> Hr;
type ReleaseBuffer = unsafe extern "system" fn(*mut c_void, u32, u32) -> Hr;

// `IAudioClient` slots (after IUnknown's three).
const INITIALIZE: usize = 3;
const GET_BUFFER_SIZE: usize = 4;
const GET_CURRENT_PADDING: usize = 6;
const GET_DEVICE_PERIOD: usize = 9;
const SET_EVENT_HANDLE: usize = 13;
const GET_SERVICE: usize = 14;
// `IAudioRenderClient` slots.
const GET_BUFFER: usize = 3;
const RELEASE_BUFFER: usize = 4;

const SHARED: i32 = 0;
const EVENT_CALLBACK: u32 = 0x0004_0000;
/// `IID_IAudioRenderClient`, {F294ACFC-3146-4483-A7BF-ADDCA7C260E2}, as laid out in memory.
const IID_RENDER: [u8; 16] = guid(
    0xf294acfc,
    0x3146,
    0x4483,
    [0xa7, 0xbf, 0xad, 0xdc, 0xa7, 0xc2, 0x60, 0xe2],
);

const fn guid(a: u32, b: u16, c: u16, d: [u8; 8]) -> [u8; 16] {
    let a = a.to_le_bytes();
    let b = b.to_le_bytes();
    let c = c.to_le_bytes();
    [
        a[0], a[1], a[2], a[3], b[0], b[1], c[0], c[1], d[0], d[1], d[2], d[3], d[4], d[5], d[6],
        d[7],
    ]
}

static INITIALIZE_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static SET_EVENT_HANDLE_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static GET_SERVICE_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static GET_BUFFER_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static RELEASE_BUFFER_ORIGINAL: AtomicUsize = AtomicUsize::new(0);

/// One event-driven shared stream.
struct Stream {
    client: usize,
    render: usize,
    /// Ours, duplicated from the title's.
    event: HANDLE,
    rate: u32,
    period: u32,
    size: u32,
    /// When the mixer last asked for a buffer.
    asked: Option<Instant>,
}

// SAFETY: `event` is a process-wide handle of ours.
unsafe impl Send for Stream {}

static STREAMS: Mutex<Vec<Stream>> = Mutex::new(Vec::new());

fn streams() -> std::sync::MutexGuard<'static, Vec<Stream>> {
    STREAMS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Counts for the line every 10 s.
static WRITES: AtomicU64 = AtomicU64::new(0);
/// Writes that found nothing queued: the stream had run dry.
static EMPTY: AtomicU64 = AtomicU64::new(0);
/// Writes that found less than one period queued.
static LOW: AtomicU64 = AtomicU64::new(0);
/// The least queued before a write, in microseconds (`u64::MAX` for none).
static LEAST_US: AtomicU64 = AtomicU64::new(u64::MAX);
/// The longest time between two of the mixer's buffer requests.
static GAP_US: AtomicU64 = AtomicU64::new(0);
static WAKES: AtomicU64 = AtomicU64::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);
static PERIOD_US: AtomicU64 = AtomicU64::new(0);

/// How far ahead the mixer is kept, in milliseconds (`LARP_AUDIO_OUT_MS`).
fn ahead_ms() -> u32 {
    static MS: OnceLock<u32> = OnceLock::new();
    *MS.get_or_init(|| {
        std::env::var("LARP_AUDIO_OUT_MS")
            .ok()
            .and_then(|v| match v.trim() {
                "off" => Some(0),
                v => v.parse::<u32>().ok(),
            })
            .unwrap_or(40)
            .min(500)
    })
}

/// Hooks Wine's audio client through `client`, one the caller made on the
/// title's endpoint. Once; under Windows nothing is done.
///
/// # Safety
/// `client` is a live `IAudioClient` pointer.
pub(crate) unsafe fn watch(client: *mut c_void) {
    static DONE: AtomicBool = AtomicBool::new(false);
    if !crate::modules::audio::on_wine() || DONE.swap(true, Relaxed) {
        return;
    }
    // SAFETY: a COM object's first word is its vtable.
    let vtable = unsafe { *(client as *const *mut usize) };
    // SAFETY: Wine's AudioClient vtable has these slots.
    let hooked = unsafe {
        hook(
            vtable,
            INITIALIZE,
            initialize as *const () as usize,
            &INITIALIZE_ORIGINAL,
        ) && hook(
            vtable,
            SET_EVENT_HANDLE,
            set_event_handle as *const () as usize,
            &SET_EVENT_HANDLE_ORIGINAL,
        ) && hook(
            vtable,
            GET_SERVICE,
            get_service as *const () as usize,
            &GET_SERVICE_ORIGINAL,
        )
    };
    if hooked {
        tracing::info!(
            ahead_ms = ahead_ms(),
            "audio output: watched, and kept {} ms ahead of the speakers (LARP_AUDIO_OUT_MS; 0 leaves Wine's 10 ms \
             wakes and 30 ms buffer)",
            ahead_ms()
        );
    } else {
        tracing::warn!("audio output: Wine's audio client could not be hooked");
    }
}

/// Points `vtable[slot]` at `ours`, keeping what was there in `original`.
///
/// # Safety
/// `vtable` is a live vtable with at least `slot + 1` entries.
unsafe fn hook(vtable: *mut usize, slot: usize, ours: usize, original: &AtomicUsize) -> bool {
    // SAFETY: the caller's vtable.
    let entry = unsafe { vtable.add(slot) };
    // SAFETY: as above.
    let was = unsafe { std::ptr::read_volatile(entry) };
    if was == ours {
        return true;
    }
    original.store(was, Relaxed);
    let mut old = 0;
    // SAFETY: one pointer of the vtable's page.
    if unsafe { VirtualProtect(entry.cast(), size_of::<usize>(), PAGE_READWRITE, &mut old) } == 0 {
        return false;
    }
    // SAFETY: writable now; the original is stored first.
    unsafe { std::ptr::write_volatile(entry, ours) };
    // SAFETY: restores the page's protection.
    unsafe { VirtualProtect(entry.cast(), size_of::<usize>(), old, &mut old) };
    true
}

/// The function in `object`'s vtable slot `slot`.
///
/// # Safety
/// `object` is a live COM object with that slot.
unsafe fn slot(object: *mut c_void, slot: usize) -> usize {
    // SAFETY: the caller's object.
    unsafe { *(*(object as *const *const usize)).add(slot) }
}

unsafe extern "system" fn initialize(
    client: *mut c_void,
    mode: i32,
    flags: u32,
    duration: i64,
    period: i64,
    format: *const c_void,
    session: *const c_void,
) -> Hr {
    // SAFETY: the slot's original.
    let original: Initialize = unsafe { std::mem::transmute(INITIALIZE_ORIGINAL.load(Relaxed)) };
    let ours = mode == SHARED && flags & EVENT_CALLBACK != 0 && !format.is_null();
    let mut asked = duration;
    let mut device_period = period;
    if ours {
        if device_period == 0 {
            let mut minimum = 0;
            // SAFETY: Wine's GetDevicePeriod on the caller's client.
            let get: GetDevicePeriod =
                unsafe { std::mem::transmute(slot(client, GET_DEVICE_PERIOD)) };
            // SAFETY: as above.
            unsafe { get(client, &mut device_period, &mut minimum) };
        }
        let ahead = ahead_ms();
        if ahead > 0 && device_period > 0 {
            asked = asked.max(i64::from(ahead) * 10_000 + 2 * device_period);
        }
    }
    // SAFETY: the caller's arguments, with a longer duration (Wine allows any above three periods).
    let hr = unsafe { original(client, mode, flags, asked, period, format, session) };
    if hr < 0 || !ours {
        return hr;
    }
    // SAFETY: WAVEFORMATEX's nSamplesPerSec at offset 4.
    let rate = unsafe { (format as *const u8).add(4).cast::<u32>().read_unaligned() };
    let mut size = 0;
    // SAFETY: GetBufferSize on the client just made.
    let get: Frames = unsafe { std::mem::transmute(slot(client, GET_BUFFER_SIZE)) };
    // SAFETY: as above.
    unsafe { get(client, &mut size) };
    let frames = (device_period.max(0) as u64 * u64::from(rate) / 10_000_000) as u32;
    PERIOD_US.store(device_period.max(0) as u64 / 10, Relaxed);
    let mut streams = streams();
    if let Some(i) = streams.iter().position(|s| s.client == client as usize) {
        let gone = streams.swap_remove(i);
        if !gone.event.is_null() {
            // SAFETY: our duplicate.
            unsafe { CloseHandle(gone.event) };
        }
    }
    streams.push(Stream {
        client: client as usize,
        render: 0,
        event: std::ptr::null_mut(),
        rate,
        period: frames,
        size,
        asked: None,
    });
    drop(streams);
    tracing::info!(
        rate,
        period_frames = frames,
        buffer_ms = u64::from(size) * 1000 / u64::from(rate.max(1)),
        asked_ms = duration / 10_000,
        "audio output: an event-driven stream (the title's mixer) was set up"
    );
    hr
}

unsafe extern "system" fn set_event_handle(client: *mut c_void, event: HANDLE) -> Hr {
    // SAFETY: the slot's original.
    let original: SetEventHandle =
        unsafe { std::mem::transmute(SET_EVENT_HANDLE_ORIGINAL.load(Relaxed)) };
    // SAFETY: the caller's arguments.
    let hr = unsafe { original(client, event) };
    if hr >= 0 && !event.is_null() {
        let mut streams = streams();
        if let Some(stream) = streams.iter_mut().find(|s| s.client == client as usize) {
            let mut ours: HANDLE = std::ptr::null_mut();
            // SAFETY: the title's event, duplicated so it outlives the title's handle.
            let duplicated = unsafe {
                let process = GetCurrentProcess();
                DuplicateHandle(
                    process,
                    event,
                    process,
                    &mut ours,
                    0,
                    0,
                    DUPLICATE_SAME_ACCESS,
                )
            } != 0;
            if !stream.event.is_null() {
                // SAFETY: our earlier duplicate.
                unsafe { CloseHandle(stream.event) };
            }
            stream.event = if duplicated {
                ours
            } else {
                std::ptr::null_mut()
            };
        }
    }
    hr
}

unsafe extern "system" fn get_service(
    client: *mut c_void,
    iid: *const [u8; 16],
    out: *mut *mut c_void,
) -> Hr {
    // SAFETY: the slot's original.
    let original: GetService = unsafe { std::mem::transmute(GET_SERVICE_ORIGINAL.load(Relaxed)) };
    // SAFETY: the caller's arguments.
    let hr = unsafe { original(client, iid, out) };
    // SAFETY: the caller's IID and, on success, its result.
    if hr < 0 || iid.is_null() || out.is_null() || unsafe { *iid } != IID_RENDER {
        return hr;
    }
    // SAFETY: as above.
    let render = unsafe { *out };
    let mut streams = streams();
    let Some(stream) = streams.iter_mut().find(|s| s.client == client as usize) else {
        return hr;
    };
    stream.render = render as usize;
    drop(streams);
    static RENDER_HOOKED: AtomicBool = AtomicBool::new(false);
    if !RENDER_HOOKED.swap(true, Relaxed) {
        // SAFETY: Wine's AudioRenderClient vtable has these slots.
        let hooked = unsafe {
            let vtable = *(render as *const *mut usize);
            hook(
                vtable,
                GET_BUFFER,
                get_buffer as *const () as usize,
                &GET_BUFFER_ORIGINAL,
            ) && hook(
                vtable,
                RELEASE_BUFFER,
                release_buffer as *const () as usize,
                &RELEASE_BUFFER_ORIGINAL,
            )
        };
        if !hooked {
            tracing::warn!("audio output: Wine's render client could not be hooked");
        }
    }
    hr
}

unsafe extern "system" fn get_buffer(render: *mut c_void, frames: u32, data: *mut *mut u8) -> Hr {
    // SAFETY: the slot's original.
    let original: GetBuffer = unsafe { std::mem::transmute(GET_BUFFER_ORIGINAL.load(Relaxed)) };
    // SAFETY: the caller's arguments.
    let hr = unsafe { original(render, frames, data) };
    let mut streams = streams();
    if let Some(stream) = streams.iter_mut().find(|s| s.render == render as usize) {
        let now = Instant::now();
        if let Some(asked) = stream.asked.replace(now) {
            GAP_US.fetch_max(now.duration_since(asked).as_micros() as u64, Relaxed);
        }
        if hr < 0 {
            REFUSED.fetch_add(1, Relaxed);
        }
    }
    hr
}

unsafe extern "system" fn release_buffer(render: *mut c_void, frames: u32, flags: u32) -> Hr {
    // SAFETY: the slot's original.
    let original: ReleaseBuffer =
        unsafe { std::mem::transmute(RELEASE_BUFFER_ORIGINAL.load(Relaxed)) };
    // SAFETY: the caller's arguments.
    let hr = unsafe { original(render, frames, flags) };
    if hr < 0 || frames == 0 {
        return hr;
    }
    let (client, event, rate, period, size) = {
        let streams = streams();
        let Some(s) = streams.iter().find(|s| s.render == render as usize) else {
            return hr;
        };
        (s.client as *mut c_void, s.event, s.rate, s.period, s.size)
    };
    let mut queued = 0;
    // SAFETY: Wine's render client and audio client are one object, alive while the title holds either.
    let padding: Frames = unsafe { std::mem::transmute(slot(client, GET_CURRENT_PADDING)) };
    // SAFETY: as above.
    if unsafe { padding(client, &mut queued) } < 0 {
        return hr;
    }
    WRITES.fetch_add(1, Relaxed);
    let before = queued.saturating_sub(frames);
    if before == 0 {
        EMPTY.fetch_add(1, Relaxed);
    } else if before < period {
        LOW.fetch_add(1, Relaxed);
    }
    LEAST_US.fetch_min(
        u64::from(before) * 1_000_000 / u64::from(rate.max(1)),
        Relaxed,
    );
    let ahead = ahead_ms();
    let wanted = (u64::from(ahead) * u64::from(rate) / 1000) as u32;
    if ahead > 0
        && !event.is_null()
        && period > 0
        && queued < wanted
        && size.saturating_sub(queued) >= period
    {
        // SAFETY: our duplicate of the mixer's event.
        unsafe { SetEvent(event) };
        WAKES.fetch_add(1, Relaxed);
    }
    hr
}

/// The line, every 10 s while the title writes.
pub(crate) fn report() {
    let writes = WRITES.swap(0, Relaxed);
    let [empty, low, gap, wakes, refused] =
        [&EMPTY, &LOW, &GAP_US, &WAKES, &REFUSED].map(|n| n.swap(0, Relaxed));
    let least = LEAST_US.swap(u64::MAX, Relaxed);
    if writes == 0 {
        return;
    }
    let period = PERIOD_US.load(Relaxed);
    tracing::info!(
        empty,
        low,
        least_us = least,
        gap_us = gap,
        wakes,
        "audio output, the last 10 s: {empty} of the title's {writes} writes found nothing queued (it had run dry: \
         heard as crackle), {low} less than one period ({period} us); the least queued before a write {least} us; \
         the mixer's longest time between writes {gap} us; {wakes} extra wakes to stay {} ms ahead; {refused} \
         writes refused",
        ahead_ms()
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

    /// What the fake client was asked and answers.
    static DURATION: AtomicU64 = AtomicU64::new(0);
    static PADDING: AtomicU32 = AtomicU32::new(0);
    const RATE: u32 = 48_000;

    unsafe extern "system" fn fake_initialize(
        _: *mut c_void,
        _: i32,
        _: u32,
        duration: i64,
        _: i64,
        _: *const c_void,
        _: *const c_void,
    ) -> Hr {
        DURATION.store(duration as u64, Relaxed);
        0
    }
    unsafe extern "system" fn fake_buffer_size(_: *mut c_void, frames: *mut u32) -> Hr {
        // SAFETY: the caller's out pointer.
        unsafe { *frames = (DURATION.load(Relaxed) * u64::from(RATE) / 10_000_000) as u32 };
        0
    }
    unsafe extern "system" fn fake_padding(_: *mut c_void, frames: *mut u32) -> Hr {
        // SAFETY: the caller's out pointer.
        unsafe { *frames = PADDING.load(Relaxed) };
        0
    }
    unsafe extern "system" fn fake_set_event(_: *mut c_void, _: HANDLE) -> Hr {
        0
    }
    unsafe extern "system" fn fake_get_service(
        _: *mut c_void,
        _: *const [u8; 16],
        out: *mut *mut c_void,
    ) -> Hr {
        // SAFETY: the caller's out pointer.
        unsafe { *out = (&raw const RENDER).cast_mut().cast() };
        0
    }
    unsafe extern "system" fn fake_get_buffer(_: *mut c_void, _: u32, _: *mut *mut u8) -> Hr {
        0
    }
    unsafe extern "system" fn fake_release(_: *mut c_void, frames: u32, _: u32) -> Hr {
        PADDING.fetch_add(frames, Relaxed);
        0
    }
    unsafe extern "system" fn unused() -> Hr {
        -1
    }

    static mut CLIENT_VTABLE: [usize; 15] = [0; 15];
    static mut RENDER_VTABLE: [usize; 5] = [0; 5];
    static mut CLIENT: *const usize = std::ptr::null();
    static mut RENDER: *const usize = std::ptr::null();

    #[test]
    fn a_stream_short_of_its_lead_wakes_its_mixer_again() {
        if !crate::modules::audio::on_wine() {
            return;
        }
        // SAFETY: this test alone touches the fakes.
        unsafe {
            let client = &mut *(&raw mut CLIENT_VTABLE);
            client.fill(unused as *const () as usize);
            client[INITIALIZE] = fake_initialize as *const () as usize;
            client[GET_BUFFER_SIZE] = fake_buffer_size as *const () as usize;
            client[GET_CURRENT_PADDING] = fake_padding as *const () as usize;
            client[SET_EVENT_HANDLE] = fake_set_event as *const () as usize;
            client[GET_SERVICE] = fake_get_service as *const () as usize;
            let render = &mut *(&raw mut RENDER_VTABLE);
            render.fill(unused as *const () as usize);
            render[GET_BUFFER] = fake_get_buffer as *const () as usize;
            render[RELEASE_BUFFER] = fake_release as *const () as usize;
            CLIENT = (&raw const CLIENT_VTABLE).cast();
            RENDER = (&raw const RENDER_VTABLE).cast();
        }
        let client: *mut c_void = (&raw const CLIENT).cast_mut().cast();
        // SAFETY: the fake client's vtable is ours.
        unsafe { watch(client) };
        let call = |index| {
            // SAFETY: as above.
            unsafe { slot(client, index) }
        };
        // SAFETY: the hooked slots, called as the title's stream would.
        unsafe {
            let mut format = [0u8; 18];
            format[4..8].copy_from_slice(&RATE.to_le_bytes());
            let initialize: Initialize = std::mem::transmute(call(INITIALIZE));
            assert_eq!(
                initialize(
                    client,
                    SHARED,
                    EVENT_CALLBACK,
                    0,
                    100_000,
                    format.as_ptr().cast(),
                    std::ptr::null()
                ),
                0
            );
            // 40 ms ahead and two 10 ms periods.
            assert_eq!(DURATION.load(Relaxed), 600_000);
            let event = CreateEventW(std::ptr::null(), 0, 0, std::ptr::null());
            let set_event: SetEventHandle = std::mem::transmute(call(SET_EVENT_HANDLE));
            assert_eq!(set_event(client, event), 0);
            let get_service: GetService = std::mem::transmute(call(GET_SERVICE));
            let mut render = std::ptr::null_mut();
            assert_eq!(get_service(client, &IID_RENDER, &mut render), 0);
            let get_buffer: GetBuffer = std::mem::transmute(slot(render, GET_BUFFER));
            let release: ReleaseBuffer = std::mem::transmute(slot(render, RELEASE_BUFFER));
            assert_eq!(release as usize, release_buffer as *const () as usize);

            // Run dry: one period written, the mixer is woken again.
            assert_eq!(get_buffer(render, 480, &mut std::ptr::null_mut()), 0);
            assert_eq!(release(render, 480, 0), 0);
            assert_eq!(EMPTY.load(Relaxed), 1);
            assert_eq!(WaitForSingleObject(event, 0), 0);
            // 40 ms queued: no wake.
            PADDING.store(1920 - 480, Relaxed);
            assert_eq!(release(render, 480, 0), 0);
            assert_ne!(WaitForSingleObject(event, 0), 0);
            CloseHandle(event);
        }
    }
}
