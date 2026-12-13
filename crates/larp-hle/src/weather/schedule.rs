//! The title's weather schedule put right in place, build 1.0.2.1: three
//! faults in how the schedule takes over again after a forced weather (part
//! of the `weather_fix` option, `super`). Seasons and story stay the
//! title's.
//!
//! 1. The title reads its schedule at the world clock shifted by the
//!    weather's day offset (title+0xab46140) and time offset (+0xab46144),
//!    and a hold's end is tested against that shifted clock (+0x23710a0).
//!    The release of a forced weather (+0x2371b40) writes the hold's end
//!    from the clock without them, and leaves the time offset out of its
//!    two probes of the schedule ahead; the hand-back (+0x2370e40) leaves it
//!    out of its look at the schedule. Weather stays for days, or changes at
//!    once, after a mission. The release's hold is made from the shifted
//!    clock (a stub in place of its call of +0x30136a0, and its compare
//!    aimed at that clock), and the probes and the look add the time offset
//!    (stubs in place of their calls).
//! 2. The previous day's pattern (+0x2370f00) takes `(day - 1) % n`
//!    unsigned: day 0 wraps to `0xffffffff % n`. It becomes
//!    `(day + n - 1) % n` (`lea` in place of `dec`), same length.
//! 3. `CLEAR_WEATHER_TYPE_PERSIST` (+0x3eb8510) returns with no weather
//!    forced without clearing the timed transition's persist flag
//!    (+0xab461c5), so the transition holds the weather. It clears it,
//!    same length.
//!
//! Every place (and the first bytes of the functions they are in) is
//! compared before anything is written; the six are written together or
//! not at all, and taken back if the hook placed after them is refused.
//! The stubs and the shifted clock lie in pages of ours within reach of a
//! 32-bit displacement of the places; the hold's stub, which makes a frame
//! and calls the title, has unwind data (`RtlAddFunctionTable`).
//!
//! Ported from VIctory-xmem def1129 (`crates/victory-loader/src/weather.rs`,
//! Tim-van-Oudheusden), itself a port of PengVIn PR #1209 (5f1a28797,
//! GPL-3.0-or-later; leads from `sov87/larp-weather-fix` 4a675df,
//! GPL-3.0-or-later), with its tests (def1129, d6e0a49). Changed here: the
//! six places are written through `larp_loader::patch` and taken back on
//! any failure (def1129 left earlier writes in place), the first bytes of
//! the four functions they are in are compared too, and the code and the
//! clock are placed with `larp_loader::near_data`.

/// A place in the title's code: its offset in the image, what it is, and
/// its bytes there.
#[derive(Debug)]
struct Site {
    at: usize,
    what: &'static str,
    bytes: &'static [u8],
}

/// The world clock, a date-time of 32 bytes: date fields at +4, +8, +0xc,
/// hour/minute/second at +0x10, +0x14, +0x18.
const CLOCK: usize = 0xab5_cdc0;
const CLOCK_BYTES: usize = 32;
const DAY_OFFSET: usize = 0xab4_6140;
const TIME_OFFSET: usize = 0xab4_6144;
/// The title's own constants, as the hold's expiry reads them.
const SECONDS_PER_DAY: usize = 0x615_aec4;
const HOURS_PER_DAY: usize = 0x615_aec0;

/// The title's date-time functions the stubs call, as the release and the
/// hold's expiry do.
const ADD_SECONDS: usize = 0x51a_cfb0;
const ADD_DAYS: usize = 0x51a_d0a0;
const DATE_INIT: usize = 0x51a_cd00;
const TIME_INIT: usize = 0x4eb_b6e0;
const SET_DATE: usize = 0x51a_cd40;
const SET_TIME: usize = 0x189_5250;
/// Evaluates the schedule `hours` from the clock: (xmm0 hours, rdx scratch,
/// r8 out).
const EVAL_AT_HOURS: usize = 0x158_1280;

/// +0x2370f00's `dec eax; xor edx, edx; div ecx` and tail, plus 2 bytes of
/// `int3` padding (leaf function: no unwind entry covers it).
const PREV_DAY: Site = Site {
    at: 0x237_0f28,
    what: "the schedule's previous day",
    bytes: &[
        0xff, 0xc8, // dec eax
        0x31, 0xd2, // xor edx, edx
        0xf7, 0xf1, // div ecx
        0x41, 0x8b, 0x04, 0x91, // mov eax, [r9+rdx*4]
        0x48, 0x8d, 0x04, 0x80, // lea rax, [rax+rax*4]
        0x48, 0xc1, 0xe0, 0x04, // shl rax, 4
        0x48, 0x03, 0x05, 0xe7, 0x55, 0x7d, 0x08, // add rax, [+0xab46528]
        0xc3, 0xcc, 0xcc, // ret; int3 padding
    ],
};

/// `(day + n - 1) % n`: day is below n, so the sum does not wrap.
const PREV_DAY_FIXED: &[u8] = &[
    0x8d, 0x44, 0x08, 0xff, // lea eax, [rax+rcx-1]
    0x31, 0xd2, // xor edx, edx
    0xf7, 0xf1, // div ecx
    0x41, 0x8b, 0x04, 0x91, // mov eax, [r9+rdx*4]
    0x48, 0x8d, 0x04, 0x80, // lea rax, [rax+rax*4]
    0x48, 0xc1, 0xe0, 0x04, // shl rax, 4
    0x48, 0x03, 0x05, 0xe5, 0x55, 0x7d, 0x08, // add rax, [+0xab46528]
    0xc3, // ret
];

