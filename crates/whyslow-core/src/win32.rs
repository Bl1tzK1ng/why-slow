use std::collections::HashMap;
use std::ffi::OsStr;
use std::net::Ipv4Addr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_SUCCESS, FALSE, HANDLE, MAX_PATH,
};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetBestRoute, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY, MIB_IPFORWARDROW,
};
use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE,
};
use windows_sys::Win32::System::Console::{
    GetConsoleMode, GetConsoleProcessList, GetStdHandle, SetConsoleMode,
    ENABLE_VIRTUAL_TERMINAL_PROCESSING, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhGetFormattedCounterValue, PdhOpenQueryW, PDH_FMT_COUNTERVALUE, PDH_FMT_COUNTERVALUE_ITEM_W,
    PDH_FMT_DOUBLE, PDH_FMT_LARGE,
};
use windows_sys::Win32::System::Power::{
    GetSystemPowerStatus, PowerGetActiveScheme, SYSTEM_POWER_STATUS,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegEnumValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    KEY_READ,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
use windows_sys::Win32::UI::Shell::ShellExecuteW;

use crate::models::{Lang, PowerPlan};

const PDH_CSTATUS_VALID_DATA: u32 = 0x0000_0000;
const PDH_CSTATUS_NEW_DATA: u32 = 0x0000_0001;
const PDH_MORE_DATA_STATUS: u32 = 0x8000_07D2;
const MAX_SANE_VRAM_BYTES: i64 = 64 * 1024 * 1024 * 1024; // 64 GiB

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn enable_ansi_console() -> bool {
    unsafe {
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        if handle.is_null() || handle == (-1isize as HANDLE) {
            return false;
        }
        let mut mode: u32 = 0;
        if GetConsoleMode(handle, &mut mode) == 0 {
            return false;
        }
        SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
    }
}

/// Returns `true` when this process is the sole client attached to an interactive
/// console (i.e. launched by double-clicking the `.exe` in Windows Explorer rather
/// than from an existing CMD/PowerShell/Terminal session or a redirected pipe).
pub fn launched_in_own_console() -> bool {
    unsafe {
        let mut pids = [0u32; 2];
        let count = GetConsoleProcessList(pids.as_mut_ptr(), pids.len() as u32);
        if count != 1 {
            return false;
        }
        let stdin = GetStdHandle(STD_INPUT_HANDLE);
        if stdin.is_null() || stdin == (-1isize as HANDLE) {
            return false;
        }
        let mut mode: u32 = 0;
        GetConsoleMode(stdin, &mut mode) != 0
    }
}

pub fn detect_ui_language() -> Lang {
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    let primary_lang = lang_id & 0x03FF;
    if primary_lang == 0x07 {
        Lang::De
    } else {
        Lang::En
    }
}

pub struct PdhSampleValues {
    pub disk_active_pct: Option<f64>,
    pub disk_queue_length: Option<f64>,
    pub memory_pages_per_sec: Option<f64>,
    pub gpu_util_pct: Option<f32>,
    pub pid_vram_mb: HashMap<u32, u64>,
}

pub struct PdhSampler {
    query: isize,
    disk_time: isize,
    disk_queue: isize,
    mem_pages: isize,
    gpu_util: isize,
    gpu_vram: isize,
}

impl PdhSampler {
    pub fn open() -> Option<Self> {
        unsafe {
            let mut query: isize = 0;
            if PdhOpenQueryW(null(), 0, &mut query) != 0 || query == 0 {
                return None;
            }

            let add_counter = |path: &str| -> isize {
                let wide = to_wide(path);
                let mut counter: isize = 0;
                let rc = PdhAddEnglishCounterW(query, wide.as_ptr(), 0, &mut counter);
                if rc == 0 {
                    counter
                } else {
                    0
                }
            };

            let disk_time = add_counter(r"\PhysicalDisk(_Total)\% Disk Time");
            let disk_queue = add_counter(r"\PhysicalDisk(_Total)\Current Disk Queue Length");
            let mem_pages = add_counter(r"\Memory\Pages/sec");
            let gpu_util = add_counter(r"\GPU Engine(*)\Utilization Percentage");
            let gpu_vram = add_counter(r"\GPU Process Memory(*)\Dedicated Usage");

            Some(Self {
                query,
                disk_time,
                disk_queue,
                mem_pages,
                gpu_util,
                gpu_vram,
            })
        }
    }

    pub fn collect_first(&self) -> bool {
        unsafe { PdhCollectQueryData(self.query) == 0 }
    }

    pub fn collect_second(&self) -> PdhSampleValues {
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return PdhSampleValues {
                    disk_active_pct: None,
                    disk_queue_length: None,
                    memory_pages_per_sec: None,
                    gpu_util_pct: None,
                    pid_vram_mb: HashMap::new(),
                };
            }

            let read_scalar = |counter: isize| -> Option<f64> {
                if counter == 0 {
                    return None;
                }
                let mut val: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
                let rc = PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, null_mut(), &mut val);
                if rc == 0 && (val.CStatus == PDH_CSTATUS_VALID_DATA || val.CStatus == PDH_CSTATUS_NEW_DATA) {
                    let v = val.Anonymous.doubleValue;
                    if v.is_finite() && v >= 0.0 {
                        return Some(v);
                    }
                }
                None
            };

            let disk_active_pct = read_scalar(self.disk_time).map(|v| v.clamp(0.0, 100.0));
            let disk_queue_length = read_scalar(self.disk_queue);
            let memory_pages_per_sec = read_scalar(self.mem_pages);

            let gpu_util_pct = self.read_gpu_util_array();
            let pid_vram_mb = self.read_gpu_vram_array();

            PdhSampleValues {
                disk_active_pct,
                disk_queue_length,
                memory_pages_per_sec,
                gpu_util_pct,
                pid_vram_mb,
            }
        }
    }

    unsafe fn read_gpu_util_array(&self) -> Option<f32> {
        if self.gpu_util == 0 {
            return None;
        }
        let mut buf_size: u32 = 0;
        let mut item_count: u32 = 0;
        let rc = PdhGetFormattedCounterArrayW(
            self.gpu_util,
            PDH_FMT_DOUBLE,
            &mut buf_size,
            &mut item_count,
            null_mut(),
        );
        if rc != PDH_MORE_DATA_STATUS || buf_size == 0 {
            return None;
        }
        let mut buf = vec![0u8; buf_size as usize];
        let items_ptr = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(
            self.gpu_util,
            PDH_FMT_DOUBLE,
            &mut buf_size,
            &mut item_count,
            items_ptr,
        ) != 0
        {
            return None;
        }

        let items = std::slice::from_raw_parts(items_ptr, item_count as usize);
        let mut engine_totals: HashMap<String, f64> = HashMap::new();
        for item in items {
            let st = item.FmtValue.CStatus;
            if st != PDH_CSTATUS_VALID_DATA && st != PDH_CSTATUS_NEW_DATA {
                continue;
            }
            let val = item.FmtValue.Anonymous.doubleValue;
            if !val.is_finite() || val <= 0.0 || val > 100.0 {
                continue;
            }
            let name = wide_ptr_to_string(item.szName);
            // Group by engine type (e.g. engtype_3D, engtype_Copy, engtype_VideoDecode) so peak engine represents overall load.
            let engine = name
                .split("engtype_")
                .nth(1)
                .unwrap_or("3D")
                .to_string();
            *engine_totals.entry(engine).or_insert(0.0) += val;
        }
        engine_totals
            .into_values()
            .fold(None, |acc: Option<f64>, v| Some(acc.map_or(v, |a| a.max(v))))
            .map(|v| v.clamp(0.0, 100.0) as f32)
    }

    unsafe fn read_gpu_vram_array(&self) -> HashMap<u32, u64> {
        let mut per_pid_bytes: HashMap<u32, i64> = HashMap::new();
        if self.gpu_vram == 0 {
            return HashMap::new();
        }
        let mut buf_size: u32 = 0;
        let mut item_count: u32 = 0;
        let rc = PdhGetFormattedCounterArrayW(
            self.gpu_vram,
            PDH_FMT_LARGE,
            &mut buf_size,
            &mut item_count,
            null_mut(),
        );
        if rc != PDH_MORE_DATA_STATUS || buf_size == 0 {
            return HashMap::new();
        }
        let mut buf = vec![0u8; buf_size as usize];
        let items_ptr = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(
            self.gpu_vram,
            PDH_FMT_LARGE,
            &mut buf_size,
            &mut item_count,
            items_ptr,
        ) != 0
        {
            return HashMap::new();
        }

        let items = std::slice::from_raw_parts(items_ptr, item_count as usize);
        for item in items {
            let st = item.FmtValue.CStatus;
            if st != PDH_CSTATUS_VALID_DATA && st != PDH_CSTATUS_NEW_DATA {
                continue;
            }
            let val = item.FmtValue.Anonymous.largeValue;
            if val <= 0 || val > MAX_SANE_VRAM_BYTES {
                continue;
            }
            let name = wide_ptr_to_string(item.szName);
            if let Some(pid) = parse_pid_from_gpu_instance(&name) {
                let entry = per_pid_bytes.entry(pid).or_insert(0);
                // Keep max across physical adapters or sum if distinct; using max prevents double-counting virtual adapters
                if val > *entry {
                    *entry = val;
                }
            }
        }

        per_pid_bytes
            .into_iter()
            .filter_map(|(pid, bytes)| {
                let mb = (bytes as u64) / (1024 * 1024);
                if mb > 0 {
                    Some((pid, mb))
                } else {
                    None
                }
            })
            .collect()
    }
}

