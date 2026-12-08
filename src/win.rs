//! Win32 calls: running processes, drives, console ownership.

use std::path::PathBuf;

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
use windows_sys::Win32::System::Console::GetConsoleProcessList;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};

// GetDriveTypeW return values
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;

/// Full paths of running processes with this exe name. Can come back empty
/// for the game even while it runs, because the anti-cheat blocks the query.
pub fn process_paths(exe: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    // SAFETY: handles are checked before use and closed afterwards, dwSize and
    // the buffer length are passed as the API expects.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return paths;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).unwrap_or(0);
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            let length = entry
                .szExeFile
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..length]);
            if name.eq_ignore_ascii_case(exe) {
                let process =
                    OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32ProcessID);
                if !process.is_null() {
                    let mut buffer = [0u16; 1024];
                    let mut size = u32::try_from(buffer.len()).unwrap_or(0);
                    if QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size) != 0 {
                        let written = usize::try_from(size).unwrap_or(0).min(buffer.len());
                        paths.push(PathBuf::from(String::from_utf16_lossy(&buffer[..written])));
                    }
                    CloseHandle(process);
                }
            }
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    paths
}

/// Roots of fixed and removable drives (`C:\`). Network drives are skipped,
/// an unreachable one takes long to time out.
pub fn drives() -> Vec<PathBuf> {
    // SAFETY: takes no arguments
    let present = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|letter| present & (1 << letter) != 0)
        .map(|letter| format!("{}:\\", char::from(b'A' + letter)))
        .filter(|root| {
            let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: `wide` is NUL-terminated
            let kind = unsafe { GetDriveTypeW(wide.as_ptr()) };
            kind == DRIVE_FIXED || kind == DRIVE_REMOVABLE
        })
        .map(PathBuf::from)
        .collect()
}

/// True when this process is the only one attached to the console, which is
/// the case after a double click in Explorer.
pub fn owns_console() -> bool {
    let mut ids = [0u32; 2];
    // SAFETY: the buffer holds the two ids we ask for
    let attached = unsafe { GetConsoleProcessList(ids.as_mut_ptr(), 2) };
    attached == 1
}