/// `CLEAR_WEATHER_TYPE_PERSIST` after reading forced weather, plus 7 bytes
/// of `int3` padding (leaf function: no unwind entry covers it).
const CLEAR: Site = Site {
    at: 0x3eb_8516,
    what: "CLEAR_WEATHER_TYPE_PERSIST",
    bytes: &[
        0x85, 0xc9, // test ecx, ecx
        0x78, 0x07, // js ret
        0xb2, 0x01, // mov dl, 1
        0xe9, 0xef, 0x86, 0x4b, 0xfe, // jmp +0x2370c10
        0xc3, // ret
        0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc,
    ],
};

/// With no weather forced: clear the timed-change persist flag
/// (`+0xab461c5`) so an active timed transition hands back to the schedule
/// instead of locking.
const CLEAR_FIXED: &[u8] = &[
    0x85, 0xc9, // test ecx, ecx
    0x79, 0x08, // jns hand back
    0xc6, 0x05, 0xa4, 0xdc, 0xc8, 0x06, 0x00, // mov byte [+0xab461c5], 0
    0xc3, // ret
    0xb2, 0x01, // mov dl, 1
    0xe9, 0xe7, 0x86, 0x4b, 0xfe, // jmp +0x2370c10
];

/// +0x2370e40's call of the schedule `hours` ahead, which omits
/// `time_offset`.
const NOW_CHECK: Site = Site {
    at: 0x237_0e5a,
    what: "the hand-back's look at the schedule",
    // call +0x1581280; nop; add rsp, 38h; ret
    bytes: &[
        0xe8, 0x21, 0x04, 0x21, 0xff, 0x90, 0x48, 0x83, 0xc4, 0x38, 0xc3,
    ],
};

/// The release's two `add_seconds` calls probing the schedule ahead.
const PROBES: [Site; 2] = [
    Site {
        at: 0x237_1c83,
        what: "the release's probe of the schedule",
        bytes: &[0xc5, 0xf8, 0x77, 0xe8, 0x25, 0xb3, 0xe3, 0x02], // vzeroupper; call +0x51acfb0
    },
    Site {
        at: 0x237_1ce8,
        what: "the release's second probe of the schedule",
        bytes: &[0xc5, 0xf8, 0x77, 0xe8, 0xc0, 0xb2, 0xe3, 0x02], // vzeroupper; call +0x51acfb0
    },
];
/// Where the call starts in a probe.
const PROBE_CALL: usize = 3;

/// The release's hold: clock date + segment end time (`+0x30136a0`),
/// compared against the clock (`lea rcx, [+0xab5cdc0]`).
const HOLD: Site = Site {
    at: 0x237_1de8,
    what: "the release's hold",
    bytes: &[
        0x48, 0x8d, 0x5c, 0x24, 0x70, // lea rbx, [rsp+70h]
        0x48, 0x89, 0xfa, // mov rdx, rdi
        0x48, 0x89, 0xd9, // mov rcx, rbx
        0xe8, 0xa8, 0x18, 0xca, 0x00, // call +0x30136a0
        0x48, 0x8d, 0x0d, 0xc1, 0xaf, 0x7e, 0x08, // lea rcx, [+0xab5cdc0]
    ],
};
const HOLD_CALL: usize = 11;
const HOLD_LEA: usize = 16;

/// The six places written, in the order they are written.
const SITES: [&Site; 6] = [&HOLD, &PROBES[0], &PROBES[1], &NOW_CHECK, &PREV_DAY, &CLEAR];

/// The first bytes of the functions the places are in, compared and not
/// written (as the sov87 port's table has them).
const ENTRIES: [Site; 4] = [
    Site {
        at: 0x237_0e40,
        what: "the hand-back's look at the schedule's function",
        // sub rsp, 38h; mov r8, rdx
        bytes: &[0x48, 0x83, 0xec, 0x38, 0x49, 0x89, 0xd0],
    },
    Site {
        at: 0x237_0f00,
        what: "the schedule's previous day's function",
        // mov edx, [rcx]; mov rax, [+0xab46538]
        bytes: &[0x8b, 0x11, 0x48, 0x8b, 0x05, 0x2f, 0x56, 0x7d, 0x08],
    },
    Site {
        at: 0x237_1b40,
        what: "the release's function",
        // push r14; push rsi; push rdi; push rbx
        bytes: &[0x41, 0x56, 0x56, 0x57, 0x53],
    },
    Site {
        at: 0x3eb_8510,
        what: "CLEAR_WEATHER_TYPE_PERSIST's function",
        // mov ecx, [+0xab461cc]
        bytes: &[0x8b, 0x0d, 0xb6, 0xdc, 0xc8, 0x06],
    },
];

/// Where in the image each place written lies, and its length.
#[cfg(test)]
pub(super) fn written() -> impl Iterator<Item = (usize, usize)> {
    SITES.iter().map(|s| (s.at, s.bytes.len()))
}

fn mov_rax(value: usize) -> [u8; 10] {
    let mut out = [0x48, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0];
    out[2..].copy_from_slice(&(value as u64).to_le_bytes());
    out
}

/// Stands in for `add_seconds(date, seconds)`: adds `trunc(time_offset *
/// 86400)` to `edx` and tail-jumps to `ADD_SECONDS`. Only `rax`, `eax`,
/// `xmm0` change.
fn probe_stub(base: usize) -> Vec<u8> {
    let mut code = mov_rax(base + TIME_OFFSET).to_vec();
    code.extend([0xc5, 0xfa, 0x10, 0x00]); // vmovss xmm0, [rax]
    code.extend(mov_rax(base + SECONDS_PER_DAY));
    code.extend([0xc5, 0xfa, 0x59, 0x00]); // vmulss xmm0, xmm0, [rax]
    code.extend([0xc5, 0xfa, 0x2c, 0xc0]); // vcvttss2si eax, xmm0
    code.extend([0x01, 0xc2]); // add edx, eax
    code.extend(mov_rax(base + ADD_SECONDS));
    code.extend([0xff, 0xe0]); // jmp rax
    code
}

