//! ============================================================================
//!  os_tkmonitor 2.0 - a lightweight Windows system monitor, rewritten in Rust
//!
//!  Original: https://github.com/frank038/os_tkmonitor (Python 3 / Tkinter)
//!  This port: single file, zero crates, raw Win32 (GDI) - one small .exe.
//!
//!  Tabs:
//!    CPU      - total load graph, gauge, per-core bars with frequency
//!    Memory   - physical / commit / available, usage history
//!    Disks    - volumes, free space, aggregate read/write throughput
//!    Network  - up/down rates, totals, per-interface rates, history
//!    GPU      - adapter, dedicated VRAM, utilization (vendor-neutral via PDH)
//!    System   - OS, host, CPU, RAM, uptime, this process' own footprint
//!
//!  Build:
//!    rustc --edition 2021 -O -C panic=abort -C lto=fat -C codegen-units=1
//!          -C strip=symbols -C debuginfo=0 -C target-feature=+crt-static
//!          os_tkmonitor.rs -o os_tkmonitor.exe
//!
//!  Keys: 1..6 switch tabs, Left/Right switch, Esc quits.
//! ============================================================================

#![windows_subsystem = "windows"]
#![allow(non_snake_case, non_upper_case_globals, dead_code)]

use std::ffi::c_void;

// ---------------------------------------------------------------------------
// Win32 primitive types
// ---------------------------------------------------------------------------

type Bool = i32;
type Uint = u32;
type Dword = u32;
type Handle = isize;
type Hdc = isize;
type Hwnd = isize;
type Hbrush = isize;
type Hpen = isize;
type Hfont = isize;
type Hbitmap = isize;
type Hkey = isize;
type Hinstance = isize;
type Hcursor = isize;
type Lresult = isize;
type Wparam = usize;
type Lparam = isize;

type WndProc = Option<extern "system" fn(Hwnd, Uint, Wparam, Lparam) -> Lresult>;

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Rect {
    fn new(l: i32, t: i32, r: i32, b: i32) -> Rect {
        Rect { left: l, top: t, right: r, bottom: b }
    }
    fn w(self) -> i32 { self.right - self.left }
    fn h(self) -> i32 { self.bottom - self.top }
    fn inset(self, d: i32) -> Rect {
        Rect::new(self.left + d, self.top + d, self.right - d, self.bottom - d)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: Uint,
    w_param: Wparam,
    l_param: Lparam,
    time: Dword,
    pt: Point,
    l_private: Dword,
}

#[repr(C)]
struct PaintStruct {
    hdc: Hdc,
    f_erase: Bool,
    rc_paint: Rect,
    f_restore: Bool,
    f_inc_update: Bool,
    reserved: [u8; 32],
}

#[repr(C)]
struct WndClassW {
    style: Uint,
    lpfn_wnd_proc: WndProc,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: Hinstance,
    h_icon: isize,
    h_cursor: Hcursor,
    hbr_background: Hbrush,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
}

#[repr(C)]
struct MinMaxInfo {
    reserved: Point,
    max_size: Point,
    max_position: Point,
    min_track: Point,
    max_track: Point,
}

#[repr(C)]
#[derive(Default)]
struct MemoryStatusEx {
    length: Dword,
    memory_load: Dword,
    total_phys: u64,
    avail_phys: u64,
    total_page_file: u64,
    avail_page_file: u64,
    total_virtual: u64,
    avail_virtual: u64,
    avail_extended_virtual: u64,
}

#[repr(C)]
struct OsVersionInfoW {
    size: Dword,
    major: Dword,
    minor: Dword,
    build: Dword,
    platform: Dword,
    csd: [u16; 128],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PdhFmtCounterValue {
    status: Dword,
    pad: Dword,
    value: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PdhFmtCounterValueItem {
    name: *const u16,
    value: PdhFmtCounterValue,
}

#[repr(C)]
#[derive(Default)]
struct ProcessMemoryCounters {
    cb: Dword,
    page_fault_count: Dword,
    peak_working_set: usize,
    working_set: usize,
    quota_peak_paged: usize,
    quota_paged: usize,
    quota_peak_nonpaged: usize,
    quota_nonpaged: usize,
    pagefile: usize,
    peak_pagefile: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MibIfRow {
    name: [u16; 256],
    index: Dword,
    if_type: Dword,
    mtu: Dword,
    speed: Dword,
    phys_addr_len: Dword,
    phys_addr: [u8; 8],
    admin_status: Dword,
    oper_status: Dword,
    last_change: Dword,
    in_octets: Dword,
    in_ucast: Dword,
    in_nucast: Dword,
    in_discards: Dword,
    in_errors: Dword,
    in_unknown: Dword,
    out_octets: Dword,
    out_ucast: Dword,
    out_nucast: Dword,
    out_discards: Dword,
    out_errors: Dword,
    out_qlen: Dword,
    descr_len: Dword,
    descr: [u8; 256],
}

impl Default for MibIfRow {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

// ---------------------------------------------------------------------------
// Win32 imports
// ---------------------------------------------------------------------------

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(lp_wnd_class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: Dword,
        class_name: *const u16,
        window_name: *const u16,
        style: Dword,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Hwnd,
        menu: isize,
        instance: Hinstance,
        param: *mut c_void,
    ) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, msg: Uint, w: Wparam, l: Lparam) -> Lresult;
    fn DestroyWindow(hwnd: Hwnd) -> Bool;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> Bool;
    fn UpdateWindow(hwnd: Hwnd) -> Bool;
    fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: Uint, max: Uint) -> Bool;
    fn TranslateMessage(msg: *const Msg) -> Bool;
    fn DispatchMessageW(msg: *const Msg) -> Lresult;
    fn PostQuitMessage(code: i32);
    fn BeginPaint(hwnd: Hwnd, ps: *mut PaintStruct) -> Hdc;
    fn EndPaint(hwnd: Hwnd, ps: *const PaintStruct) -> Bool;
    fn InvalidateRect(hwnd: Hwnd, rect: *const Rect, erase: Bool) -> Bool;
    fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> Bool;
    fn SetTimer(hwnd: Hwnd, id: usize, elapse: Uint, func: *mut c_void) -> usize;
    fn KillTimer(hwnd: Hwnd, id: usize) -> Bool;
    fn LoadCursorW(instance: Hinstance, name: *const u16) -> Hcursor;
    fn SetCursor(cursor: Hcursor) -> Hcursor;
    fn GetSystemMetrics(index: i32) -> i32;
    fn MessageBoxW(hwnd: Hwnd, text: *const u16, caption: *const u16, kind: Uint) -> i32;
    fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> Bool;
    fn DrawTextW(hdc: Hdc, text: *const u16, len: i32, rect: *mut Rect, format: Uint) -> i32;
    fn SetProcessDPIAware() -> Bool;
    fn SetProcessDpiAwarenessContext(value: isize) -> Bool;
    fn GetDpiForWindow(hwnd: Hwnd) -> Uint;
    fn SetForegroundWindow(hwnd: Hwnd) -> Bool;
    fn GetDC(hwnd: Hwnd) -> Hdc;
    fn ReleaseDC(hwnd: Hwnd, hdc: Hdc) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
    fn CreateCompatibleBitmap(hdc: Hdc, w: i32, h: i32) -> Hbitmap;
    fn SelectObject(hdc: Hdc, obj: Handle) -> Handle;
    fn DeleteObject(obj: Handle) -> Bool;
    fn DeleteDC(hdc: Hdc) -> Bool;
    fn BitBlt(dst: Hdc, x: i32, y: i32, w: i32, h: i32, src: Hdc, sx: i32, sy: i32, rop: Dword) -> Bool;
    fn CreateSolidBrush(color: Dword) -> Hbrush;
    fn CreatePen(style: i32, width: i32, color: Dword) -> Hpen;
    fn Rectangle(hdc: Hdc, l: i32, t: i32, r: i32, b: i32) -> Bool;
    fn FillRect(hdc: Hdc, rect: *const Rect, brush: Hbrush) -> i32;
    fn RoundRect(hdc: Hdc, l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> Bool;
    fn MoveToEx(hdc: Hdc, x: i32, y: i32, old: *mut Point) -> Bool;
    fn LineTo(hdc: Hdc, x: i32, y: i32) -> Bool;
    fn Polyline(hdc: Hdc, points: *const Point, count: i32) -> Bool;
    fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
    fn SetTextColor(hdc: Hdc, color: Dword) -> Dword;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: Dword,
        underline: Dword,
        strike_out: Dword,
        charset: Dword,
        out_precision: Dword,
        clip_precision: Dword,
        quality: Dword,
        pitch_and_family: Dword,
        face: *const u16,
    ) -> Hfont;
    fn GetStockObject(index: i32) -> Handle;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Hinstance;
    fn GetTickCount64() -> u64;
    fn GetSystemTimes(idle: *mut u64, kernel: *mut u64, user: *mut u64) -> Bool;
    fn GlobalMemoryStatusEx(buf: *mut MemoryStatusEx) -> Bool;
    fn GetLogicalDrives() -> Dword;
    fn GetDriveTypeW(root: *const u16) -> Uint;
    fn GetVolumeInformationW(
        root: *const u16,
        label: *mut u16,
        label_size: Dword,
        serial: *mut Dword,
        max_component: *mut Dword,
        flags: *mut Dword,
        fs: *mut u16,
        fs_size: Dword,
    ) -> Bool;
    fn GetDiskFreeSpaceExW(dir: *const u16, avail: *mut u64, total: *mut u64, free: *mut u64) -> Bool;
    fn GetComputerNameW(buf: *mut u16, size: *mut Dword) -> Bool;
    fn GetUserNameW(buf: *mut u16, size: *mut Dword) -> Bool;
    fn GetCurrentProcess() -> Handle;
    fn GetActiveProcessorCount(group: u16) -> Dword;
}

#[link(name = "advapi32")]
extern "system" {
    fn RegOpenKeyExW(key: Hkey, sub: *const u16, options: Dword, sam: Dword, result: *mut Hkey) -> i32;
    fn RegQueryValueExW(key: Hkey, name: *const u16, reserved: *mut Dword, kind: *mut Dword, data: *mut u8, len: *mut Dword) -> i32;
    fn RegCloseKey(key: Hkey) -> i32;
}

#[link(name = "ntdll")]
extern "system" {
    fn RtlGetVersion(info: *mut OsVersionInfoW) -> i32;
    fn NtQuerySystemInformation(class: Uint, info: *mut c_void, len: Uint, ret: *mut Uint) -> i32;
}

// PowrProf and PDH are loaded at runtime: the GNU toolchain here ships no
// import libraries for them, and this also keeps the app alive on systems
// where a performance counter DLL is missing.

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> Handle;
    fn GetProcAddress(module: Handle, name: *const u8) -> *mut c_void;
}

type CallNtPowerInformationFn = unsafe extern "system" fn(i32, *mut c_void, Uint, *mut c_void, Uint) -> i32;
type PdhOpenQueryFn = unsafe extern "system" fn(*const u16, usize, *mut isize) -> Dword;
type PdhAddCounterFn = unsafe extern "system" fn(isize, *const u16, usize, *mut isize) -> Dword;
type PdhCollectFn = unsafe extern "system" fn(isize) -> Dword;
type PdhArrayFn = unsafe extern "system" fn(isize, Dword, *mut Dword, *mut Dword, *mut c_void) -> Dword;
type PdhValueFn = unsafe extern "system" fn(isize, Dword, *mut Dword, *mut PdhFmtCounterValue) -> Dword;
type PdhCloseFn = unsafe extern "system" fn(isize) -> Dword;

static mut CALL_NT_POWER: Option<CallNtPowerInformationFn> = None;
static mut PDH_OPEN: Option<PdhOpenQueryFn> = None;
static mut PDH_ADD: Option<PdhAddCounterFn> = None;
static mut PDH_COLLECT: Option<PdhCollectFn> = None;
static mut PDH_ARRAY: Option<PdhArrayFn> = None;
static mut PDH_VALUE: Option<PdhValueFn> = None;
static mut PDH_CLOSE: Option<PdhCloseFn> = None;

fn proc_addr(module: &str, name: &str) -> *mut c_void {
    unsafe {
        let handle = LoadLibraryW(wide(module).as_ptr());
        if handle == 0 {
            return std::ptr::null_mut();
        }
        let name_c = std::ffi::CString::new(name).unwrap();
        GetProcAddress(handle, name_c.as_ptr() as *const u8)
    }
}

fn load_dynamic() {
    unsafe {
        CALL_NT_POWER = std::mem::transmute(proc_addr("powrprof.dll", "CallNtPowerInformation"));
        PDH_OPEN = std::mem::transmute(proc_addr("pdh.dll", "PdhOpenQueryW"));
        PDH_ADD = std::mem::transmute(proc_addr("pdh.dll", "PdhAddEnglishCounterW"));
        PDH_COLLECT = std::mem::transmute(proc_addr("pdh.dll", "PdhCollectQueryData"));
        PDH_ARRAY = std::mem::transmute(proc_addr("pdh.dll", "PdhGetFormattedCounterArrayW"));
        PDH_VALUE = std::mem::transmute(proc_addr("pdh.dll", "PdhGetFormattedCounterValue"));
        PDH_CLOSE = std::mem::transmute(proc_addr("pdh.dll", "PdhCloseQuery"));
    }
}

fn CallNtPowerInformation(class: i32, input: *mut c_void, input_size: Uint, output: *mut c_void, output_size: Uint) -> i32 {
    unsafe {
        match CALL_NT_POWER {
            Some(f) => f(class, input, input_size, output, output_size),
            None => -1,
        }
    }
}

fn PdhOpenQueryW(source: *const u16, user: usize, query: *mut isize) -> Dword {
    unsafe {
        match PDH_OPEN {
            Some(f) => f(source, user, query),
            None => 0x8000_4005,
        }
    }
}

fn PdhAddEnglishCounterW(query: isize, path: *const u16, user: usize, counter: *mut isize) -> Dword {
    unsafe {
        match PDH_ADD {
            Some(f) => f(query, path, user, counter),
            None => 0x8000_4005,
        }
    }
}

fn PdhCollectQueryData(query: isize) -> Dword {
    unsafe {
        match PDH_COLLECT {
            Some(f) => f(query),
            None => 0x8000_4005,
        }
    }
}

fn PdhGetFormattedCounterArrayW(counter: isize, format: Dword, size: *mut Dword, count: *mut Dword, buffer: *mut c_void) -> Dword {
    unsafe {
        match PDH_ARRAY {
            Some(f) => f(counter, format, size, count, buffer),
            None => 0x8000_4005,
        }
    }
}

fn PdhGetFormattedCounterValue(counter: isize, format: Dword, kind: *mut Dword, value: *mut PdhFmtCounterValue) -> Dword {
    unsafe {
        match PDH_VALUE {
            Some(f) => f(counter, format, kind, value),
            None => 0x8000_4005,
        }
    }
}

fn PdhCloseQuery(query: isize) -> Dword {
    unsafe {
        match PDH_CLOSE {
            Some(f) => f(query),
            None => 0x8000_4005,
        }
    }
}

#[link(name = "iphlpapi")]
extern "system" {
    fn GetIfTable(table: *mut c_void, size: *mut Dword, order: Bool) -> Dword;
}

#[link(name = "psapi")]
extern "system" {
    fn GetProcessMemoryInfo(process: Handle, counters: *mut ProcessMemoryCounters, cb: Dword) -> Bool;
}

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}

