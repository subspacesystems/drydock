// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! Windows publisher check with `WinVerifyTrust`. Behaviour: `docs/specs/m14-update-publisher-check.md`.

#![allow(unsafe_code)] // WinVerifyTrust and the trust helper calls; docs/adr/009-winhttp-unsafe.md

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Win32::Foundation::HWND;
use windows::Win32::Security::Cryptography::{CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW};
use windows::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
    WTD_CHOICE_FILE, WTD_REVOCATION_CHECK_CHAIN, WTD_REVOKE_WHOLECHAIN, WTD_STATEACTION_CLOSE,
    WTD_STATEACTION_VERIFY, WTD_UI_NONE, WTD_UICONTEXT_EXECUTE, WTHelperGetProvCertFromChain,
    WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
};
use windows::core::{GUID, PCWSTR};

use crate::signer_name_matches;

/// Checks that `path` has a valid Windows code signature issued to `signer`.
pub fn check_publisher(path: &Path, signer: &str) -> Result<(), String> {
    let wide_path: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut file_info = WINTRUST_FILE_INFO {
        cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(wide_path.as_ptr()),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_WHOLECHAIN,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 {
            pFile: &mut file_info,
        },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_REVOCATION_CHECK_CHAIN,
        dwUIContext: WTD_UICONTEXT_EXECUTE,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: `data` describes one file and points at `file_info`, which outlives the call; the
    // action GUID is a valid copy of the static one.
    let status = unsafe {
        WinVerifyTrust(
            HWND::default(),
            &mut action,
            &mut data as *mut WINTRUST_DATA as *mut c_void,
        )
    };
    // SAFETY: the raw pointer is to `data`, which lives until after the guard is dropped.
    let _state = StateGuard {
        data: &mut data,
        action,
    };
    if status != 0 {
        return Err(format!("WinVerifyTrust failed: 0x{:08X}", status as u32));
    }
    let name = signer_name(&data)?;
    if signer_name_matches(signer, &name) {
        Ok(())
    } else {
        Err(format!("certificate is issued to {name:?}, not {signer:?}"))
    }
}

/// Closes the verification state on every path, including early returns.
struct StateGuard {
    data: *mut WINTRUST_DATA,
    action: GUID,
}

impl Drop for StateGuard {
    fn drop(&mut self) {
        // SAFETY: `data` outlives the guard; closing with the same action GUID is what
        // WinVerifyTrust requires after a verify.
        unsafe {
            (*self.data).dwStateAction = WTD_STATEACTION_CLOSE;
            WinVerifyTrust(HWND::default(), &mut self.action, self.data as *mut c_void);
        }
    }
}

fn signer_name(data: &WINTRUST_DATA) -> Result<String, String> {
    // SAFETY: the state is open (the guard has not run); each pointer is checked for null before
    // it is used, and `CertGetNameStringW` writes at most the buffer length we give it.
    unsafe {
        let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
        if provider.is_null() {
            return Err("no signature provider data".into());
        }
        let signer = WTHelperGetProvSignerFromChain(provider, 0, false, 0);
        if signer.is_null() {
            return Err("no signer in the signature".into());
        }
        let cert = WTHelperGetProvCertFromChain(signer, 0);
        if cert.is_null() || (*cert).pCert.is_null() {
            return Err("no signer certificate".into());
        }
        let context = (*cert).pCert;
        let len = CertGetNameStringW(context, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None, None);
        if len <= 1 {
            return Err("the signer certificate has no name".into());
        }
        let mut buffer = vec![0u16; len as usize];
        let written = CertGetNameStringW(
            context,
            CERT_NAME_SIMPLE_DISPLAY_TYPE,
            0,
            None,
            Some(&mut buffer),
        );
        if written == 0 {
            return Err("cannot read the signer certificate name".into());
        }
        buffer.truncate(written as usize);
        while buffer.last() == Some(&0) {
            buffer.pop();
        }
        String::from_utf16(&buffer)
            .map_err(|_| "the signer certificate name is not valid UTF-16".into())
    }
}