/// Stands in for `eval_at_hours(xmm0 hours, rdx, r8)`: adds `time_offset *
/// 24` to `xmm0` and tail-jumps to `EVAL_AT_HOURS`. Only `rax` and `xmm1`
/// change.
fn look_stub(base: usize) -> Vec<u8> {
    let mut code = mov_rax(base + TIME_OFFSET).to_vec();
    code.extend([0xc5, 0xfa, 0x10, 0x08]); // vmovss xmm1, [rax]
    code.extend(mov_rax(base + HOURS_PER_DAY));
    code.extend([0xc5, 0xf2, 0x59, 0x08]); // vmulss xmm1, xmm1, [rax]
    code.extend([0xc5, 0xfa, 0x58, 0xc1]); // vaddss xmm0, xmm0, xmm1
    code.extend(mov_rax(base + EVAL_AT_HOURS));
    code.extend([0xff, 0xe0]); // jmp rax
    code
}

/// Prologue of [`hold_stub`] and its Windows x64 `UNWIND_INFO`:
/// `push rsi; push rdi; push rbx; sub rsp, 20h`.
const HOLD_PROLOGUE: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20];
const HOLD_UNWIND: [u8; 12] = [
    0x01, 0x07, 0x04, 0x00, // version 1, prologue 7 bytes, 4 codes, no frame register
    0x07, 0x32, // at 7: UWOP_ALLOC_SMALL 0x20
    0x03, 0x30, // at 3: UWOP_PUSH_NONVOL rbx
    0x02, 0x70, // at 2: UWOP_PUSH_NONVOL rdi
    0x01, 0x60, // at 1: UWOP_PUSH_NONVOL rsi
];

/// Stands in for `+0x30136a0(rcx date-time out, rdx time)`: copies the
/// world clock into `shifted`, adds `day_offset` days and
/// `trunc(time_offset * 86400)` seconds, then initializes `out` with the
/// shifted date and target time.
fn hold_stub(base: usize, shifted: usize) -> Vec<u8> {
    let call = |code: &mut Vec<u8>, to: usize| {
        code.extend(mov_rax(base + to));
        code.extend([0xff, 0xd0]); // call rax
    };
    let mut code = HOLD_PROLOGUE.to_vec();
    code.extend([0x48, 0x89, 0xcf]); // mov rdi, rcx
    code.extend([0x48, 0x89, 0xd6]); // mov rsi, rdx
    code.extend([0x48, 0xbb]); // mov rbx, shifted
    code.extend((shifted as u64).to_le_bytes());
    code.extend(mov_rax(base + CLOCK));
    code.extend([0xc5, 0xfc, 0x10, 0x00]); // vmovups ymm0, [rax]
    code.extend([0xc5, 0xfc, 0x11, 0x03]); // vmovups [rbx], ymm0
    code.extend([0xc5, 0xf8, 0x77]); // vzeroupper
    code.extend([0x48, 0x89, 0xd9]); // mov rcx, rbx
    code.extend(mov_rax(base + DAY_OFFSET));
    code.extend([0x8b, 0x10]); // mov edx, [rax]
    call(&mut code, ADD_DAYS);
    code.extend(mov_rax(base + TIME_OFFSET));
    code.extend([0xc5, 0xfa, 0x10, 0x00]); // vmovss xmm0, [rax]
    code.extend(mov_rax(base + SECONDS_PER_DAY));
    code.extend([0xc5, 0xfa, 0x59, 0x00]); // vmulss xmm0, xmm0, [rax]
    code.extend([0xc5, 0xfa, 0x2c, 0xd0]); // vcvttss2si edx, xmm0
    code.extend([0x48, 0x89, 0xd9]); // mov rcx, rbx
    call(&mut code, ADD_SECONDS);
    code.extend([0x48, 0x89, 0xf9]); // mov rcx, rdi
    call(&mut code, DATE_INIT);
    code.extend([0x48, 0x8d, 0x4f, 0x10]); // lea rcx, [rdi+10h]
    call(&mut code, TIME_INIT);
    code.extend([0x48, 0x89, 0xf9]); // mov rcx, rdi
    code.extend([0x8b, 0x53, 0x04]); // mov edx, [rbx+4]
    code.extend([0x44, 0x8b, 0x43, 0x08]); // mov r8d, [rbx+8]
    code.extend([0x44, 0x8b, 0x4b, 0x0c]); // mov r9d, [rbx+0ch]
    call(&mut code, SET_DATE);
    code.extend([0x48, 0x8d, 0x4f, 0x10]); // lea rcx, [rdi+10h]
    code.extend([0x48, 0x89, 0xf2]); // mov rdx, rsi
    call(&mut code, SET_TIME);
    code.extend([0x48, 0x89, 0xf8]); // mov rax, rdi
    code.extend([0x48, 0x83, 0xc4, 0x20]); // add rsp, 20h
    code.extend([0x5b, 0x5f, 0x5e, 0xc3]); // pop rbx; pop rdi; pop rsi; ret
    code
}