const C_BG: u32 = rgb(17, 17, 27);
const C_PANEL: u32 = rgb(24, 24, 37);
const C_CARD: u32 = rgb(30, 30, 46);
const C_CARD_HI: u32 = rgb(38, 39, 58);
const C_BORDER: u32 = rgb(49, 50, 68);
const C_TEXT: u32 = rgb(205, 214, 244);
const C_DIM: u32 = rgb(127, 132, 156);
const C_FAINT: u32 = rgb(88, 91, 112);
const C_ACCENT: u32 = rgb(137, 180, 250);
const C_GREEN: u32 = rgb(166, 227, 161);
const C_YELLOW: u32 = rgb(249, 226, 175);
const C_RED: u32 = rgb(243, 139, 168);
const C_MAUVE: u32 = rgb(203, 166, 247);
const C_TEAL: u32 = rgb(148, 226, 213);
const C_PEACH: u32 = rgb(250, 179, 135);

const WM_CREATE: Uint = 0x0001;
const WM_DESTROY: Uint = 0x0002;
const WM_SIZE: Uint = 0x0005;
const WM_PAINT: Uint = 0x000F;
const WM_CLOSE: Uint = 0x0010;
const WM_ERASEBKGND: Uint = 0x0014;
const WM_GETMINMAXINFO: Uint = 0x0024;
const WM_KEYDOWN: Uint = 0x0100;
const WM_MOUSEMOVE: Uint = 0x0200;
const WM_LBUTTONDOWN: Uint = 0x0201;
const WM_TIMER: Uint = 0x0113;
const WM_DPICHANGED: Uint = 0x02E0;

const WS_OVERLAPPEDWINDOW: Dword = 0x00CF0000;
const CW_USEDEFAULT: i32 = 0x80000000u32 as i32;
const SW_SHOW: i32 = 5;

const DT_LEFT: Uint = 0x0000;
const DT_CENTER: Uint = 0x0001;
const DT_RIGHT: Uint = 0x0002;
const DT_VCENTER: Uint = 0x0004;
const DT_SINGLELINE: Uint = 0x0020;
const DT_NOCLIP: Uint = 0x0100;
const DT_END_ELLIPSIS: Uint = 0x8000;

const PS_SOLID: i32 = 0;
const NULL_BRUSH: i32 = 5;
const NULL_PEN: i32 = 8;
const SRCCOPY: Dword = 0x00CC0020;

const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

const HKEY_LOCAL_MACHINE: Hkey = 0x80000002u32 as isize;
const KEY_READ: Dword = 0x00020019;
const REG_SZ: Dword = 1;
const REG_DWORD: Dword = 4;
const REG_QWORD: Dword = 11;

const PDH_FMT_DOUBLE: Dword = 0x00000200;
const PDH_FMT_NOCAP100: Dword = 0x00008000;

const TABS: [&str; 6] = ["CPU", "Memory", "Disks", "Network", "GPU", "System"];
const HIST_LEN: usize = 60;

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn push_str(dst: &mut Vec<u16>, s: &str) {
    dst.extend(s.encode_utf16());
}

fn human_bytes(v: u64) -> String {
    let b = v as f64;
    const K: f64 = 1024.0;
    if b >= K * K * K * K {
        format!("{:.2} TB", b / (K * K * K * K))
    } else if b >= K * K * K {
        format!("{:.2} GB", b / (K * K * K))
    } else if b >= K * K {
        format!("{:.1} MB", b / (K * K))
    } else if b >= K {
        format!("{:.0} KB", b / K)
    } else {
        format!("{:.0} B", b)
    }
}

fn human_rate(v: f64) -> String {
    if v < 1.0 {
        "0 B/s".to_string()
    } else {
        format!("{}/s", human_bytes(v as u64))
    }
}

fn human_uptime(secs: u64) -> String {
    let d = secs / 86400;
    let h = (secs % 86400) / 3600;
    let m = (secs % 3600) / 60;
    if d > 0 {
        format!("{}d {:02}:{:02}", d, h, m)
    } else {
        format!("{:02}:{:02}", h, m)
    }
}

fn ghz(mhz: u32) -> String {
    format!("{:.2} GHz", mhz as f64 / 1000.0)
}

fn parse_mhz(text: &str) -> u32 {
    if let Some(pos) = text.find("GHz") {
        text[..pos].trim().parse::<f64>().map(|v| (v * 1000.0) as u32).unwrap_or(0)
    } else {
        0
    }
}

fn lossy_ascii(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    bytes[..end].iter().map(|&b| if (32..127).contains(&b) { b as char } else { ' ' }).collect::<String>().trim().to_string()
}

fn wide_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

// ---------------------------------------------------------------------------
// Registry helpers
// ---------------------------------------------------------------------------