impl Drop for PdhSampler {
    fn drop(&mut self) {
        if self.query != 0 {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}

fn parse_pid_from_gpu_instance(name: &str) -> Option<u32> {
    let rest = name.strip_prefix("pid_")?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u32>().ok()
}

unsafe fn wide_ptr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
        if len > 1024 {
            break;
        }
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

pub fn get_default_gateway() -> Option<String> {
    unsafe {
        let mut row: MIB_IPFORWARDROW = std::mem::zeroed();
        let dest = u32::from_ne_bytes(Ipv4Addr::new(1, 1, 1, 1).octets());
        if GetBestRoute(dest, 0, &mut row) == 0 && row.dwForwardNextHop != 0 {
            let ip = Ipv4Addr::from(row.dwForwardNextHop.to_ne_bytes());
            if !ip.is_unspecified() {
                return Some(ip.to_string());
            }
        }
        None
    }
}

pub struct IcmpSession {
    handle: HANDLE,
}

impl IcmpSession {
    pub fn open() -> Option<Self> {
        unsafe {
            let handle = IcmpCreateFile();
            if handle.is_null() || handle == (-1isize as HANDLE) {
                None
            } else {
                Some(Self { handle })
            }
        }
    }

    pub fn ping(&self, ipv4: &str, timeout_ms: u32) -> Result<u32, u32> {
        let addr: Ipv4Addr = ipv4.parse().map_err(|_| 87u32)?;
        let dest = u32::from_ne_bytes(addr.octets());
        unsafe {
            let payload = b"whyslow-icmp-probe-00001";
            let mut reply_buf = [0u8; std::mem::size_of::<ICMP_ECHO_REPLY>() + 256];
            let count = IcmpSendEcho(
                self.handle,
                dest,
                payload.as_ptr() as *const _,
                payload.len() as u16,
                null(),
                reply_buf.as_mut_ptr() as *mut _,
                reply_buf.len() as u32,
                timeout_ms,
            );
            if count > 0 {
                let reply = &*(reply_buf.as_ptr() as *const ICMP_ECHO_REPLY);
                if reply.Status == 0 {
                    Ok(reply.RoundTripTime)
                } else {
                    Err(reply.Status)
                }
            } else {
                let err = GetLastError();
                if err != 0 {
                    Err(err)
                } else {
                    let reply = &*(reply_buf.as_ptr() as *const ICMP_ECHO_REPLY);
                    Err(if reply.Status != 0 { reply.Status } else { 11010 })
                }
            }
        }
    }
}

impl Drop for IcmpSession {
    fn drop(&mut self) {
        if !self.handle.is_null() && self.handle != (-1isize as HANDLE) {
            unsafe {
                IcmpCloseHandle(self.handle);
            }
        }
    }
}

pub fn icmp_ping(ipv4: &str, timeout_ms: u32) -> Option<u32> {
    let session = IcmpSession::open()?;
    session.ping(ipv4, timeout_ms).ok()
}

pub fn get_power_plan() -> PowerPlan {
    unsafe {
        let mut pguid = null_mut();
        if PowerGetActiveScheme(null_mut(), &mut pguid) != 0 || pguid.is_null() {
            return PowerPlan::Balanced;
        }
        let g = *pguid;
        LocalFree(pguid as *mut _);
        let guid_str = format!(
            "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            g.data1,
            g.data2,
            g.data3,
            g.data4[0],
            g.data4[1],
            g.data4[2],
            g.data4[3],
            g.data4[4],
            g.data4[5],
            g.data4[6],
            g.data4[7]
        );
        match guid_str.as_str() {
            "381b4222-f694-41f0-9685-ff5bb260df2e" => PowerPlan::Balanced,
            "a1841308-3541-4fab-bc81-f71556f20b4a" => PowerPlan::PowerSaver,
            "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c" => PowerPlan::HighPerformance,
            "e9a42b02-d5df-448d-aa00-03f14749eb61" => PowerPlan::UltimatePerformance,
            _ => PowerPlan::Custom(guid_str),
        }
    }
}

pub fn get_power_status() -> (bool, Option<u8>, bool) {
    unsafe {
        let mut sps: SYSTEM_POWER_STATUS = std::mem::zeroed();
        if GetSystemPowerStatus(&mut sps) == 0 {
            return (false, None, false);
        }
        // BatteryFlag 128 = no system battery; ACLineStatus 0 = offline (battery), 1 = AC
        let has_battery = (sps.BatteryFlag & 128) == 0 && sps.BatteryLifePercent <= 100;
        let on_battery = has_battery && sps.ACLineStatus == 0;
        let pct = if has_battery {
            Some(sps.BatteryLifePercent)
        } else {
            None
        };
        let battery_saver = sps.SystemStatusFlag != 0;
        (on_battery, pct, battery_saver)
    }
}

pub fn get_uptime_secs() -> u64 {
    unsafe { GetTickCount64() / 1000 }
}

pub fn count_startup_entries() -> usize {
    let mut total = 0usize;
    total += count_registry_run_values(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Run",
    );
    total += count_registry_run_values(
        HKEY_LOCAL_MACHINE,
        r"Software\Microsoft\Windows\CurrentVersion\Run",
    );
    total += count_registry_run_values(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
    );

    if let Some(appdata) = std::env::var_os("APPDATA") {
        let user_startup = PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup");
        total += count_dir_files(&user_startup);
    }
    if let Some(progdata) = std::env::var_os("PROGRAMDATA") {
        let common_startup = PathBuf::from(progdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup");
        total += count_dir_files(&common_startup);
    }

    total
}

fn count_dir_files(dir: &PathBuf) -> usize {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| {
                    let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                    name != "desktop.ini"
                })
                .count()
        })
        .unwrap_or(0)
}

