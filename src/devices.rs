//! Real device enumeration through SetupAPI + CfgMgr32 (no PowerShell, no WMI).

use std::ptr;
use winapi::shared::minwindef::{DWORD, HKEY};
use winapi::um::cfgmgr32::{
    CM_Get_DevNode_Status, CM_Locate_DevNodeW, CM_LOCATE_DEVNODE_NORMAL, CR_SUCCESS, DEVINST,
};
use winapi::um::handleapi::INVALID_HANDLE_VALUE;
use winapi::um::setupapi::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceInstanceIdW, SetupDiGetDeviceRegistryPropertyW, SetupDiOpenDevRegKey,
    DICS_FLAG_GLOBAL, DIGCF_ALLCLASSES, DIGCF_PRESENT, DIREG_DRV, HDEVINFO, SP_DEVINFO_DATA,
    SPDRP_DEVICEDESC, SPDRP_FRIENDLYNAME, SPDRP_MFG,
};
use winapi::um::winnt::{KEY_READ, REG_BINARY, REG_SZ};
use winapi::um::winreg::{RegCloseKey, RegQueryValueExW};

use crate::util;

/// DN_HAS_PROBLEM from cfg.h
const DN_HAS_PROBLEM: u32 = 0x0000_0400;

#[derive(Clone)]
pub struct Device {
    pub name: String,
    pub vendor: String,
    pub version: String,
    pub date: String,
    pub problem: Option<u32>,
}

impl Device {
    pub fn ok(&self) -> bool {
        self.problem.is_none()
    }
    pub fn status_text(&self) -> String {
        util::status_text(self.problem)
    }
    pub fn reason(&self) -> &'static str {
        match self.problem {
            Some(code) => util::problem_reason(code),
            None => "الدرايفر شغال / Driver is working",
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Read all present devices. Never panics; a failed call just yields fewer rows.
pub fn enumerate() -> Vec<Device> {
    let mut out: Vec<Device> = Vec::new();
    unsafe {
        let set: HDEVINFO = SetupDiGetClassDevsW(
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_ALLCLASSES,
        );
        if set.is_null() || set == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut index: DWORD = 0;
        loop {
            let mut info: SP_DEVINFO_DATA = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as DWORD;
            if SetupDiEnumDeviceInfo(set, index, &mut info) == 0 {
                break;
            }
            index += 1;

            let mut name = prop_string(set, &mut info, SPDRP_FRIENDLYNAME);
            if name.is_empty() {
                name = prop_string(set, &mut info, SPDRP_DEVICEDESC);
            }
            if name.is_empty() {
                continue;
            }
            let vendor = prop_string(set, &mut info, SPDRP_MFG);
            let (version, date) = driver_info(set, &mut info);
            let problem = problem_code(set, &mut info);

            out.push(Device {
                name,
                vendor,
                version,
                date,
                problem,
            });
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    out.sort_by(|a, b| {
        b.problem
            .is_some()
            .cmp(&a.problem.is_some())
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

unsafe fn prop_string(set: HDEVINFO, info: &mut SP_DEVINFO_DATA, prop: DWORD) -> String {
    // First call only asks for the required size in bytes.
    let mut needed: DWORD = 0;
    SetupDiGetDeviceRegistryPropertyW(
        set,
        info,
        prop,
        ptr::null_mut(),
        ptr::null_mut(),
        0,
        &mut needed,
    );
    if needed == 0 {
        return String::new();
    }
    // A u16 buffer keeps the string 2-byte aligned; the API writes bytes.
    let words = (needed as usize + 1) / 2;
    let mut buf: Vec<u16> = vec![0u16; words];
    let cap_bytes = (words * 2) as DWORD;
    let mut written: DWORD = 0;
    if SetupDiGetDeviceRegistryPropertyW(
        set,
        info,
        prop,
        ptr::null_mut(),
        buf.as_mut_ptr() as *mut u8,
        cap_bytes,
        &mut written,
    ) == 0
    {
        return String::new();
    }
    // Only trust what the API says it wrote, and never index past the buffer.
    let used = (((written as usize) + 1) / 2).min(buf.len());
    if used == 0 {
        return String::new();
    }
    from_wide(&buf[..used])
}

unsafe fn driver_info(set: HDEVINFO, info: &mut SP_DEVINFO_DATA) -> (String, String) {
    let mut version = String::new();
    let mut date = String::new();
    // DIREG_DRV = the driver (class) key, where DriverVersion / DriverDateData live.
    let key: HKEY = SetupDiOpenDevRegKey(set, info, DICS_FLAG_GLOBAL, 0, DIREG_DRV, KEY_READ);
    if key.is_null() || key as isize == -1 {
        return (version, date);
    }
    if let Some((ty, data)) = reg_query(key, "DriverVersion") {
        if ty == REG_SZ {
            version = from_wide(&bytes_to_words(&data));
        }
    }
    if let Some((ty, data)) = reg_query(key, "DriverDateData") {
        if ty == REG_BINARY && data.len() >= 8 {
            let ft = u64::from_le_bytes([
                data[0], data[1], data[2], data[3], data[4], data[5], data[6], data[7],
            ]);
            date = util::filetime_to_date(ft);
        }
    }
    if date.is_empty() {
        if let Some((ty, data)) = reg_query(key, "DriverDate") {
            if ty == REG_SZ {
                date = util::normalize_date(&from_wide(&bytes_to_words(&data)));
            }
        }
    }
    RegCloseKey(key);
    (version, date)
}

fn bytes_to_words(bytes: &[u8]) -> Vec<u16> {
    let mut w: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    w.push(0);
    w
}

unsafe fn reg_query(key: HKEY, name: &str) -> Option<(DWORD, Vec<u8>)> {
    let wname = wide(name);
    let mut ty: DWORD = 0;
    let mut size: DWORD = 0;
    let rc = RegQueryValueExW(
        key,
        wname.as_ptr(),
        ptr::null_mut(),
        &mut ty,
        ptr::null_mut(),
        &mut size,
    );
    if rc != 0 || size == 0 {
        return None;
    }
    let mut buf: Vec<u8> = vec![0; size as usize + 4];
    let rc = RegQueryValueExW(
        key,
        wname.as_ptr(),
        ptr::null_mut(),
        &mut ty,
        buf.as_mut_ptr(),
        &mut size,
    );
    if rc != 0 {
        return None;
    }
    buf.truncate(size as usize);
    Some((ty, buf))
}

unsafe fn problem_code(set: HDEVINFO, info: &mut SP_DEVINFO_DATA) -> Option<u32> {
    let mut id: Vec<u16> = vec![0; 512];
    if SetupDiGetDeviceInstanceIdW(set, info, id.as_mut_ptr(), id.len() as DWORD, ptr::null_mut()) == 0
    {
        return None;
    }
    let mut devinst: DEVINST = 0;
    if CM_Locate_DevNodeW(&mut devinst, id.as_mut_ptr(), CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS {
        return None;
    }
    let mut status: u32 = 0;
    let mut problem: u32 = 0;
    if CM_Get_DevNode_Status(&mut status, &mut problem, devinst, 0) != CR_SUCCESS {
        return None;
    }
    if status & DN_HAS_PROBLEM != 0 {
        Some(problem)
    } else {
        None
    }
}