fn reg_str(path: &str, value: &str) -> Option<String> {
    unsafe {
        let path_w = wide(path);
        let mut key: Hkey = 0;
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, path_w.as_ptr(), 0, KEY_READ, &mut key) != 0 {
            return None;
        }
        let name_w = wide(value);
        let mut kind: Dword = 0;
        let mut len: Dword = 0;
        let rc = RegQueryValueExW(key, name_w.as_ptr(), std::ptr::null_mut(), &mut kind, std::ptr::null_mut(), &mut len);
        if rc != 0 || len == 0 || len > 65536 {
            RegCloseKey(key);
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        let rc = RegQueryValueExW(key, name_w.as_ptr(), std::ptr::null_mut(), &mut kind, buf.as_mut_ptr(), &mut len);
        RegCloseKey(key);
        if rc != 0 {
            return None;
        }
        if kind == REG_SZ || kind == 1 {
            let chars: Vec<u16> = buf
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            Some(wide_to_string(&chars).trim().to_string())
        } else {
            None
        }
    }
}

fn reg_u64(path: &str, value: &str) -> Option<u64> {
    unsafe {
        let path_w = wide(path);
        let mut key: Hkey = 0;
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, path_w.as_ptr(), 0, KEY_READ, &mut key) != 0 {
            return None;
        }
        let name_w = wide(value);
        let mut kind: Dword = 0;
        let mut len: Dword = 0;
        let rc = RegQueryValueExW(key, name_w.as_ptr(), std::ptr::null_mut(), &mut kind, std::ptr::null_mut(), &mut len);
        if rc != 0 || len == 0 || len > 64 {
            RegCloseKey(key);
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        let rc = RegQueryValueExW(key, name_w.as_ptr(), std::ptr::null_mut(), &mut kind, buf.as_mut_ptr(), &mut len);
        RegCloseKey(key);
        if rc != 0 {
            return None;
        }
        match kind {
            REG_QWORD => {
                let mut v = [0u8; 8];
                let n = buf.len().min(8);
                v[..n].copy_from_slice(&buf[..n]);
                Some(u64::from_le_bytes(v))
            }
            REG_DWORD => {
                let mut v = [0u8; 4];
                let n = buf.len().min(4);
                v[..n].copy_from_slice(&buf[..n]);
                Some(u32::from_le_bytes(v) as u64)
            }
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Sample data
// ---------------------------------------------------------------------------

#[derive(Default, Clone)]
struct MemInfo {
    total: u64,
    avail: u64,
    used: u64,
    commit_total: u64,
    commit_avail: u64,
}

#[derive(Clone)]
struct DiskInfo {
    letter: char,
    label: String,
    fs: String,
    total: u64,
    free: u64,
    used: u64,
}

#[derive(Clone)]
struct NetIf {
    name: String,
    down: f64,
    up: f64,
}

struct SysInfo {
    host: String,
    user: String,
    os: String,
    cpu: String,
    cores: usize,
    max_mhz: u32,
    ram_total: u64,
    gpu: String,
    vram: u64,
    screen_w: i32,
    screen_h: i32,
}

// ---------------------------------------------------------------------------
// Application state
// ---------------------------------------------------------------------------

struct Fonts {
    small: Hfont,
    body: Hfont,
    med: Hfont,
    h2: Hfont,
    big: Hfont,
    huge: Hfont,
}

fn make_font(px: i32, weight: i32, dpi: i32) -> Hfont {
    let height = -((px * dpi / 96).max(8));
    let face = wide("Segoe UI");
    unsafe { CreateFontW(height, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr()) }
}

impl Fonts {
    fn new(dpi: i32) -> Fonts {
        Fonts {
            small: make_font(11, 400, dpi),
            body: make_font(13, 400, dpi),
            med: make_font(13, 600, dpi),
            h2: make_font(17, 600, dpi),
            big: make_font(24, 700, dpi),
            huge: make_font(38, 700, dpi),
        }
    }
}

struct PdhData {
    query: isize,
    gpu: isize,
    disk_r: isize,
    disk_w: isize,
}

fn add_counter(query: isize, path: &str) -> isize {
    unsafe {
        let p = wide(path);
        let mut counter: isize = 0;
        if PdhAddEnglishCounterW(query, p.as_ptr(), 0, &mut counter) == 0 {
            counter
        } else {
            0
        }
    }
}

impl PdhData {
    fn new() -> PdhData {
        unsafe {
            let mut query: isize = 0;
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
                return PdhData { query: 0, gpu: 0, disk_r: 0, disk_w: 0 };
            }
            let gpu = add_counter(query, "\\GPU Engine(*)\\Utilization Percentage");
            let disk_r = add_counter(query, "\\PhysicalDisk(_Total)\\Disk Read Bytes/sec");
            let disk_w = add_counter(query, "\\PhysicalDisk(_Total)\\Disk Write Bytes/sec");
            PdhCollectQueryData(query);
            PdhData { query, gpu, disk_r, disk_w }
        }
    }
}

struct App {
    hwnd: Hwnd,
    dpi: i32,
    tab: usize,
    hover: i32,
    fonts: Fonts,
    dc: Hdc,
    bmp: Hbitmap,
    bw: i32,
    bh: i32,
    tab_rects: Vec<Rect>,

    cpu: f32,
    cores: Vec<f32>,
    freqs: Vec<u32>,
    cpu_max_mhz: u32,
    mem: MemInfo,
    disks: Vec<DiskInfo>,
    nets: Vec<NetIf>,
    net_down: f64,
    net_up: f64,
    net_total_down: u64,
    net_total_up: u64,
    gpu: f32,
    gpu_ok: bool,
    disk_read: f64,
    disk_write: f64,
    uptime: u64,
    app_mem: u64,

    hist_cpu: Vec<f32>,
    hist_mem: Vec<f32>,
    hist_net: Vec<f32>,
    hist_gpu: Vec<f32>,
    hist_disk: Vec<f32>,

    prev_cpu: (u64, u64, u64),
    prev_cores: Vec<(i64, i64, i64)>,
    prev_if: Vec<(Dword, Dword, Dword)>,
    pdh: PdhData,
    sys: SysInfo,
}

fn read_sys_times() -> (u64, u64, u64) {
    let (mut idle, mut kernel, mut user) = (0u64, 0u64, 0u64);
    unsafe {
        GetSystemTimes(&mut idle, &mut kernel, &mut user);
    }
    (idle, kernel, user)
}

fn read_cores_raw() -> Vec<(i64, i64, i64)> {
    let n = unsafe { GetActiveProcessorCount(0xFFFF) }.max(1) as usize;
    let mut buf = vec![0u8; n * 48];
    let mut ret: Uint = 0;
    let mut rc = unsafe {
        NtQuerySystemInformation(
            8,
            buf.as_mut_ptr() as *mut c_void,
            buf.len() as Uint,
            &mut ret,
        )
    };
    if rc != 0 {
        // STATUS_INFO_LENGTH_MISMATCH: retry once with the reported size.
        if (ret as usize) >= 48 {
            let need = ret as usize + 48;
            buf = vec![0u8; need];
            rc = unsafe {
                NtQuerySystemInformation(
                    8,
                    buf.as_mut_ptr() as *mut c_void,
                    need as Uint,
                    &mut ret,
                )
            };
        }
        if rc != 0 {
            return Vec::new();
        }
    }
    let count = (ret as usize / 48).min(buf.len() / 48);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        unsafe {
            let base = buf.as_ptr().add(i * 48) as *const i64;
            out.push((*base, *base.add(1), *base.add(2)));
        }
    }
    out
}

fn read_freqs() -> (Vec<u32>, u32) {
    let n = unsafe { GetActiveProcessorCount(0xFFFF) }.max(1) as usize;
    let mut buf = vec![0u8; n * 24];
    let rc = unsafe {
        CallNtPowerInformation(
            11,
            std::ptr::null_mut(),
            0,
            buf.as_mut_ptr() as *mut c_void,
            buf.len() as Uint,
        )
    };
    if rc != 0 {
        return (Vec::new(), 0);
    }
    let mut cur = Vec::with_capacity(n);
    let mut max_mhz = 0u32;
    for i in 0..n {
        unsafe {
            let base = buf.as_ptr().add(i * 24) as *const u32;
            let mhz_max = *base.add(1);
            cur.push(*base.add(2));
            if mhz_max > max_mhz {
                max_mhz = mhz_max;
            }
        }
    }
    (cur, max_mhz)
}

fn read_disks() -> Vec<DiskInfo> {
    let mut out = Vec::new();
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{}:\\", letter);
        let root_w = wide(&root);
        let kind = unsafe { GetDriveTypeW(root_w.as_ptr()) };
        if kind != 2 && kind != 3 {
            continue;
        }
        let mut total = 0u64;
        let mut free = 0u64;
        if unsafe { GetDiskFreeSpaceExW(root_w.as_ptr(), std::ptr::null_mut(), &mut total, &mut free) } == 0 {
            continue;
        }
        let mut label = [0u16; 128];
        let mut fs = [0u16; 32];
        let ok = unsafe {
            GetVolumeInformationW(
                root_w.as_ptr(),
                label.as_mut_ptr(),
                label.len() as Dword,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs.as_mut_ptr(),
                fs.len() as Dword,
            )
        };
        let (label_s, fs_s) = if ok != 0 {
            (wide_to_string(&label), wide_to_string(&fs))
        } else {
            (String::new(), String::new())
        };
        out.push(DiskInfo {
            letter,
            label: if label_s.is_empty() { "Local Disk".to_string() } else { label_s },
            fs: fs_s,
            total,
            free,
            used: total.saturating_sub(free),
        });
    }
    out
}

fn read_ifs() -> Vec<MibIfRow> {
    unsafe {
        let mut size: Dword = 0;
        GetIfTable(std::ptr::null_mut(), &mut size, 0);
        if size == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u8; size as usize + 64];
        let mut size2 = buf.len() as Dword;
        if GetIfTable(buf.as_mut_ptr() as *mut c_void, &mut size2, 0) != 0 {
            return Vec::new();
        }
        if buf.len() < 4 {
            return Vec::new();
        }
        let count = Dword::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
        let row_size = std::mem::size_of::<MibIfRow>();
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let off = 4 + i * row_size;
            if off + row_size > buf.len() {
                break;
            }
            out.push(std::ptr::read_unaligned(buf.as_ptr().add(off) as *const MibIfRow));
        }
        out
    }
}