/// Appends aligned `UNWIND_INFO` and a single `IMAGE_RUNTIME_FUNCTION_ENTRY`
/// relative to the start of `code`. Returns `(blob, entry_offset)`.
fn with_unwind(code: Vec<u8>) -> (Vec<u8>, usize) {
    let info = code.len().next_multiple_of(4);
    let entry = info + HOLD_UNWIND.len();
    let mut out = code.clone();
    out.resize(info, 0xcc);
    out.extend(HOLD_UNWIND);
    for field in [0u32, code.len() as u32, info as u32] {
        out.extend(field.to_le_bytes());
    }
    (out, entry)
}

/// The stubs as one block of code, for a block at any address: the hold's
/// stub first (with its unwind data and entry), then the probe's and the
/// look's, each 16-aligned.
struct Code {
    bytes: Vec<u8>,
    /// Where the hold's `IMAGE_RUNTIME_FUNCTION_ENTRY` is.
    entry: usize,
    probe: usize,
    look: usize,
}

fn code(base: usize, shifted: usize) -> Code {
    let (mut bytes, entry) = with_unwind(hold_stub(base, shifted));
    let mut add = |stub: Vec<u8>| {
        let at = bytes.len().next_multiple_of(16);
        bytes.resize(at, 0xcc);
        bytes.extend(stub);
        at
    };
    let probe = add(probe_stub(base));
    let look = add(look_stub(base));
    Code {
        bytes,
        entry,
        probe,
        look,
    }
}

/// The room taken for [`code`] (one page).
const CODE_BYTES: usize = 0x1000;

/// Signed 32-bit displacement from `next` (the end of the instruction) to
/// `to`.
fn rel32(next: usize, to: usize) -> Option<[u8; 4]> {
    Some(i32::try_from(to as i128 - next as i128).ok()?.to_le_bytes())
}

/// `call rel32` at `at` to `to`.
fn call(at: usize, to: usize) -> Option<[u8; 5]> {
    let [a, b, c, d] = rel32(at + 5, to)?;
    Some([0xe8, a, b, c, d])
}

/// One same-length rewrite: where in the image, what it is, the bytes there
/// and the bytes put there.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Write {
    at: usize,
    what: &'static str,
    old: &'static [u8],
    new: Vec<u8>,
}

/// Where the rewrites aim (addresses): the stubs and the shifted clock.
struct Aims {
    hold: usize,
    probe: usize,
    look: usize,
    shifted: usize,
}

/// The six rewrites for the image at `base`, in [`SITES`]' order; `None`
/// where a stub or the clock is out of reach.
fn writes(base: usize, aims: &Aims) -> Option<Vec<Write>> {
    let write = |site: &Site, new: Vec<u8>| Write {
        at: site.at,
        what: site.what,
        old: site.bytes,
        new,
    };
    let hold_at = base + HOLD.at;
    let mut held = HOLD.bytes.to_vec();
    held[HOLD_CALL..HOLD_CALL + 5].copy_from_slice(&call(hold_at + HOLD_CALL, aims.hold)?);
    held[HOLD_LEA + 3..HOLD_LEA + 7].copy_from_slice(&rel32(hold_at + HOLD_LEA + 7, aims.shifted)?);
    let mut out = vec![write(&HOLD, held)];
    for site in &PROBES {
        let mut code = site.bytes.to_vec();
        code[PROBE_CALL..PROBE_CALL + 5]
            .copy_from_slice(&call(base + site.at + PROBE_CALL, aims.probe)?);
        out.push(write(site, code));
    }
    let mut look = NOW_CHECK.bytes.to_vec();
    look[..5].copy_from_slice(&call(base + NOW_CHECK.at, aims.look)?);
    out.push(write(&NOW_CHECK, look));
    out.push(write(&PREV_DAY, PREV_DAY_FIXED.to_vec()));
    out.push(write(&CLEAR, CLEAR_FIXED.to_vec()));
    Some(out)
}

/// Compares the six places and the first bytes of their functions with the
/// image of `size` bytes at `base`; the first that differs, named.
///
/// # Safety
/// `size` bytes are mapped and readable at `base`.
pub(super) unsafe fn check(base: usize, size: usize) -> Result<(), String> {
    for site in SITES.into_iter().chain(&ENTRIES) {
        let len = site.bytes.len();
        // SAFETY: inside the mapped image (checked against its size).
        let same = site.at.checked_add(len).is_some_and(|end| end <= size)
            && unsafe { std::slice::from_raw_parts((base + site.at) as *const u8, len) }
                == site.bytes;
        if !same {
            return Err(format!(
                "{} at title+{:#x} is not as expected",
                site.what, site.at
            ));
        }
    }
    Ok(())
}

/// How writing the rewrites went.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Done,
    /// The bytes at this offset are not the ones expected: nothing written.
    Differs(usize),
    /// A write was refused; whether the ones before it were all taken back.
    Failed {
        restored: bool,
    },
}

/// Writes all of `writes` or none: every one's bytes compared first
/// (`matches(at, old)`), then each written (`patch(at, old, new)`, which
/// writes only over `old`); a refused write takes back the ones before it.
fn apply(
    writes: &[Write],
    mut matches: impl FnMut(usize, &[u8]) -> bool,
    mut patch: impl FnMut(usize, &[u8], &[u8]) -> bool,
) -> Outcome {
    if let Some(w) = writes.iter().find(|w| !matches(w.at, w.old)) {
        return Outcome::Differs(w.at);
    }
    for (i, w) in writes.iter().enumerate() {
        if !patch(w.at, w.old, &w.new) {
            return Outcome::Failed {
                restored: undo(&writes[..i], &mut patch),
            };
        }
    }
    Outcome::Done
}