fn count_registry_run_values(root: HKEY, subkey: &str) -> usize {
    unsafe {
        let wide_sub = to_wide(subkey);
        let mut hkey: HKEY = null_mut();
        if RegOpenKeyExW(root, wide_sub.as_ptr(), 0, KEY_READ, &mut hkey) != ERROR_SUCCESS {
            return 0;
        }
        let mut count = 0usize;
        let mut idx = 0u32;
        loop {
            let mut name_buf = [0u16; MAX_PATH as usize];
            let mut name_len = name_buf.len() as u32;
            let rc = RegEnumValueW(
                hkey,
                idx,
                name_buf.as_mut_ptr(),
                &mut name_len,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            if rc != ERROR_SUCCESS {
                break;
            }
            count += 1;
            idx += 1;
            if idx > 200 {
                break;
            }
        }
        RegCloseKey(hkey);
        count
    }
}

pub fn set_clipboard_text(text: &str) -> Result<(), String> {
    let wide = to_wide(text);
    let byte_len = wide.len() * std::mem::size_of::<u16>();
    unsafe {
        if OpenClipboard(null_mut()) == FALSE {
            return Err("Could not open Windows clipboard".to_string());
        }
        EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
        if hmem.is_null() {
            CloseClipboard();
            return Err("GlobalAlloc failed".to_string());
        }
        let locked = GlobalLock(hmem) as *mut u16;
        if locked.is_null() {
            CloseClipboard();
            return Err("GlobalLock failed".to_string());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), locked, wide.len());
        GlobalUnlock(hmem);
        if SetClipboardData(CF_UNICODETEXT as u32, hmem as HANDLE).is_null() {
            CloseClipboard();
            return Err("SetClipboardData failed".to_string());
        }
        CloseClipboard();
        Ok(())
    }
}