fn pdh_array(counter: isize) -> Vec<(String, f64)> {
    unsafe {
        let fmt = PDH_FMT_DOUBLE | PDH_FMT_NOCAP100;
        let mut size: Dword = 0;
        let mut count: Dword = 0;
        let rc = PdhGetFormattedCounterArrayW(counter, fmt, &mut size, &mut count, std::ptr::null_mut());
        if rc != 0x8000_07D2 || size == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u8; size as usize];
        let rc = PdhGetFormattedCounterArrayW(counter, fmt, &mut size, &mut count, buf.as_mut_ptr() as *mut c_void);
        if rc != 0 {
            return Vec::new();
        }
        let item_size = std::mem::size_of::<PdhFmtCounterValueItem>();
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count as usize {
            let off = i * item_size;
            if off + item_size > buf.len() {
                break;
            }
            let item = std::ptr::read_unaligned(buf.as_ptr().add(off) as *const PdhFmtCounterValueItem);
            let name = if item.name.is_null() {
                String::new()
            } else {
                let mut len = 0usize;
                while len < 512 && *item.name.add(len) != 0 {
                    len += 1;
                }
                String::from_utf16_lossy(std::slice::from_raw_parts(item.name, len))
            };
            out.push((name, item.value.value));
        }
        out
    }
}

fn pdh_value(counter: isize) -> f64 {
    if counter == 0 {
        return 0.0;
    }
    unsafe {
        let mut value = PdhFmtCounterValue::default();
        let mut kind: Dword = 0;
        if PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, &mut kind, &mut value) == 0 {
            value.value
        } else {
            0.0
        }
    }
}

fn gather_sys() -> SysInfo {
    let mut host = [0u16; 256];
    let mut host_len = host.len() as Dword;
    unsafe {
        GetComputerNameW(host.as_mut_ptr(), &mut host_len);
    }
    let mut user = [0u16; 256];
    let mut user_len = user.len() as Dword;
    unsafe {
        GetUserNameW(user.as_mut_ptr(), &mut user_len);
    }

    let mut os: OsVersionInfoW = unsafe { std::mem::zeroed() };
    os.size = std::mem::size_of::<OsVersionInfoW>() as Dword;
    unsafe {
        RtlGetVersion(&mut os);
    }
    let os_name = if os.major == 10 && os.build >= 22000 {
        "Windows 11"
    } else if os.major == 10 {
        "Windows 10"
    } else if os.major == 6 && os.minor == 3 {
        "Windows 8.1"
    } else {
        "Windows"
    };
    let os_text = format!("{} (build {})", os_name, os.build);

    let cpu = reg_str("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0", "ProcessorNameString")
        .unwrap_or_else(|| "Unknown CPU".to_string());

    let mut ms = MemoryStatusEx::default();
    ms.length = std::mem::size_of::<MemoryStatusEx>() as Dword;
    unsafe {
        GlobalMemoryStatusEx(&mut ms);
    }

    let base = "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let mut gpu = String::new();
    let mut vram = 0u64;
    for i in 0..8 {
        let path = format!("{}\\{:04}", base, i);
        if let Some(desc) = reg_str(&path, "DriverDesc") {
            let mem = reg_u64(&path, "HardwareInformation.qwMemorySize")
                .or_else(|| reg_u64(&path, "HardwareInformation.MemorySize"))
                .unwrap_or(0);
            if vram == 0 || mem > vram {
                gpu = desc;
                vram = mem;
            }
        }
    }
    if gpu.is_empty() {
        gpu = "Not detected".to_string();
    }

    let (_, max_mhz) = read_freqs();

    SysInfo {
        host: wide_to_string(&host),
        user: wide_to_string(&user),
        os: os_text,
        cpu,
        cores: unsafe { GetActiveProcessorCount(0xFFFF) } as usize,
        max_mhz,
        ram_total: ms.total_phys,
        gpu,
        vram,
        screen_w: unsafe { GetSystemMetrics(0) },
        screen_h: unsafe { GetSystemMetrics(1) },
    }
}

impl App {
    fn new(hwnd: Hwnd) -> App {
        let dpi = {
            let d = unsafe { GetDpiForWindow(hwnd) };
            if d == 0 { 96 } else { d as i32 }
        };
        App {
            hwnd,
            dpi,
            tab: 0,
            hover: -1,
            fonts: Fonts::new(dpi),
            dc: 0,
            bmp: 0,
            bw: 0,
            bh: 0,
            tab_rects: Vec::new(),
            cpu: 0.0,
            cores: Vec::new(),
            freqs: Vec::new(),
            cpu_max_mhz: 0,
            mem: MemInfo::default(),
            disks: Vec::new(),
            nets: Vec::new(),
            net_down: 0.0,
            net_up: 0.0,
            net_total_down: 0,
            net_total_up: 0,
            gpu: 0.0,
            gpu_ok: false,
            disk_read: 0.0,
            disk_write: 0.0,
            uptime: 0,
            app_mem: 0,
            hist_cpu: Vec::new(),
            hist_mem: Vec::new(),
            hist_net: Vec::new(),
            hist_gpu: Vec::new(),
            hist_disk: Vec::new(),
            prev_cpu: (0, 0, 0),
            prev_cores: Vec::new(),
            prev_if: Vec::new(),
            pdh: PdhData::new(),
            sys: gather_sys(),
        }
    }

    fn prime(&mut self) {
        self.prev_cpu = read_sys_times();
        self.prev_cores = read_cores_raw();
        self.prev_if = read_ifs().iter().map(|r| (r.index, r.in_octets, r.out_octets)).collect();
        self.cpu_max_mhz = self.sys.max_mhz;
    }

    fn sample(&mut self) {
        // CPU total
        let (idle, kernel, user) = read_sys_times();
        let d_idle = idle.wrapping_sub(self.prev_cpu.0);
        let d_kernel = kernel.wrapping_sub(self.prev_cpu.1);
        let d_user = user.wrapping_sub(self.prev_cpu.2);
        let total = d_kernel + d_user;
        self.cpu = if total > 0 {
            ((total.saturating_sub(d_idle)) as f64 * 100.0 / total as f64).clamp(0.0, 100.0) as f32
        } else {
            0.0
        };
        self.prev_cpu = (idle, kernel, user);

        // Per-core load
        let raw = read_cores_raw();
        if !raw.is_empty() {
            if self.prev_cores.len() == raw.len() {
                let mut cores = Vec::with_capacity(raw.len());
                for i in 0..raw.len() {
                    let c_idle = raw[i].0.wrapping_sub(self.prev_cores[i].0);
                    let c_total = raw[i].1.wrapping_sub(self.prev_cores[i].1)
                        + raw[i].2.wrapping_sub(self.prev_cores[i].2);
                    let usage = if c_total > 0 {
                        (c_total.saturating_sub(c_idle)) as f64 * 100.0 / c_total as f64
                    } else {
                        0.0
                    };
                    cores.push(usage.clamp(0.0, 100.0) as f32);
                }
                self.cores = cores;
            }
            self.prev_cores = raw;
        }
        let (freqs, max_mhz) = read_freqs();
        self.freqs = freqs;
        if max_mhz > 0 {
            self.cpu_max_mhz = max_mhz;
        }

        // Memory
        let mut ms = MemoryStatusEx::default();
        ms.length = std::mem::size_of::<MemoryStatusEx>() as Dword;
        unsafe {
            GlobalMemoryStatusEx(&mut ms);
        }
        self.mem = MemInfo {
            total: ms.total_phys,
            avail: ms.avail_phys,
            used: ms.total_phys.saturating_sub(ms.avail_phys),
            commit_total: ms.total_page_file,
            commit_avail: ms.avail_page_file,
        };

        // Volumes
        self.disks = read_disks();

        // Network
        let rows = read_ifs();
        struct Candidate {
            name: String,
            down: f64,
            up: f64,
            key: (Dword, Dword, Dword),
        }
        let mut candidates: Vec<Candidate> = Vec::new();
        for row in &rows {
            if row.if_type == 24 || row.if_type == 131 || row.oper_status < 4 {
                continue;
            }
            let name = lossy_ascii(&row.descr);
            if name.is_empty() {
                continue;
            }
            let lower = name.to_ascii_lowercase();
            if lower.contains("npcap")
                || lower.contains("wfp native")
                || lower.contains("virtual wifi")
                || lower.contains("native wifi filter")
            {
                continue;
            }
            let mut d_in = 0u64;
            let mut d_out = 0u64;
            if let Some(prev) = self.prev_if.iter().find(|p| p.0 == row.index) {
                d_in = row.in_octets.wrapping_sub(prev.1) as u64;
                d_out = row.out_octets.wrapping_sub(prev.2) as u64;
            }
            candidates.push(Candidate {
                name,
                down: d_in as f64,
                up: d_out as f64,
                key: (row.in_octets, row.out_octets, row.speed),
            });
        }
        // Filter drivers mirror the counters of their physical adapter: fold
        // duplicates into the candidate with the shortest, cleanest name.
        let mut unique: Vec<Candidate> = Vec::new();
        for candidate in candidates {
            if let Some(existing) = unique.iter_mut().find(|u| u.key == candidate.key) {
                if candidate.name.len() < existing.name.len() {
                    existing.name = candidate.name;
                }
            } else {
                unique.push(candidate);
            }
        }
        let mut nets = Vec::new();
        let mut down_total = 0f64;
        let mut up_total = 0f64;
        for candidate in unique {
            down_total += candidate.down;
            up_total += candidate.up;
            self.net_total_down += candidate.down as u64;
            self.net_total_up += candidate.up as u64;
            nets.push(NetIf { name: candidate.name, down: candidate.down, up: candidate.up });
        }
        nets.sort_by(|a, b| (b.down + b.up).partial_cmp(&(a.down + a.up)).unwrap_or(std::cmp::Ordering::Equal));
        self.nets = nets;
        self.net_down = down_total;
        self.net_up = up_total;
        self.prev_if = rows.iter().map(|r| (r.index, r.in_octets, r.out_octets)).collect();

        // GPU + disk throughput via PDH
        if self.pdh.query != 0 {
            unsafe {
                PdhCollectQueryData(self.pdh.query);
            }
        }
        self.gpu_ok = self.pdh.gpu != 0;
        if self.pdh.gpu != 0 {
            let items = pdh_array(self.pdh.gpu);
            let mut sum_3d = 0.0;
            let mut sum_all = 0.0;
            for (name, value) in &items {
                if *value >= 0.0 {
                    sum_all += value;
                    if name.contains("engtype_3D") {
                        sum_3d += value;
                    }
                }
            }
            let summary = if sum_3d > 0.0 { sum_3d } else { sum_all };
            self.gpu = summary.clamp(0.0, 100.0) as f32;
        }
        self.disk_read = pdh_value(self.pdh.disk_r).max(0.0);
        self.disk_write = pdh_value(self.pdh.disk_w).max(0.0);

        // Uptime + own footprint
        self.uptime = unsafe { GetTickCount64() } / 1000;
        let mut pmc = ProcessMemoryCounters::default();
        pmc.cb = std::mem::size_of::<ProcessMemoryCounters>() as Dword;
        unsafe {
            GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb);
        }
        self.app_mem = pmc.working_set as u64;