/// Puts back what `writes` wrote, the last first, trying every one: whether
/// all went back.
fn undo(writes: &[Write], patch: &mut impl FnMut(usize, &[u8], &[u8]) -> bool) -> bool {
    let mut all = true;
    for w in writes.iter().rev() {
        all &= patch(w.at, &w.new, w.old);
    }
    all
}

/// Our memory the rewrites aim at.
struct Memory {
    code: usize,
    shifted: usize,
    /// The hold stub's registered function table, 0 none.
    table: usize,
}

impl Memory {
    /// Gives it all back.
    ///
    /// # Safety
    /// Nothing aims at it any more, and no thread runs in it.
    unsafe fn free(&self) {
        use windows_sys::Win32::System::Diagnostics::Debug::RtlDeleteFunctionTable;
        use windows_sys::Win32::System::Memory::{MEM_RELEASE, VirtualFree};
        // SAFETY: the caller's promise; ours, from `near_data` (`VirtualAlloc`).
        unsafe {
            if self.table != 0 {
                RtlDeleteFunctionTable(self.table as *const _);
            }
            for at in [self.code, self.shifted] {
                if at != 0 {
                    VirtualFree(at as *mut _, 0, MEM_RELEASE);
                }
            }
        }
    }
}

/// The six rewrites written, and what they aim at.
pub(super) struct Placed {
    base: usize,
    writes: Vec<Write>,
    memory: Memory,
}

/// Why the rewrites are not in place, and whether the title's code is as
/// it was (false: some could not be taken back).
pub(super) struct Unplaced {
    pub why: String,
    pub restored: bool,
}

/// Writes the six rewrites into the image at `base`, after placing the
/// stubs and the shifted clock near them.
///
/// # Safety
/// `base` is the mapped title image, its places compared by [`check`]; no
/// title thread runs yet.
pub(super) unsafe fn place(base: usize) -> Result<Placed, Unplaced> {
    use windows_sys::Win32::System::Diagnostics::Debug::{
        FlushInstructionCache, IMAGE_RUNTIME_FUNCTION_ENTRY, RtlAddFunctionTable,
    };
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READ, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    let unplaced = |why: &str| Unplaced {
        why: format!("the schedule's fixes: {why}"),
        restored: true,
    };
    let near = base + HOLD.at;
    let mut memory = Memory {
        code: 0,
        shifted: 0,
        table: 0,
    };
    let room = |len| larp_loader::near_data(near, len).map_err(|e| unplaced(&e.to_string()));
    // SAFETY (the frees below): nothing aims at our memory yet.
    memory.shifted = room(CLOCK_BYTES)?;
    memory.code = match room(CODE_BYTES) {
        Ok(code) => code,
        Err(e) => {
            unsafe { memory.free() };
            return Err(e);
        }
    };
    let code = code(base, memory.shifted);
    debug_assert!(code.bytes.len() <= CODE_BYTES);
    // SAFETY: our fresh, writable page; sealed read-execute, then its
    // unwind entry (4-aligned, inside it) registered for the hold's stub.
    let sealed = unsafe {
        std::ptr::copy_nonoverlapping(
            code.bytes.as_ptr(),
            memory.code as *mut u8,
            code.bytes.len(),
        );
        let mut was = 0;
        VirtualProtect(
            memory.code as *const _,
            CODE_BYTES,
            PAGE_EXECUTE_READ,
            &mut was,
        ) != 0
            && FlushInstructionCache(
                GetCurrentProcess(),
                memory.code as *const _,
                code.bytes.len(),
            ) != 0
            && {
                let entry = (memory.code + code.entry) as *const IMAGE_RUNTIME_FUNCTION_ENTRY;
                RtlAddFunctionTable(entry, 1, memory.code as u64) && {
                    memory.table = entry as usize;
                    true
                }
            }
    };
    if !sealed {
        unsafe { memory.free() };
        return Err(unplaced("the stubs could not be made code"));
    }
    let aims = Aims {
        hold: memory.code,
        probe: memory.code + code.probe,
        look: memory.code + code.look,
        shifted: memory.shifted,
    };
    let Some(writes) = writes(base, &aims) else {
        unsafe { memory.free() };
        return Err(unplaced("our pages are out of reach of the title's code"));
    };
    let outcome = apply(
        &writes,
        // SAFETY: the places, inside the image (compared by `check`).
        |at, old| unsafe { std::slice::from_raw_parts((base + at) as *const u8, old.len()) } == old,
        // SAFETY: whole instructions of the title's code, compared first by
        // `patch` itself; no title thread runs yet.
        |at, old, new| unsafe { larp_loader::patch(base + at, old, new) }.is_ok(),
    );
    match outcome {
        Outcome::Done => Ok(Placed {
            base,
            writes,
            memory,
        }),
        Outcome::Differs(at) => {
            unsafe { memory.free() };
            Err(unplaced(&format!(
                "title+{at:#x} changed since it was compared"
            )))
        }
        Outcome::Failed { restored } => {
            // Taken back: nothing aims at our memory. Not: it stays.
            if restored {
                unsafe { memory.free() };
            }
            Err(Unplaced {
                restored,
                ..unplaced("a write to the title's code was refused")
            })
        }
    }
}