pub fn terminate_pid(pid: u32) -> Result<(), String> {
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, FALSE, pid);
        if handle.is_null() {
            return Err(format!("Could not open PID {pid} (may require elevation or already exited)"));
        }
        let ok = TerminateProcess(handle, 1) != FALSE;
        CloseHandle(handle);
        if ok {
            Ok(())
        } else {
            Err(format!("TerminateProcess failed for PID {pid}"))
        }
    }
}

pub fn open_url_or_uri(uri: &str) -> Result<(), String> {
    let op = to_wide("open");
    let target = to_wide(uri);
    unsafe {
        let rc = ShellExecuteW(null_mut(), op.as_ptr(), target.as_ptr(), null(), null(), 1);
        if (rc as isize) > 32 {
            Ok(())
        } else {
            Err(format!("ShellExecuteW failed ({})", rc as isize))
        }
    }
}

#[derive(Debug, Clone)]
pub enum HttpError {
    Status(u32),
    Transport(String),
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Status(code) => write!(f, "HTTP {code}"),
            Self::Transport(msg) => write!(f, "{msg}"),
        }
    }
}

struct WinHttpHandle(*mut core::ffi::c_void);

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

pub fn https_get(
    url: &str,
    user_agent: &str,
    extra_headers: Option<&str>,
    timeout_ms: i32,
    max_bytes: usize,
) -> Result<Vec<u8>, HttpError> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| HttpError::Transport("Only HTTPS URLs are allowed".to_string()))?;
    let (host_port, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) => (
            h,
            p.parse::<u16>()
                .map_err(|_| HttpError::Transport("Invalid port in URL".to_string()))?,
        ),
        None => (host_port, 443u16),
    };
    if host.is_empty() {
        return Err(HttpError::Transport("Empty host in URL".to_string()));
    }

    let ua_w = to_wide(user_agent);
    let host_w = to_wide(host);
    let verb_w = to_wide("GET");
    let path_w = to_wide(path);
    let hdr_w = extra_headers.map(to_wide);

    unsafe {
        let h_session = WinHttpOpen(
            ua_w.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        );
        if h_session.is_null() {
            return Err(HttpError::Transport(format!(
                "WinHttpOpen failed ({})",
                GetLastError()
            )));
        }
        let _session = WinHttpHandle(h_session);
        let _ = WinHttpSetTimeouts(h_session, timeout_ms, timeout_ms, timeout_ms, timeout_ms);

        let h_conn = WinHttpConnect(h_session, host_w.as_ptr(), port, 0);
        if h_conn.is_null() {
            return Err(HttpError::Transport(format!(
                "WinHttpConnect failed ({})",
                GetLastError()
            )));
        }
        let _conn = WinHttpHandle(h_conn);

        let h_req = WinHttpOpenRequest(
            h_conn,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        );
        if h_req.is_null() {
            return Err(HttpError::Transport(format!(
                "WinHttpOpenRequest failed ({})",
                GetLastError()
            )));
        }
        let _req = WinHttpHandle(h_req);

        let (hdr_ptr, hdr_len) = match &hdr_w {
            Some(w) if w.len() > 1 => (w.as_ptr(), (w.len() - 1) as u32),
            _ => (null(), 0u32),
        };
        if WinHttpSendRequest(h_req, hdr_ptr, hdr_len, null(), 0, 0, 0) == FALSE {
            return Err(HttpError::Transport(format!(
                "WinHttpSendRequest failed ({})",
                GetLastError()
            )));
        }
        if WinHttpReceiveResponse(h_req, null_mut()) == FALSE {
            return Err(HttpError::Transport(format!(
                "WinHttpReceiveResponse failed ({})",
                GetLastError()
            )));
        }

        let mut status_code: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            &mut status_code as *mut u32 as *mut _,
            &mut status_len,
            null_mut(),
        ) == FALSE
        {
            return Err(HttpError::Transport(format!(
                "WinHttpQueryHeaders failed ({})",
                GetLastError()
            )));
        }
        if status_code != 200 {
            return Err(HttpError::Status(status_code));
        }

        let mut body = Vec::new();
        let mut chunk = [0u8; 16384];
        loop {
            let mut read_bytes: u32 = 0;
            if WinHttpReadData(
                h_req,
                chunk.as_mut_ptr() as *mut _,
                chunk.len() as u32,
                &mut read_bytes,
            ) == FALSE
            {
                return Err(HttpError::Transport(format!(
                    "WinHttpReadData failed ({})",
                    GetLastError()
                )));
            }
            if read_bytes == 0 {
                break;
            }
            if body.len() + read_bytes as usize > max_bytes {
                return Err(HttpError::Transport("Response exceeded max size".to_string()));
            }
            body.extend_from_slice(&chunk[..read_bytes as usize]);
        }
        Ok(body)
    }
}