        // History
        push_hist(&mut self.hist_cpu, self.cpu);
        let mem_pct = self.mem_pct();
        push_hist(&mut self.hist_mem, mem_pct);
        push_hist(&mut self.hist_net, (self.net_down + self.net_up) as f32);
        push_hist(&mut self.hist_gpu, self.gpu);
        push_hist(&mut self.hist_disk, (self.disk_read + self.disk_write) as f32);
    }

    fn mem_pct(&self) -> f32 {
        if self.mem.total == 0 {
            0.0
        } else {
            self.mem.used as f32 * 100.0 / self.mem.total as f32
        }
    }

    fn commit_pct(&self) -> f32 {
        if self.mem.commit_total == 0 {
            0.0
        } else {
            self.mem.commit_total.saturating_sub(self.mem.commit_avail) as f32 * 100.0 / self.mem.commit_total as f32
        }
    }

    fn ensure_buffer(&mut self, w: i32, h: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        if self.dc != 0 && self.bw == w && self.bh == h {
            return;
        }
        unsafe {
            if self.bmp != 0 {
                DeleteObject(self.bmp);
            }
            if self.dc != 0 {
                DeleteDC(self.dc);
            }
            let screen = GetDC(0);
            let mem = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, w, h);
            ReleaseDC(0, screen);
            SelectObject(mem, bmp);
            self.dc = mem;
            self.bmp = bmp;
            self.bw = w;
            self.bh = h;
        }
    }
}

fn push_hist(hist: &mut Vec<f32>, value: f32) {
    hist.push(value);
    if hist.len() > HIST_LEN {
        hist.remove(0);
    }
}

// ---------------------------------------------------------------------------
// Drawing primitives
// ---------------------------------------------------------------------------

fn sd(dpi: i32, v: i32) -> i32 {
    v * dpi / 96
}

fn fill(hdc: Hdc, r: Rect, color: u32) {
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(hdc, &r, brush);
        DeleteObject(brush);
    }
}

fn frame(hdc: Hdc, r: Rect, color: u32, width: i32) {
    unsafe {
        let pen = CreatePen(PS_SOLID, width, color);
        let old_pen = SelectObject(hdc, pen);
        let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
        Rectangle(hdc, r.left, r.top, r.right, r.bottom);
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
        DeleteObject(pen);
    }
}

fn round_fill(hdc: Hdc, r: Rect, radius: i32, color: u32) {
    if r.w() <= 0 || r.h() <= 0 {
        return;
    }
    let radius = radius.max(1).min(r.w() / 2).min(r.h() / 2);
    unsafe {
        let brush = CreateSolidBrush(color);
        let old_brush = SelectObject(hdc, brush);
        let old_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
        RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        DeleteObject(brush);
    }
}

fn round_frame(hdc: Hdc, r: Rect, radius: i32, color: u32, width: i32) {
    if r.w() <= 0 || r.h() <= 0 {
        return;
    }
    let radius = radius.max(1).min(r.w() / 2).min(r.h() / 2);
    unsafe {
        let pen = CreatePen(PS_SOLID, width, color);
        let old_pen = SelectObject(hdc, pen);
        let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
        RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
        DeleteObject(pen);
    }
}

fn hline(hdc: Hdc, x1: i32, x2: i32, y: i32, color: u32) {
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, color);
        let old_pen = SelectObject(hdc, pen);
        MoveToEx(hdc, x1, y, std::ptr::null_mut());
        LineTo(hdc, x2, y);
        SelectObject(hdc, old_pen);
        DeleteObject(pen);
    }
}

fn vline(hdc: Hdc, x: i32, y1: i32, y2: i32, color: u32) {
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, color);
        let old_pen = SelectObject(hdc, pen);
        MoveToEx(hdc, x, y1, std::ptr::null_mut());
        LineTo(hdc, x, y2);
        SelectObject(hdc, old_pen);
        DeleteObject(pen);
    }
}

fn polyline(hdc: Hdc, points: &[Point], color: u32, width: i32) {
    if points.len() < 2 {
        return;
    }
    unsafe {
        let pen = CreatePen(PS_SOLID, width, color);
        let old_pen = SelectObject(hdc, pen);
        Polyline(hdc, points.as_ptr(), points.len() as i32);
        SelectObject(hdc, old_pen);
        DeleteObject(pen);
    }
}

fn text(hdc: Hdc, mut r: Rect, s: &str, color: u32, font: Hfont, flags: Uint) {
    let w: Vec<u16> = s.encode_utf16().collect();
    unsafe {
        SelectObject(hdc, font);
        SetBkMode(hdc, 1);
        SetTextColor(hdc, color);
        DrawTextW(hdc, w.as_ptr(), w.len() as i32, &mut r, flags | DT_NOCLIP);
    }
}

fn card(hdc: Hdc, r: Rect, dpi: i32) {
    round_fill(hdc, r, sd(dpi, 10), C_CARD);
    round_frame(hdc, r, sd(dpi, 10), C_BORDER, 1);
}

fn hprogress(hdc: Hdc, r: Rect, frac: f32, color: u32, radius: i32) {
    round_fill(hdc, r, radius, C_CARD_HI);
    let width = (r.w() as f32 * frac.clamp(0.0, 1.0)) as i32;
    if width > 2 {
        round_fill(hdc, Rect::new(r.left, r.top, r.left + width, r.bottom), radius, color);
    }
}

fn vprogress(hdc: Hdc, r: Rect, frac: f32, color: u32, radius: i32) {
    round_fill(hdc, r, radius, C_PANEL);
    let height = (r.h() as f32 * frac.clamp(0.0, 1.0)) as i32;
    if height > 2 {
        round_fill(hdc, Rect::new(r.left, r.bottom - height, r.right, r.bottom), radius.min(height / 2), color);
    }
}

fn load_color(value: f32) -> u32 {
    if value < 50.0 {
        C_GREEN
    } else if value < 80.0 {
        C_YELLOW
    } else {
        C_RED
    }
}

struct Stat<'a> {
    title: &'a str,
    value: String,
    sub: String,
    frac: f32,
    color: u32,
}