impl Placed {
    /// Puts the six places back as they were, and gives back our memory:
    /// whether all went back (if not, the memory stays).
    ///
    /// # Safety
    /// No title thread runs yet.
    pub(super) unsafe fn undo(self) -> bool {
        let base = self.base;
        // SAFETY: what `place` wrote, compared again by `patch`; the
        // caller's promise.
        let restored = undo(&self.writes, &mut |at, old, new| unsafe {
            larp_loader::patch(base + at, old, new).is_ok()
        });
        if restored {
            // SAFETY: nothing aims at it any more.
            unsafe { self.memory.free() };
        }
        restored
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The image offset an instruction's displacement reaches.
    fn target(site_at: usize, code: &[u8], disp_at: usize, next_at: usize) -> i64 {
        let d = i32::from_le_bytes(code[disp_at..disp_at + 4].try_into().unwrap());
        (site_at + next_at) as i64 + i64::from(d)
    }

    #[test]
    fn each_rewrite_is_as_long_as_what_it_replaces() {
        assert_eq!(PREV_DAY_FIXED.len(), PREV_DAY.bytes.len());
        assert_eq!(CLEAR_FIXED.len(), CLEAR.bytes.len());
        let aims = Aims {
            hold: 0x1_5000_0000,
            probe: 0x1_5000_0100,
            look: 0x1_5000_0180,
            shifted: 0x1_5001_0000,
        };
        let writes = writes(0x1_4000_0000, &aims).expect("in reach");
        assert_eq!(writes.len(), SITES.len());
        for (w, site) in writes.iter().zip(SITES) {
            assert_eq!((w.at, w.old), (site.at, site.bytes));
            assert_eq!(w.new.len(), w.old.len(), "{}", w.what);
            assert_ne!(w.new, w.old, "{}", w.what);
        }
    }

    #[test]
    fn in_place_fix_rip_relative_targets_are_exact() {
        // PREV_DAY and PREV_DAY_FIXED both add [+0xab46528] (weather types array).
        assert_eq!(target(PREV_DAY.at, PREV_DAY.bytes, 21, 25), 0xab4_6528);
        assert_eq!(target(PREV_DAY.at, PREV_DAY_FIXED, 23, 27), 0xab4_6528);

        // CLEAR and CLEAR_FIXED both jump to +0x2370c10; CLEAR_FIXED clears +0xab461c5.
        assert_eq!(target(CLEAR.at, CLEAR.bytes, 7, 11), 0x237_0c10);
        assert_eq!(target(CLEAR.at, CLEAR_FIXED, 6, 11), 0xab4_61c5);
        assert_eq!(target(CLEAR.at, CLEAR_FIXED, 15, 19), 0x237_0c10);

        // NOW_CHECK calls EVAL_AT_HOURS (+0x1581280).
        assert_eq!(
            target(NOW_CHECK.at, NOW_CHECK.bytes, 1, 5),
            EVAL_AT_HOURS as i64
        );
        // Both PROBES call ADD_SECONDS (+0x51acfb0).
        for probe in &PROBES {
            assert_eq!(target(probe.at, probe.bytes, 4, 8), ADD_SECONDS as i64);
        }
        // HOLD calls +0x30136a0 and loads CLOCK (+0xab5cdc0).
        assert_eq!(
            target(HOLD.at, HOLD.bytes, HOLD_CALL + 1, HOLD_CALL + 5),
            0x301_36a0
        );
        assert_eq!(
            target(HOLD.at, HOLD.bytes, HOLD_LEA + 3, HOLD_LEA + 7),
            CLOCK as i64
        );
    }

    /// The functions' first bytes compared are the ones whose bodies hold
    /// the places, and read the globals the title's weather has there.
    #[test]
    fn the_functions_compared_are_the_places_own() {
        let [look, prev, release, clear] = &ENTRIES;
        // mov rax, [weather sets]; mov ecx, [forced type].
        assert_eq!(target(prev.at, prev.bytes, 5, 9), 0xab4_6538);
        assert_eq!(target(clear.at, clear.bytes, 2, 6), 0xab4_61cc);
        // Each place lies after its function's first bytes, and not far.
        for (entry, site) in [
            (look, &NOW_CHECK),
            (prev, &PREV_DAY),
            (release, &PROBES[0]),
            (release, &HOLD),
            (clear, &CLEAR),
        ] {
            assert!(
                (entry.at + entry.bytes.len()..entry.at + 0x300).contains(&site.at),
                "{}",
                site.what
            );
        }
        // The look's frame (`sub rsp, 38h`) is the one its tail takes down.
        assert_eq!(&NOW_CHECK.bytes[6..], &[0x48, 0x83, 0xc4, 0x38, 0xc3]);
        // No two places, or a place and a function's first bytes, share a byte.
        let mut spans: Vec<(usize, usize)> = SITES
            .iter()
            .copied()
            .chain(&ENTRIES)
            .map(|s| (s.at, s.at + s.bytes.len()))
            .collect();
        spans.sort_unstable();
        assert!(spans.windows(2).all(|w| w[0].1 <= w[1].0), "{spans:x?}");
    }

    #[test]
    fn hold_stub_unwind_entry_is_aligned_and_well_formed() {
        let code = hold_stub(0x1_4000_0000, 0x1_4001_0000);
        assert!(code.starts_with(&HOLD_PROLOGUE));
        assert_eq!(*code.last().unwrap(), 0xc3);
        let code_len = code.len() as u32;
        let (blob, entry) = with_unwind(code);
        assert_eq!(entry % 4, 0);
        assert_eq!(blob.len(), entry + 12);
        let begin = u32::from_le_bytes(blob[entry..entry + 4].try_into().unwrap());
        let end = u32::from_le_bytes(blob[entry + 4..entry + 8].try_into().unwrap());
        let unwind_at = u32::from_le_bytes(blob[entry + 8..entry + 12].try_into().unwrap());
        assert_eq!(begin, 0);
        assert_eq!(end, code_len);
        assert_eq!(unwind_at as usize, code_len.next_multiple_of(4) as usize);
        assert_eq!(
            &blob[unwind_at as usize..unwind_at as usize + HOLD_UNWIND.len()],
            &HOLD_UNWIND
        );
        // Probe and look stubs tail-jump cleanly via `jmp rax`.
        assert!(probe_stub(0x1_4000_0000).ends_with(&[0xff, 0xe0]));
        assert!(look_stub(0x1_4000_0000).ends_with(&[0xff, 0xe0]));
        // All three fit the page, the probe's and the look's after the hold's entry.
        let code = super::code(0x1_4000_0000, 0x1_4001_0000);
        assert!(code.bytes.len() <= CODE_BYTES);
        assert!(
            code.entry + 12 <= code.probe
                && code.probe.is_multiple_of(16)
                && code.look.is_multiple_of(16)
        );
        assert!(code.bytes[code.probe..].starts_with(&probe_stub(0x1_4000_0000)));
        assert!(code.bytes[code.look..].starts_with(&look_stub(0x1_4000_0000)));
    }

    #[test]
    fn the_rewrites_aim_at_the_stubs_and_the_shifted_clock() {
        let base = 0x1_4000_0000;
        let aims = Aims {
            hold: 0x1_3000_0000,
            probe: 0x1_3000_0100,
            look: 0x1_3000_0180,
            shifted: 0x1_3001_0000,
        };
        let writes = writes(base, &aims).unwrap();
        let reach =
            |w: &Write, disp: usize, next: usize| target(base + w.at, &w.new, disp, next) as usize;
        assert_eq!(reach(&writes[0], HOLD_CALL + 1, HOLD_CALL + 5), aims.hold);
        assert_eq!(reach(&writes[0], HOLD_LEA + 3, HOLD_LEA + 7), aims.shifted);
        assert_eq!(writes[0].new[..HOLD_CALL], HOLD.bytes[..HOLD_CALL]);
        for w in &writes[1..3] {
            assert_eq!(
                w.new[..PROBE_CALL],
                w.old[..PROBE_CALL],
                "the vzeroupper stays"
            );
            assert_eq!(reach(w, PROBE_CALL + 1, PROBE_CALL + 5), aims.probe);
        }
        assert_eq!(reach(&writes[3], 1, 5), aims.look);
        assert_eq!(writes[3].new[5..], NOW_CHECK.bytes[5..]);
        // Out of reach: nothing.
        assert!(
            super::writes(
                base,
                &Aims {
                    hold: base + (3 << 30),
                    ..aims
                }
            )
            .is_none()
        );
    }

    fn fake_writes() -> Vec<Write> {
        let aims = Aims {
            hold: 0x1_5000_0000,
            probe: 0x1_5000_0100,
            look: 0x1_5000_0180,
            shifted: 0x1_5001_0000,
        };
        writes(0x1_4000_0000, &aims).unwrap()
    }

    #[test]
    fn every_site_must_match_before_any_write() {
        use std::cell::Cell;
        let writes = fake_writes();
        for bad in writes.iter().map(|w| w.at) {
            let written = Cell::new(0);
            let result = apply(
                &writes,
                |at, _| at != bad,
                |_, _, _| {
                    written.set(written.get() + 1);
                    true
                },
            );
            assert_eq!(result, Outcome::Differs(bad));
            assert_eq!(written.get(), 0);
        }
    }

    #[test]
    fn all_sites_apply_or_restore() {
        use std::{cell::RefCell, collections::BTreeMap};
        let writes = fake_writes();
        let original: BTreeMap<_, _> = writes.iter().map(|w| (w.at, w.old.to_vec())).collect();
        for fail in 0..=writes.len() {
            let state = RefCell::new(original.clone());
            let mut count = 0;
            let result = apply(
                &writes,
                |at, old| state.borrow().get(&at).is_some_and(|b| b == old),
                |at, old, new| {
                    let mut state = state.borrow_mut();
                    assert_eq!(state[&at], old);
                    count += 1;
                    if count == fail + 1 {
                        return false;
                    }
                    state.insert(at, new.to_vec());
                    true
                },
            );
            if fail < writes.len() {
                assert_eq!(result, Outcome::Failed { restored: true });
                assert_eq!(*state.borrow(), original);
            } else {
                assert_eq!(result, Outcome::Done);
                for w in &writes {
                    assert_eq!(state.borrow()[&w.at], w.new);
                }
                // And taken back whole (the hook after them refused).
                assert!(undo(&writes, &mut |at, old, new| {
                    let mut state = state.borrow_mut();
                    assert_eq!(state[&at], old);
                    state.insert(at, new.to_vec());
                    true
                }));
                assert_eq!(*state.borrow(), original);
            }
        }
    }

    #[test]
    fn failed_rollback_is_reported() {
        let mut count = 0;
        let result = apply(
            &fake_writes(),
            |_, _| true,
            |_, _, _| {
                count += 1;
                count == 1
            },
        );
        assert_eq!(result, Outcome::Failed { restored: false });
    }

    /// The whole of it on an image of ours with the title's bytes at the
    /// six places and small stand-ins for the title's date-time functions:
    /// written, the stubs run and do what they are for, and taken back.
    #[test]
    fn placed_on_a_stand_in_image_the_stubs_run_and_it_is_taken_back() {
        use windows_sys::Win32::System::Diagnostics::Debug::RtlLookupFunctionEntry;
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree,
        };
        let size = (CLOCK + CLOCK_BYTES).next_multiple_of(0x1000);
        // SAFETY: a fresh allocation of ours.
        let base = unsafe {
            VirtualAlloc(
                std::ptr::null(),
                size,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_EXECUTE_READWRITE,
            )
        } as usize;
        assert_ne!(base, 0);
        let put = |at: usize, bytes: &[u8]| {
            // SAFETY: inside our allocation.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), (base + at) as *mut u8, bytes.len())
            }
        };
        // SAFETY: our image, all zeroes.
        assert!(unsafe { check(base, size) }.is_err());
        for site in SITES.into_iter().chain(&ENTRIES) {
            put(site.at, site.bytes);
        }
        // add_days: add [rcx+4], edx; add_seconds: add [rcx+18h], edx;
        // date_init, time_init: ret; set_date: the three fields;
        // set_time: mov eax, [rdx]; mov [rcx+8], eax; eval: cvttss2si eax, xmm0.
        put(ADD_DAYS, &[0x01, 0x51, 0x04, 0xc3]);
        put(ADD_SECONDS, &[0x01, 0x51, 0x18, 0xc3]);
        put(DATE_INIT, &[0xc3]);
        put(TIME_INIT, &[0xc3]);
        put(
            SET_DATE,
            &[
                0x89, 0x51, 0x04, 0x44, 0x89, 0x41, 0x08, 0x44, 0x89, 0x49, 0x0c, 0xc3,
            ],
        );
        put(SET_TIME, &[0x8b, 0x02, 0x89, 0x41, 0x08, 0xc3]);
        put(EVAL_AT_HOURS, &[0xf3, 0x0f, 0x2c, 0xc0, 0xc3]);
        let clock: [i32; 8] = [3, 10, 5, 2026, 12, 0, 30, 0];
        put(
            CLOCK,
            &clock
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<_>>(),
        );
        put(DAY_OFFSET, &3i32.to_le_bytes());
        put(TIME_OFFSET, &0.25f32.to_le_bytes());
        put(SECONDS_PER_DAY, &86_400f32.to_le_bytes());
        put(HOURS_PER_DAY, &24f32.to_le_bytes());

