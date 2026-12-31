// Frayxel 0.9.1 V2, Windows x64/ARM64. See vendor/frayxel/frayxel_rt{,_d3d12}.h.
use anyhow::{Context, Result, ensure};
use std::ffi::{CStr, c_char, c_void};
use windows::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::*,
    },
    core::{HSTRING, s},
};
pub type Ptr = *mut c_void;
pub const VERSION: u32 = 0x20000;
pub const MAX_OUTPUTS: usize = 5;
pub const STATUS_UNSUPPORTED: i32 = -2;
pub const VARIANT_STANDARD: u32 = 0;
pub const VARIANT_PERFORMANCE: u32 = 1;
pub const VARIANT_BALANCED: u32 = 2;
pub const CAP_FLOW: u32 = 1;
pub const CAP_MODEL_2X: u32 = 2;
pub const CAP_TIMING: u32 = 8;
pub const CAP_SCRGB: u32 = 16;
pub const CAP_PHASES: u32 = 64;
#[allow(dead_code)]
pub const CAP_BGRA_OUTPUT: u32 = 4096;
#[allow(dead_code)]
pub const CAP_CACHED_FLOW: u32 = 8192;
pub const OPT_HALF_FLOW: u32 = 1;
pub const OPT_WIDE_MOTION: u32 = 2;
pub const OPT_PIXEL_ART: u32 = 4;
pub const OPT_SCRGB: u32 = 16;
#[allow(dead_code)]
pub const OPT_BGRA_OUTPUT: u32 = 64;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Phases {
    pub count: u32,
    pub times: [f32; MAX_OUTPUTS],
}
impl Phases {
    pub fn from_slice(times: &[f32]) -> Self {
        let count = times.len().min(MAX_OUTPUTS);
        let mut out = Self {
            count: count as u32,
            times: [0.; MAX_OUTPUTS],
        };
        out.times[..count].copy_from_slice(&times[..count]);
        out
    }
}
pub type RecordPhases12 =
    unsafe extern "C" fn(Ptr, *const Input, *const Phases, *mut Output) -> i32;

#[repr(C)]
#[derive(Default)]
pub struct Config {
    pub size: u32,
    pub algorithm: u32,
    pub variant: u32,
    pub weight_count: u32,
    pub weights: *const f32,
    pub options: u32,
    pub luma: u32,
}
#[repr(C)]
#[derive(Default)]
pub struct Caps {
    pub size: u32,
    pub flags: u32,
    pub max_flow: u32,
    pub max_model: u32,
}
#[repr(C)]
#[derive(Default)]
pub struct Input {
    pub size: u32,
    pub reset: u32,
    pub factor: u32,
    pub mask: u32,
    pub frame: u64,
    pub timestamp: u64,
    pub slot: u32,
    pub commands: Ptr,
    pub current: Ptr,
    pub outputs: [Ptr; MAX_OUTPUTS],
}
#[repr(C)]
#[derive(Default)]
pub struct Output {
    pub size: u32,
    pub mask: u32,
    pub previous: u64,
    pub current: u64,
}
#[repr(C)]
#[derive(Default)]
pub struct Timing {
    pub size: u32,
    pub mask: u32,
    pub previous: u64,
    pub current: u64,
    pub flow: f64,
    pub fusion: f64,
}
#[repr(C)]
#[derive(Default)]
pub struct Api {
    size: u32,
    version: u32,
    pub caps: Option<unsafe extern "C" fn(Ptr, *mut Caps) -> i32>,
    pub create: Option<unsafe extern "C" fn(Ptr, *const Config, u64, *mut Ptr) -> i32>,
    pub format: Option<unsafe extern "C" fn(Ptr, u32, *mut u32) -> i32>,
    pub record: Option<unsafe extern "C" fn(Ptr, *const Input, *mut Output) -> i32>,
    pub submitted: Option<unsafe extern "C" fn(Ptr, u32, Ptr, u64) -> i32>,
    pub cancel: Option<unsafe extern "C" fn(Ptr, u32) -> i32>,
    pub retire: Option<unsafe extern "C" fn(Ptr, u32) -> i32>,
    reset: Option<unsafe extern "C" fn(Ptr) -> i32>,
    pub destroy: Option<unsafe extern "C" fn(Ptr)>,
    error: Option<unsafe extern "C" fn() -> *const c_char>,
    pub timing: Option<unsafe extern "C" fn(Ptr, *mut Timing) -> i32>,
    pub bytes: Option<unsafe extern "C" fn(Ptr) -> u64>,
}
const _: () = assert!(
    size_of::<Api>() == 104
        && size_of::<Input>() == 96
        && size_of::<Config>() == 32
        && size_of::<Phases>() == 24
);
pub struct Library(HMODULE);
impl Library {
    pub fn symbol(
        &self,
        entry: windows::core::PCSTR,
    ) -> Option<unsafe extern "system" fn() -> isize> {
        unsafe { GetProcAddress(self.0, entry) }
    }
}
impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            let _ = FreeLibrary(self.0);
        }
    }
}
impl Api {
    pub fn load() -> Result<(Self, Library)> {
        let (lib, addr) = load("frayxel_d3d12.dll", s!("fxGetRealtimeApiD3D12"))?;
        unsafe {
            let get: unsafe extern "C" fn(u32, *mut Self) -> i32 = std::mem::transmute(addr);
            let mut a = Self {
                size: size_of::<Self>() as u32,
                ..Default::default()
            };
            ensure!(
                get(VERSION, &mut a) == 0
                    && a.version == VERSION
                    && a.size >= size_of::<Self>() as u32
                    && a.caps.is_some()
                    && a.create.is_some()
                    && a.format.is_some()
                    && a.record.is_some()
                    && a.submitted.is_some()
                    && a.cancel.is_some()
                    && a.retire.is_some()
                    && a.destroy.is_some(),
                "Frayxel ABI mismatch"
            );
            Ok((a, lib))
        }
    }
    pub fn check(&self, code: i32) -> Result<()> {
        check(code, self.error)
    }
}
pub type LastError = Option<unsafe extern "C" fn() -> *const c_char>;
pub fn check(code: i32, error: LastError) -> Result<()> {
    if code == 0 {
        return Ok(());
    }
    if code == -3 {
        anyhow::bail!("engine.lost")
    }
    let msg = unsafe {
        error
            .map(|f| f())
            .filter(|p| !p.is_null())
            .map(|p| CStr::from_ptr(p).to_string_lossy().into_owned())
    };
    anyhow::bail!("Frayxel {code} {}", msg.unwrap_or_default())
}

pub fn load(
    name: &str,
    entry: windows::core::PCSTR,
) -> Result<(Library, unsafe extern "system" fn() -> isize)> {
    #[cfg(test)]
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("vendor/frayxel")
        .join(name);
    #[cfg(not(test))]
    let file = std::env::current_exe()?.with_file_name(name);
    unsafe {
        let lib = Library(LoadLibraryExW(
            &HSTRING::from(file.as_os_str()),
            None,
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        )?);
        let addr = GetProcAddress(lib.0, entry).context("Frayxel entry point")?;

        Ok((lib, addr))
    }
}