fn stat_card(hdc: Hdc, r: Rect, stat: &Stat, fonts: &Fonts, dpi: i32) {
    card(hdc, r, dpi);
    let pad = sd(dpi, 14);
    text(hdc, Rect::new(r.left + pad, r.top + pad - sd(dpi, 2), r.right - pad, r.top + pad + sd(dpi, 16)), stat.title, C_DIM, fonts.small, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
    text(hdc, Rect::new(r.left + pad, r.top + pad + sd(dpi, 12), r.right - pad, r.top + pad + sd(dpi, 44)), &stat.value, C_TEXT, fonts.big, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
    if !stat.sub.is_empty() {
        text(hdc, Rect::new(r.left + pad, r.bottom - pad - sd(dpi, 30), r.right - pad, r.bottom - pad - sd(dpi, 14)), &stat.sub, C_DIM, fonts.small, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
    if stat.frac >= 0.0 {
        let br = Rect::new(r.left + pad, r.bottom - pad - sd(dpi, 6), r.right - pad, r.bottom - pad);
        hprogress(hdc, br, stat.frac, stat.color, sd(dpi, 3));
    }
}

fn chart(hdc: Hdc, r: Rect, data: &[f32], max: f32, color: u32, fonts: &Fonts, dpi: i32, title: &str) {
    card(hdc, r, dpi);
    let pad = sd(dpi, 14);
    let title_h = if title.is_empty() { 0 } else { sd(dpi, 24) };
    let plot = Rect::new(
        r.left + pad + sd(dpi, 62),
        r.top + pad + sd(dpi, 6) + title_h,
        r.right - pad,
        r.bottom - pad - sd(dpi, 12),
    );
    if !title.is_empty() {
        text(hdc, Rect::new(r.left + pad, r.top + pad - sd(dpi, 3), r.right - pad, r.top + pad + sd(dpi, 15)), title, C_DIM, fonts.small, DT_LEFT | DT_SINGLELINE);
    }
    if plot.w() < 10 || plot.h() < 10 {
        return;
    }
    let top = if max > 0.0 { max } else { 100.0 };
    for i in 0..=4 {
        let y = plot.bottom - (plot.h() as f32 * i as f32 / 4.0) as i32;
        hline(hdc, plot.left, plot.right, y, C_BORDER);
        let value = top * i as f32 / 4.0;
        let label = if top > 200.0 {
            human_bytes(value as u64)
        } else {
            format!("{}%", value as i32)
        };
        text(hdc, Rect::new(r.left + pad, y - sd(dpi, 8), plot.left - sd(dpi, 6), y + sd(dpi, 8)), &label, C_FAINT, fonts.small, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
    text(hdc, Rect::new(plot.left, r.bottom - pad - sd(dpi, 10), plot.right, r.bottom - pad + sd(dpi, 4)), "last 60 s", C_FAINT, fonts.small, DT_RIGHT | DT_SINGLELINE);

    if data.len() >= 2 {
        let n = data.len();
        let mut points = Vec::with_capacity(n);
        for (i, &v) in data.iter().enumerate() {
            let x = plot.left + (plot.w() - 1) * i as i32 / (n as i32 - 1);
            let y = plot.bottom - ((v / top).clamp(0.0, 1.0) * (plot.h() - 1) as f32) as i32;
            points.push(Point { x, y });
        }
        // subtle baseline glow: draw a thin second pass
        polyline(hdc, &points, color, sd(dpi, 2));
        let last = points[points.len() - 1];
        let dot = sd(dpi, 3);
        fill(hdc, Rect::new(last.x - dot, last.y - dot, last.x + dot, last.y + dot), color);
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

const DT_CALCRECT: Uint = 0x0400;

fn measure(hdc: Hdc, s: &str, font: Hfont) -> i32 {
    let w: Vec<u16> = s.encode_utf16().collect();
    let mut r = Rect::new(0, 0, 0, 0);
    unsafe {
        SelectObject(hdc, font);
        DrawTextW(hdc, w.as_ptr(), w.len() as i32, &mut r, DT_CALCRECT | DT_SINGLELINE);
    }
    r.w()
}

impl App {
    fn render(&mut self, hdc: Hdc) {
        let mut client = Rect::default();
        unsafe {
            GetClientRect(self.hwnd, &mut client);
        }
        let w = client.w();
        let h = client.h();
        let dpi = self.dpi;
        fill(hdc, client, C_BG);

        // ---- header ----
        let header_h = sd(dpi, 58);
        let pad = sd(dpi, 22);
        let title = "os_tkmonitor";
        text(hdc, Rect::new(pad, sd(dpi, 10), pad + sd(dpi, 220), sd(dpi, 46)), title, C_TEXT, self.fonts.h2, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        let title_w = measure(hdc, title, self.fonts.h2);
        let pill = Rect::new(pad + title_w + sd(dpi, 10), sd(dpi, 19), pad + title_w + sd(dpi, 10) + sd(dpi, 38), sd(dpi, 37));
        round_fill(hdc, pill, sd(dpi, 9), C_CARD_HI);
        text(hdc, pill, "2.0", C_ACCENT, self.fonts.small, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        text(hdc, Rect::new(pill.right + sd(dpi, 12), sd(dpi, 10), pill.right + sd(dpi, 320), sd(dpi, 46)), "system monitor · rust", C_FAINT, self.fonts.body, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        let right_text = format!("{}  ·  up {}", self.sys.host, human_uptime(self.uptime));
        text(hdc, Rect::new(w - sd(dpi, 460) - pad, sd(dpi, 10), w - pad, sd(dpi, 46)), &right_text, C_DIM, self.fonts.body, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        hline(hdc, 0, w, header_h - 1, C_BORDER);

        // ---- tabs ----
        let tab_h = sd(dpi, 46);
        let mut x = pad;
        self.tab_rects.clear();
        for (i, name) in TABS.iter().enumerate() {
            let tw = measure(hdc, name, self.fonts.med) + sd(dpi, 34);
            let tr = Rect::new(x, header_h, x + tw, header_h + tab_h);
            self.tab_rects.push(tr);
            let active = i == self.tab;
            let color = if active { C_TEXT } else if self.hover == i as i32 { C_TEXT } else { C_DIM };
            text(hdc, tr, name, color, self.fonts.med, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            if active {
                let bar = Rect::new(tr.left + sd(dpi, 17), tr.bottom - sd(dpi, 4), tr.right - sd(dpi, 17), tr.bottom - sd(dpi, 1));
                round_fill(hdc, bar, sd(dpi, 2), C_ACCENT);
            }
            x += tw;
        }
        hline(hdc, 0, w, header_h + tab_h - 1, C_BORDER);

        // ---- content ----
        let area = Rect::new(pad, header_h + tab_h + sd(dpi, 16), w - pad, h - sd(dpi, 16));
        match self.tab {
            0 => self.draw_cpu(hdc, area),
            1 => self.draw_memory(hdc, area),
            2 => self.draw_disks(hdc, area),
            3 => self.draw_network(hdc, area),
            4 => self.draw_gpu(hdc, area),
            _ => self.draw_system(hdc, area),
        }
    }

    fn draw_cpu(&mut self, hdc: Hdc, area: Rect) {
        let dpi = self.dpi;
        let pad = sd(dpi, 14);
        let info = format!(
            "{}  ·  {} threads  ·  base {}",
            self.sys.cpu,
            self.sys.cores,
            ghz(self.cpu_max_mhz)
        );
        text(hdc, Rect::new(area.left, area.top, area.right, area.top + sd(dpi, 20)), &info, C_FAINT, self.fonts.body, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);

        let body_top = area.top + sd(dpi, 26);
        let chart_w = (area.w() as f32 * 0.64) as i32;
        let chart_h = ((area.h() as f32 * 0.44) as i32).clamp(sd(dpi, 150), sd(dpi, 340));
        let chart_r = Rect::new(area.left, body_top, area.left + chart_w, body_top + chart_h);
        chart(hdc, chart_r, &self.hist_cpu, 100.0, C_ACCENT, &self.fonts, dpi, "");

        // gauge
        let g = Rect::new(chart_r.right + sd(dpi, 14), body_top, area.right, body_top + chart_h);
        card(hdc, g, dpi);
        text(hdc, Rect::new(g.left, g.top + sd(dpi, 14), g.right, g.top + sd(dpi, 34)), "CPU LOAD", C_DIM, self.fonts.small, DT_CENTER | DT_SINGLELINE);
        text(hdc, Rect::new(g.left, g.top + sd(dpi, 32), g.right, g.top + sd(dpi, 84)), &format!("{:.0}%", self.cpu), load_color(self.cpu), self.fonts.huge, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        let bar_w = sd(dpi, 36);
        let bar = Rect::new(g.left + (g.w() - bar_w) / 2, g.top + sd(dpi, 92), g.left + (g.w() + bar_w) / 2, g.bottom - pad);
        if bar.h() > 10 {
            vprogress(hdc, bar, self.cpu / 100.0, load_color(self.cpu), sd(dpi, 6));
        }

        // per-core bars
        let cores_top = chart_r.bottom + sd(dpi, 14);
        let cores = Rect::new(area.left, cores_top, area.right, area.bottom);
        if self.cores.is_empty() {
            card(hdc, cores, dpi);
            text(hdc, cores, "Collecting core data...", C_DIM, self.fonts.body, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            return;
        }
        let n = self.cores.len() as i32;
        let gap = sd(dpi, 5);
        let cell_w = ((cores.w() - gap * (n - 1)) / n).max(sd(dpi, 18));
        let mut cx = cores.left;
        for i in 0..n as usize {
            let r = Rect::new(cx, cores.top, cx + cell_w, cores.bottom);
            card(hdc, r, dpi);
            let inner = r.inset(sd(dpi, 5));
            if inner.h() < sd(dpi, 40) {
                cx += cell_w + gap;
                continue;
            }
            let usage = self.cores[i];
            text(hdc, Rect::new(inner.left, inner.top, inner.right, inner.top + sd(dpi, 18)), &format!("{:.0}%", usage), C_TEXT, self.fonts.small, DT_CENTER | DT_SINGLELINE);
            let bar_top = inner.top + sd(dpi, 20);
            let bar_bottom = inner.bottom - sd(dpi, 24);
            if bar_bottom > bar_top {
                let bar = Rect::new(inner.left + sd(dpi, 4), bar_top, inner.right - sd(dpi, 4), bar_bottom);
                vprogress(hdc, bar, usage / 100.0, load_color(usage), sd(dpi, 4));
            }
            let freq = self.freqs.get(i).copied().unwrap_or(0);
            let label = if freq > 0 && cell_w >= sd(dpi, 44) {
                format!("{}", ghz(freq))
            } else if freq > 0 {
                format!("{:.1}G", freq as f32 / 1000.0)
            } else {
                format!("c{}", i)
            };
            text(hdc, Rect::new(inner.left, inner.bottom - sd(dpi, 20), inner.right, inner.bottom), &label, C_FAINT, self.fonts.small, DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            cx += cell_w + gap;
        }
    }

    fn draw_memory(&mut self, hdc: Hdc, area: Rect) {
        let dpi = self.dpi;
        let gap = sd(dpi, 14);
        let card_h = sd(dpi, 118);
        let card_w = (area.w() - gap * 2) / 3;
        let used_pct = self.mem_pct();
        let commit_used = self.mem.commit_total.saturating_sub(self.mem.commit_avail);

        let stats = [
            Stat {
                title: "PHYSICAL MEMORY",
                value: format!("{} / {}", human_bytes(self.mem.used), human_bytes(self.mem.total)),
                sub: format!("{:.0}% used", used_pct),
                frac: used_pct / 100.0,
                color: load_color(used_pct),
            },
            Stat {
                title: "COMMIT",
                value: format!("{} / {}", human_bytes(commit_used), human_bytes(self.mem.commit_total)),
                sub: format!("{:.0}% of commit limit", self.commit_pct()),
                frac: self.commit_pct() / 100.0,
                color: C_MAUVE,
            },
            Stat {
                title: "AVAILABLE",
                value: human_bytes(self.mem.avail),
                sub: "free physical memory".to_string(),
                frac: -1.0,
                color: C_GREEN,
            },
        ];
        for (i, stat) in stats.iter().enumerate() {
            let r = Rect::new(area.left + (card_w + gap) * i as i32, area.top, area.left + (card_w + gap) * i as i32 + card_w, area.top + card_h);
            stat_card(hdc, r, stat, &self.fonts, dpi);
        }

        let chart_r = Rect::new(area.left, area.top + card_h + gap, area.right, area.bottom);
        chart(hdc, chart_r, &self.hist_mem, 100.0, C_MAUVE, &self.fonts, dpi, "MEMORY USAGE HISTORY");
    }

    fn draw_disks(&mut self, hdc: Hdc, area: Rect) {
        let dpi = self.dpi;
        let pad = sd(dpi, 14);
        let gap = sd(dpi, 14);
        let card_h = sd(dpi, 104);
        let card_w = (area.w() - gap * 2) / 3;
        let total: u64 = self.disks.iter().map(|d| d.total).sum();
        let used: u64 = self.disks.iter().map(|d| d.used).sum();
        let used_pct = if total > 0 { used as f32 * 100.0 / total as f32 } else { 0.0 };
        let stats = [
            Stat {
                title: "READ",
                value: human_rate(self.disk_read),
                sub: "physical disk throughput".to_string(),
                frac: -1.0,
                color: C_TEAL,
            },
            Stat {
                title: "WRITE",
                value: human_rate(self.disk_write),
                sub: "physical disk throughput".to_string(),
                frac: -1.0,
                color: C_PEACH,
            },
            Stat {
                title: "STORAGE",
                value: format!("{} / {}", human_bytes(used), human_bytes(total)),
                sub: format!("{} volume(s)", self.disks.len()),
                frac: used_pct / 100.0,
                color: C_ACCENT,
            },
        ];
        for (i, stat) in stats.iter().enumerate() {
            let r = Rect::new(area.left + (card_w + gap) * i as i32, area.top, area.left + (card_w + gap) * i as i32 + card_w, area.top + card_h);
            stat_card(hdc, r, stat, &self.fonts, dpi);
        }

        let table = Rect::new(area.left, area.top + card_h + gap, area.right, area.bottom);
        card(hdc, table, dpi);

        // column edges
        let bar_w = sd(dpi, 170);
        let free_w = sd(dpi, 92);
        let used_w = sd(dpi, 92);
        let size_w = sd(dpi, 92);
        let fs_w = sd(dpi, 56);
        let letter_w = sd(dpi, 54);
        let right = table.right - pad;
        let x_bar = right - bar_w;
        let x_free = x_bar - free_w;
        let x_used = x_free - used_w;
        let x_size = x_used - size_w;
        let x_fs = x_size - fs_w;
        let x_label = table.left + letter_w + pad;

        let header_h = sd(dpi, 34);
        let hy = table.top + sd(dpi, 12);
        text(hdc, Rect::new(table.left + pad, hy, x_label, hy + header_h), "VOLUME", C_DIM, self.fonts.small, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        text(hdc, Rect::new(x_label, hy, x_fs, hy + header_h), "LABEL", C_DIM, self.fonts.small, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        text(hdc, Rect::new(x_fs, hy, x_size, hy + header_h), "FS", C_DIM, self.fonts.small, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        text(hdc, Rect::new(x_size, hy, x_used, hy + header_h), "SIZE", C_DIM, self.fonts.small, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
        text(hdc, Rect::new(x_used, hy, x_free, hy + header_h), "USED", C_DIM, self.fonts.small, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
        text(hdc, Rect::new(x_free, hy, x_bar, hy + header_h), "FREE", C_DIM, self.fonts.small, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
        text(hdc, Rect::new(x_bar, hy, right, hy + header_h), "USAGE", C_DIM, self.fonts.small, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
        hline(hdc, table.left + pad, right, hy + header_h, C_BORDER);

        let row_h = sd(dpi, 40);
        let mut y = hy + header_h + sd(dpi, 6);
        let first = y;
        for disk in &self.disks {
            if y + row_h > table.bottom - sd(dpi, 8) {
                break;
            }
            let row = Rect::new(table.left + pad, y, right, y + row_h);
            if (y - first) / row_h % 2 == 1 {
                round_fill(hdc, row, sd(dpi, 6), C_PANEL);
            }
            let cy = Rect::new(row.left, row.top, row.right, row.bottom);
            let frac = if disk.total > 0 { disk.used as f32 / disk.total as f32 } else { 0.0 };
            let label = format!("{}:", disk.letter);
            text(hdc, Rect::new(row.left, cy.top, row.left + letter_w, cy.bottom), &label, C_ACCENT, self.fonts.med, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            text(hdc, Rect::new(x_label, cy.top, x_fs - sd(dpi, 8), cy.bottom), &disk.label, C_TEXT, self.fonts.body, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            text(hdc, Rect::new(x_fs, cy.top, x_size - sd(dpi, 8), cy.bottom), &disk.fs, C_FAINT, self.fonts.small, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            text(hdc, Rect::new(x_size, cy.top, x_used - sd(dpi, 8), cy.bottom), &human_bytes(disk.total), C_DIM, self.fonts.body, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
            text(hdc, Rect::new(x_used, cy.top, x_free - sd(dpi, 8), cy.bottom), &human_bytes(disk.used), C_DIM, self.fonts.body, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
            text(hdc, Rect::new(x_free, cy.top, x_bar - sd(dpi, 12), cy.bottom), &human_bytes(disk.free), C_TEXT, self.fonts.body, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
            let bar = Rect::new(x_bar, cy.top + (cy.h() - sd(dpi, 8)) / 2, right, cy.top + (cy.h() + sd(dpi, 8)) / 2);
            hprogress(hdc, bar, frac, load_color(frac * 100.0), sd(dpi, 4));
            y += row_h;
        }
        if self.disks.is_empty() {
            text(hdc, Rect::new(table.left, table.top + header_h, table.right, table.bottom), "No local volumes found", C_DIM, self.fonts.body, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
    }

    fn draw_network(&mut self, hdc: Hdc, area: Rect) {
        let dpi = self.dpi;
        let gap = sd(dpi, 14);
        let card_h = sd(dpi, 104);
        let card_w = (area.w() - gap * 3) / 4;
        let stats = [
            Stat {
                title: "DOWNLOAD",
                value: human_rate(self.net_down),
                sub: "current throughput".to_string(),
                frac: -1.0,
                color: C_GREEN,
            },
            Stat {
                title: "UPLOAD",
                value: human_rate(self.net_up),
                sub: "current throughput".to_string(),
                frac: -1.0,
                color: C_ACCENT,
            },
            Stat {
                title: "RECEIVED",
                value: human_bytes(self.net_total_down),
                sub: "since launch".to_string(),
                frac: -1.0,
                color: C_TEAL,
            },
            Stat {
                title: "SENT",
                value: human_bytes(self.net_total_up),
                sub: "since launch".to_string(),
                frac: -1.0,
                color: C_MAUVE,
            },
        ];
        for (i, stat) in stats.iter().enumerate() {
            let r = Rect::new(area.left + (card_w + gap) * i as i32, area.top, area.left + (card_w + gap) * i as i32 + card_w, area.top + card_h);
            stat_card(hdc, r, stat, &self.fonts, dpi);
        }

        let peak = self.hist_net.iter().cloned().fold(0f32, f32::max);
        let chart_max = (peak * 1.25).max(1024.0);
        let list_h = (area.h() as f32 * 0.30) as i32;
        let chart_r = Rect::new(
            area.left,
            area.top + card_h + gap,
            area.right,
            (area.bottom - list_h - gap).max(area.top + card_h + gap + sd(dpi, 110)),
        );
        chart(hdc, chart_r, &self.hist_net, chart_max, C_GREEN, &self.fonts, dpi, "TOTAL TRAFFIC HISTORY");

        let list = Rect::new(area.left, chart_r.bottom + gap, area.right, area.bottom);
        card(hdc, list, dpi);
        let pad = sd(dpi, 14);
        let header_h = sd(dpi, 30);
        let right = list.right - pad;
        let down_x = right - sd(dpi, 300);
        let up_x = right - sd(dpi, 150);
        text(hdc, Rect::new(list.left + pad, list.top + sd(dpi, 10), down_x, list.top + sd(dpi, 10) + header_h), "ACTIVE INTERFACES", C_DIM, self.fonts.small, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        text(hdc, Rect::new(down_x, list.top + sd(dpi, 10), up_x, list.top + sd(dpi, 10) + header_h), "DOWN", C_DIM, self.fonts.small, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
        text(hdc, Rect::new(up_x, list.top + sd(dpi, 10), right, list.top + sd(dpi, 10) + header_h), "UP", C_DIM, self.fonts.small, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
        hline(hdc, list.left + pad, right, list.top + sd(dpi, 10) + header_h, C_BORDER);

        let row_h = sd(dpi, 30);
        let mut y = list.top + sd(dpi, 10) + header_h + sd(dpi, 4);
        for net in &self.nets {
            if y + row_h > list.bottom - sd(dpi, 6) {
                break;
            }
            text(hdc, Rect::new(list.left + pad, y, down_x - sd(dpi, 10), y + row_h), &net.name, C_TEXT, self.fonts.body, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            text(hdc, Rect::new(down_x, y, up_x - sd(dpi, 10), y + row_h), &human_rate(net.down), C_GREEN, self.fonts.body, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
            text(hdc, Rect::new(up_x, y, right, y + row_h), &human_rate(net.up), C_ACCENT, self.fonts.body, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
            y += row_h;
        }
        if self.nets.is_empty() {
            text(hdc, Rect::new(list.left, y, list.right, y + row_h), "No active network interfaces", C_DIM, self.fonts.body, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
    }

    fn draw_gpu(&mut self, hdc: Hdc, area: Rect) {
        let dpi = self.dpi;
        let gap = sd(dpi, 14);
        let top_h = sd(dpi, 132);
        let left_w = (area.w() as f32 * 0.64) as i32;
        let left = Rect::new(area.left, area.top, area.left + left_w, area.top + top_h);
        card(hdc, left, dpi);
        let pad = sd(dpi, 18);
        text(hdc, Rect::new(left.left + pad, left.top + pad - sd(dpi, 4), left.right - pad, left.top + pad + sd(dpi, 16)), "GRAPHICS ADAPTER", C_DIM, self.fonts.small, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
        text(hdc, Rect::new(left.left + pad, left.top + pad + sd(dpi, 14), left.right - pad, left.top + pad + sd(dpi, 50)), &self.sys.gpu, C_TEXT, self.fonts.h2, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
        let vram = if self.sys.vram > 0 { human_bytes(self.sys.vram) } else { "n/a".to_string() };
        let sub = format!("Dedicated VRAM: {}   ·   Runtime counters: {}", vram, if self.gpu_ok { "available" } else { "unavailable" });
        text(hdc, Rect::new(left.left + pad, left.bottom - pad - sd(dpi, 18), left.right - pad, left.bottom - pad), &sub, C_DIM, self.fonts.body, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);

        let gauge = Rect::new(left.right + gap, area.top, area.right, area.top + top_h);
        card(hdc, gauge, dpi);
        text(hdc, Rect::new(gauge.left, gauge.top + sd(dpi, 14), gauge.right, gauge.top + sd(dpi, 34)), "GPU LOAD", C_DIM, self.fonts.small, DT_CENTER | DT_SINGLELINE);
        text(hdc, Rect::new(gauge.left, gauge.top + sd(dpi, 40), gauge.right, gauge.top + sd(dpi, 92)), &format!("{:.0}%", self.gpu), load_color(self.gpu), self.fonts.huge, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        let pad = sd(dpi, 24);
        let bar = Rect::new(gauge.left + pad, gauge.bottom - sd(dpi, 26), gauge.right - pad, gauge.bottom - sd(dpi, 18));
        if bar.w() > 10 {
            hprogress(hdc, bar, self.gpu / 100.0, load_color(self.gpu), sd(dpi, 4));
        }

        let chart_r = Rect::new(area.left, area.top + top_h + gap, area.right, area.bottom);
        chart(hdc, chart_r, &self.hist_gpu, 100.0, C_PEACH, &self.fonts, dpi, "GPU UTILIZATION HISTORY");
        if !self.gpu_ok {
            text(hdc, Rect::new(chart_r.left, chart_r.top, chart_r.right, chart_r.bottom), "GPU performance counters are not exposed by this system", C_FAINT, self.fonts.body, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
    }

    fn draw_system(&mut self, hdc: Hdc, area: Rect) {
        let dpi = self.dpi;
        let gap = sd(dpi, 12);
        let vram = if self.sys.vram > 0 { human_bytes(self.sys.vram) } else { "n/a".to_string() };
        let entries = [
            ("OPERATING SYSTEM", self.sys.os.clone()),
            ("COMPUTER NAME", self.sys.host.clone()),
            ("USER", self.sys.user.clone()),
            ("PROCESSOR", self.sys.cpu.clone()),
            ("THREADS", format!("{} logical processors", self.sys.cores)),
            ("BASE CLOCK", if self.sys.max_mhz > 0 { ghz(self.sys.max_mhz) } else { "n/a".to_string() }),
            ("PHYSICAL MEMORY", human_bytes(self.sys.ram_total)),
            ("GRAPHICS", self.sys.gpu.clone()),
            ("VIDEO MEMORY", vram),
            ("DISPLAY", format!("{} x {}", self.sys.screen_w, self.sys.screen_h)),
            ("UPTIME", human_uptime(self.uptime)),
            ("THIS MONITOR", human_bytes(self.app_mem)),
        ];
        let col_w = (area.w() - gap) / 2;
        let rows = 6;
        let row_h = (area.h() - gap * (rows as i32 - 1)) / rows;
        for (i, (label, value)) in entries.iter().enumerate() {
            let col = (i / rows as usize) as i32;
            let row = (i % rows as usize) as i32;
            let r = Rect::new(
                area.left + (col_w + gap) * col,
                area.top + (row_h + gap) * row,
                area.left + (col_w + gap) * col + col_w,
                area.top + (row_h + gap) * row + row_h,
            );
            card(hdc, r, dpi);
            let pad = sd(dpi, 14);
            text(hdc, Rect::new(r.left + pad, r.top + pad - sd(dpi, 2), r.right - pad, r.top + pad + sd(dpi, 14)), label, C_FAINT, self.fonts.small, DT_LEFT | DT_SINGLELINE);
            text(hdc, Rect::new(r.left + pad, r.top + pad + sd(dpi, 13), r.right - pad, r.bottom - pad), value, C_TEXT, self.fonts.med, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
    }
}

// ---------------------------------------------------------------------------
// Window procedure + entry point
// ---------------------------------------------------------------------------

static mut APP: *mut App = std::ptr::null_mut();

#[link(name = "user32")]
extern "system" {
    fn MoveWindow(hwnd: Hwnd, x: i32, y: i32, w: i32, h: i32, repaint: Bool) -> Bool;
}

fn rect_from_lparam(l: Lparam) -> Point {
    let x = (l & 0xFFFF) as u16 as i16 as i32;
    let y = ((l >> 16) & 0xFFFF) as u16 as i16 as i32;
    Point { x, y }
}

extern "system" fn wndproc(hwnd: Hwnd, msg: Uint, w: Wparam, l: Lparam) -> Lresult {
    unsafe {
        match msg {
            WM_ERASEBKGND => 1,
            WM_SIZE => {
                if let Some(app) = APP.as_mut() {
                    let width = (l & 0xFFFF) as u16 as i32;
                    let height = ((l >> 16) & 0xFFFF) as u16 as i32;
                    app.ensure_buffer(width, height);
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                0
            }
            WM_PAINT => {
                let mut ps = std::mem::zeroed::<PaintStruct>();
                let hdc = BeginPaint(hwnd, &mut ps);
                if let Some(app) = APP.as_mut() {
                    let mut client = Rect::default();
                    GetClientRect(hwnd, &mut client);
                    app.ensure_buffer(client.w(), client.h());
                    if app.dc != 0 {
                        app.render(app.dc);
                        BitBlt(hdc, 0, 0, client.w(), client.h(), app.dc, 0, 0, SRCCOPY);
                    } else {
                        fill(hdc, client, C_BG);
                    }
                }
                EndPaint(hwnd, &ps);
                0
            }
            WM_TIMER => {
                if let Some(app) = APP.as_mut() {
                    app.sample();
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                0
            }
            WM_MOUSEMOVE => {
                if let Some(app) = APP.as_mut() {
                    let p = rect_from_lparam(l);
                    let mut hover = -1;
                    for (i, tab) in app.tab_rects.iter().enumerate() {
                        if p.x >= tab.left && p.x < tab.right && p.y >= tab.top && p.y < tab.bottom {
                            hover = i as i32;
                            break;
                        }
                    }
                    if hover != app.hover {
                        app.hover = hover;
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                }
                0
            }
            WM_LBUTTONDOWN => {
                if let Some(app) = APP.as_mut() {
                    let p = rect_from_lparam(l);
                    for (i, tab) in app.tab_rects.iter().enumerate() {
                        if p.x >= tab.left && p.x < tab.right && p.y >= tab.top && p.y < tab.bottom {
                            app.tab = i;
                            InvalidateRect(hwnd, std::ptr::null(), 0);
                            break;
                        }
                    }
                }
                0
            }
            WM_KEYDOWN => {
                if let Some(app) = APP.as_mut() {
                    let mut changed = false;
                    match w as i32 {
                        0x25 => {
                            if app.tab > 0 {
                                app.tab -= 1;
                                changed = true;
                            }
                        }
                        0x27 => {
                            if app.tab + 1 < TABS.len() {
                                app.tab += 1;
                                changed = true;
                            }
                        }
                        0x31..=0x36 => {
                            app.tab = w as usize - 0x31;
                            changed = true;
                        }
                        0x1B => {
                            DestroyWindow(hwnd);
                        }
                        _ => {}
                    }
                    if changed {
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                }
                0
            }
            WM_DPICHANGED => {
                if let Some(app) = APP.as_mut() {
                    let dpi = GetDpiForWindow(hwnd) as i32;
                    app.dpi = if dpi == 0 { 96 } else { dpi };
                    app.fonts = Fonts::new(app.dpi);
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                DefWindowProcW(hwnd, msg, w, l)
            }
            WM_GETMINMAXINFO => {
                let info = &mut *(l as *mut MinMaxInfo);
                let dpi = APP.as_ref().map(|a| a.dpi).unwrap_or(96);
                info.min_track.x = sd(dpi, 980);
                info.min_track.y = sd(dpi, 600);
                0
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}

fn main() {
    unsafe {
        load_dynamic();
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
            SetProcessDPIAware();
        }

        let instance = GetModuleHandleW(std::ptr::null());
        let class_name = wide("OsTkMonitorWindow");
        let window_title = wide("os_tkmonitor 2.0");
        let cursor = LoadCursorW(0, 32512 as *const u16);
        let class = WndClassW {
            style: 0,
            lpfn_wnd_proc: Some(wndproc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: instance,
            h_icon: 0,
            h_cursor: cursor,
            hbr_background: 0,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
        };
        if RegisterClassW(&class) == 0 {
            let text = wide("Failed to register the window class.");
            let caption = wide("os_tkmonitor");
            MessageBoxW(0, text.as_ptr(), caption.as_ptr(), 0x10);
            return;
        }

        let screen_w = GetSystemMetrics(0);
        let screen_h = GetSystemMetrics(1);
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            window_title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1160,
            760,
            0,
            0,
            instance,
            std::ptr::null_mut(),
        );
        if hwnd == 0 {
            let text = wide("Failed to create the window.");
            let caption = wide("os_tkmonitor");
            MessageBoxW(0, text.as_ptr(), caption.as_ptr(), 0x10);
            return;
        }

        let mut app = Box::new(App::new(hwnd));
        app.prime();
        std::thread::sleep(std::time::Duration::from_millis(250));
        app.sample();

        let dpi = app.dpi;
        let win_w = sd(dpi, 1160);
        let win_h = sd(dpi, 760);
        MoveWindow(hwnd, (screen_w - win_w) / 2, (screen_h - win_h) / 2, win_w, win_h, 0);

        APP = Box::into_raw(app);
        SetTimer(hwnd, 1, 1000, std::ptr::null_mut());
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        SetForegroundWindow(hwnd);

        let mut msg = std::mem::zeroed::<Msg>();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !APP.is_null() {
            let app = Box::from_raw(APP);
            if app.bmp != 0 {
                DeleteObject(app.bmp);
            }
            if app.dc != 0 {
                DeleteDC(app.dc);
            }
            if app.pdh.query != 0 {
                PdhCloseQuery(app.pdh.query);
            }
            APP = std::ptr::null_mut();
        }
    }
}