        // SAFETY: our image, as the title's would be before it runs.
        unsafe { check(base, size) }.expect("the places as the title has them");
        // SAFETY: as above.
        let placed = unsafe { place(base) }.unwrap_or_else(|e| panic!("{}", e.why));
        // SAFETY: our image's bytes, or our memory the rewrites aim at.
        let read_at = |addr: usize, len: usize| {
            unsafe { std::slice::from_raw_parts(addr as *const u8, len) }.to_vec()
        };
        let read = |at: usize, len: usize| read_at(base + at, len);
        for w in &placed.writes {
            assert_eq!(read(w.at, w.new.len()), w.new, "{}", w.what);
        }
        let aim = |at: usize| target(base + at, &read(at, 5), 1, 5) as usize;
        let hold = aim(HOLD.at + HOLD_CALL);
        let probe = aim(PROBES[1].at + PROBE_CALL);
        let look = aim(NOW_CHECK.at);
        assert_eq!(hold, placed.memory.code);
        // The hold's stub has unwind data, found from inside it.
        let mut image = 0u64;
        // SAFETY: a lookup of our own code's entry.
        let found =
            unsafe { RtlLookupFunctionEntry(hold as u64 + 8, &mut image, std::ptr::null_mut()) };
        assert_eq!(found as usize, placed.memory.table);
        assert_eq!(image, hold as u64);

