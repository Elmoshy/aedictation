use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;

const PREFIX: &str = "dpapi:";

pub fn is_protected(value: &str) -> bool {
    value.starts_with(PREFIX)
}

pub fn needs_protection(value: &str) -> bool {
    !value.trim().is_empty() && !is_protected(value)
}

#[cfg(windows)]
pub fn protect(plain: &str) -> String {
    use std::ptr;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    if plain.trim().is_empty() {
        return String::new();
    }
    if is_protected(plain) {
        return plain.to_string();
    }

    let bytes = plain.as_bytes();
    let mut input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    let descr: Vec<u16> = "AEDictation API key\0".encode_utf16().collect();

    unsafe {
        let ok = CryptProtectData(
            &mut input,
            descr.as_ptr(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        );
        if ok == 0 {
            crate::logger::write("key protect failed via DPAPI");
            return plain.to_string();
        }
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let encoded = format!("{PREFIX}{}", BASE64.encode(slice));
        LocalFree(output.pbData as _);
        encoded
    }
}

#[cfg(windows)]
pub fn unprotect(stored: &str) -> (String, bool) {
    use std::ptr;
    use windows_sys::Win32::Foundation::{GetLastError, LocalFree};
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    if stored.trim().is_empty() {
        return (String::new(), false);
    }
    if !is_protected(stored) {
        return (stored.trim().to_string(), false);
    }

    let b64 = &stored[PREFIX.len()..];
    let enc = match BASE64.decode(b64) {
        Ok(b) if !b.is_empty() => b,
        Ok(_) => return (String::new(), false),
        Err(e) => {
            crate::logger::write(&format!("key unprotect base64 failed: {e}"));
            return (String::new(), true);
        }
    };

    let mut input = CRYPT_INTEGER_BLOB {
        cbData: enc.len() as u32,
        pbData: enc.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };

    unsafe {
        let ok = CryptUnprotectData(
            &mut input,
            ptr::null_mut(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        );
        if ok == 0 {
            let err = GetLastError();
            crate::logger::write(&format!("key unprotect failed: Windows error {err}"));
            return (String::new(), true);
        }
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let decoded = String::from_utf8(slice.to_vec());
        LocalFree(output.pbData as _);
        match decoded {
            Ok(s) => (s, false),
            Err(e) => {
                crate::logger::write(&format!("key unprotect utf8 failed: {e}"));
                (String::new(), true)
            }
        }
    }
}

#[cfg(not(windows))]
pub fn protect(plain: &str) -> String {
    if plain.trim().is_empty() {
        String::new()
    } else if is_protected(plain) {
        plain.to_string()
    } else {
        plain.to_string()
    }
}

#[cfg(not(windows))]
pub fn unprotect(stored: &str) -> (String, bool) {
    if stored.trim().is_empty() {
        (String::new(), false)
    } else if is_protected(stored) {
        (String::new(), true)
    } else {
        (stored.trim().to_string(), false)
    }
}
