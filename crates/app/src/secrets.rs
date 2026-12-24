//! Zoho's client secret and refresh token. On Windows they are kept in Credential Manager under
//! "FinStruct4/<name>"; elsewhere they live in memory and are gone when the program closes.
//! They are never written to the database, a log or the audit trail. Version 3 keeps its own under "FinStruct/<name>":
//! its database key is only read, to bring in a copy of its data.

#[cfg(windows)]
mod store {
    use windows_sys::Win32::Security::Credentials::{CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC};
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    pub fn put(target: &str, secret: &str) -> Result<(), String> {
        let (mut t, mut user, mut blob) = (wide(target), wide("FinStruct"), secret.as_bytes().to_vec());
        // SAFETY: every pointer refers to a buffer that outlives the call, and the struct is zeroed first.
        let ok = unsafe {
            let mut c: CREDENTIALW = std::mem::zeroed();
            c.Type = CRED_TYPE_GENERIC;
            c.TargetName = t.as_mut_ptr();
            c.UserName = user.as_mut_ptr();
            c.CredentialBlobSize = blob.len() as u32;
            c.CredentialBlob = blob.as_mut_ptr();
            c.Persist = CRED_PERSIST_LOCAL_MACHINE;
            CredWriteW(&c, 0)
        };
        if ok != 0 {
            Ok(())
        } else {
            Err("Windows Credential Manager refused to store the secret".into())
        }
    }
    pub fn get(target: &str) -> Option<String> {
        let t = wide(target);
        let mut p: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: CredReadW allocates *p on success; the blob is copied out before CredFree releases it.
        unsafe {
            if CredReadW(t.as_ptr(), CRED_TYPE_GENERIC, 0, &mut p) == 0 || p.is_null() {
                return None;
            }
            let c = &*p;
            let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec();
            CredFree(p as *const core::ffi::c_void);
            String::from_utf8(bytes).ok()
        }
    }
    pub fn delete(target: &str) {
        let t = wide(target);
        // SAFETY: plain call with a NUL-terminated wide string.
        unsafe {
            CredDeleteW(t.as_ptr(), CRED_TYPE_GENERIC, 0);
        }
    }
}

#[cfg(not(windows))]
mod store {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static STORE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    pub fn put(target: &str, secret: &str) -> Result<(), String> {
        STORE.lock().unwrap().get_or_insert_default().insert(target.into(), secret.into());
        Ok(())
    }
    pub fn get(target: &str) -> Option<String> {
        STORE.lock().unwrap().as_ref()?.get(target).cloned()
    }
    pub fn delete(target: &str) {
        STORE.lock().unwrap().get_or_insert_default().remove(target);
    }
}

pub fn put(name: &str, secret: &str) -> Result<(), String> {
    store::put(&format!("FinStruct4/{name}"), secret.trim())
}
/// The database key of version 3, which is never written or deleted here.
pub fn old_key() -> Option<String> {
    store::get("FinStruct/database_key")
}
pub fn get(name: &str) -> Option<String> {
    store::get(&format!("FinStruct4/{name}"))
}
pub fn delete(name: &str) {
    store::delete(&format!("FinStruct4/{name}"));
}

// Not on Windows, where it would write to the Credential Manager of whoever runs the tests.
#[cfg(all(test, not(windows)))]
mod tests {
    #[test]
    fn the_key_of_version_3_is_only_read() {
        super::store::put("FinStruct/database_key", "version 3").unwrap();
        super::put("database_key", "version 4").unwrap();
        assert_eq!((super::get("database_key").as_deref(), super::old_key().as_deref()), (Some("version 4"), Some("version 3")));
        super::delete("database_key");
        assert_eq!((super::get("database_key"), super::old_key().as_deref()), (None, Some("version 3")));
    }
}