        // The hold: the clock's date with the day offset, the time asked for.
        let mut out = [0i32; 8];
        let time = 777u32;
        // SAFETY: our stub, as the release calls the function it stands for.
        let ret = unsafe {
            let hold: unsafe extern "system" fn(*mut i32, *const u32) -> *mut i32 =
                std::mem::transmute(hold);
            hold(out.as_mut_ptr(), &time)
        };
        assert_eq!(ret, out.as_mut_ptr());
        assert_eq!(out[1..4], [10 + 3, 5, 2026]);
        assert_eq!(out[6], 777);
        // The shifted clock: the day and the time offset (a quarter day) added.
        let held = read(HOLD.at, HOLD.bytes.len());
        let shifted = read_at(
            target(base + HOLD.at, &held, HOLD_LEA + 3, HOLD_LEA + 7) as usize,
            32,
        );
        let shifted: Vec<i32> = shifted
            .chunks_exact(4)
            .map(|b| i32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        assert_eq!((shifted[1], shifted[6]), (13, 30 + 21_600));
        // A probe: the time offset's seconds added to the seconds asked.
        let mut date = [0i32; 8];
        date[6] = 5;
        // SAFETY: our stub, as the release calls add_seconds.
        unsafe {
            let probe: unsafe extern "system" fn(*mut i32, i32) = std::mem::transmute(probe);
            probe(date.as_mut_ptr(), 100);
        }
        assert_eq!(date[6], 5 + 100 + 21_600);
        // The look: the time offset's hours added to the hours asked.
        // SAFETY: our stub, as the hand-back calls eval_at_hours.
        let hours = unsafe {
            let look: unsafe extern "system" fn(f32, usize, usize) -> i32 =
                std::mem::transmute(look);
            look(2.5, 0, 0)
        };
        assert_eq!(hours, 8);

        // Taken back: the title's bytes again.
        // SAFETY: nothing runs the image.
        assert!(unsafe { placed.undo() });
        for site in SITES {
            assert_eq!(read(site.at, site.bytes.len()), site.bytes, "{}", site.what);
        }
        // SAFETY: ours, unreferenced.
        unsafe { VirtualFree(base as *mut _, 0, MEM_RELEASE) };
    }
}
