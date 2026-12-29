use crate::{Certificate, Error, Result};
use std::ffi::c_void;
use windows::core::{Owned, HSTRING, PCWSTR, PSTR, PWSTR};
use windows::Win32::Foundation::{FILETIME, HWND, SYSTEMTIME};
use windows::Win32::Security::Cryptography::*;
use windows::Win32::System::SystemInformation::GetSystemTime;
use windows::Win32::System::Time::FileTimeToSystemTime;

const ENC: u32 = X509_ASN_ENCODING.0 | PKCS_7_ASN_ENCODING.0;
const SHA256: &std::ffi::CStr = c"2.16.840.1.101.3.4.2.1";

fn explain(e: windows::core::Error) -> Error {
    match e.code().0 as u32 {
        0x80070056 => Error::Password,
        // cancelled in a dialog, or by the card reader
        0x800704C7 | 0x8010006E | 0x80090036 => Error::Cancelled,
        0x8009000D | 0x80090016 | 0x8009200B => "The private key of this certificate cannot be reached. Is the card or token plugged in?".into(),
        0x8010006B => "The PIN is wrong.".into(),
        0x8010006C => "The card is locked because of too many wrong PINs.".into(),
        _ => Error::Other(format!("Windows could not do this: {}", e.message())),
    }
}
fn wide(s: &str) -> Secret {
    Secret(s.encode_utf16().chain([0]).collect())
}
/// Text that is wiped from memory after use.
struct Secret(Vec<u16>);
impl Secret {
    fn ptr(&self) -> PCWSTR {
        PCWSTR(self.0.as_ptr())
    }
}
impl Drop for Secret {
    fn drop(&mut self) {
        for c in &mut self.0 {
            // SAFETY: a plain write to our own memory that the compiler may not leave out.
            unsafe { std::ptr::write_volatile(c, 0) }
        }
    }
}
fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: b.len() as u32,
        pbData: b.as_ptr() as *mut u8,
    }
}

/// Certificates that can sign.
pub struct Store(HCERTSTORE);
impl Drop for Store {
    fn drop(&mut self) {
        // SAFETY: opened by us, closed once. Certificates taken from it keep it alive by themselves.
        unsafe {
            let _ = CertCloseStore(Some(self.0), 0);
        }
    }
}
impl Store {
    /// The personal certificates of the signed-in user, which includes those of cards and tokens.
    pub fn personal() -> Result<Store> {
        // SAFETY: plain call; the handle is closed on drop.
        unsafe { CertOpenSystemStoreW(None, &HSTRING::from("MY")) }
            .map(Store)
            .map_err(explain)
    }
    /// A .pfx or .p12 file. Its key is not stored anywhere.
    pub fn from_file(bytes: &[u8], password: &str) -> Result<Store> {
        let b = blob(bytes);
        let pw = wide(password);
        // SAFETY: the pointers live during the call.
        unsafe {
            if !PFXIsPFXBlob(&b).as_bool() {
                return Err(
                    "This is not a certificate file with a private key (.pfx or .p12).".into(),
                );
            }
            PFXImportCertStore(&b, pw.ptr(), PKCS12_NO_PERSIST_KEY | PKCS12_ALWAYS_CNG_KSP)
        }
        .map(Store)
        .map_err(explain)
    }
    fn each(&self) -> Vec<Identity> {
        let mut v = vec![];
        let mut c: *mut CERT_CONTEXT = std::ptr::null_mut();
        // SAFETY: the enumeration frees each context it is given back, so kept ones are duplicated.
        unsafe {
            loop {
                c = CertEnumCertificatesInStore(self.0, (!c.is_null()).then_some(c as *const _));
                if c.is_null() {
                    return v;
                }
                v.push(Identity(CertDuplicateCertificateContext(Some(c))));
            }
        }
    }
    /// Those with a private key that are meant for signatures; the ones that end last come first.
    pub fn list(&self) -> Vec<Certificate> {
        let mut v: Vec<Certificate> = self
            .each()
            .iter()
            .filter(|i| i.can_sign())
            .map(Identity::describe)
            .collect();
        v.sort_by(|a, b| (a.expired, &b.until, &a.name).cmp(&(b.expired, &a.until, &b.name)));
        v
    }
    pub fn find(&self, id: &str) -> Result<Identity> {
        self.each()
            .into_iter()
            .find(|i| i.can_sign() && i.id() == id)
            .ok_or(
                "This certificate is no longer available. Is the card or token plugged in?".into(),
            )
    }
}

/// One certificate with access to its private key.
pub struct Identity(*mut CERT_CONTEXT);
impl Drop for Identity {
    fn drop(&mut self) {
        // SAFETY: our own reference, released once.
        unsafe {
            let _ = CertFreeCertificateContext(Some(self.0));
        }
    }
}
impl Identity {
    fn has(&self, prop: u32) -> bool {
        let mut n = 0;
        // SAFETY: asks only for the size.
        unsafe { CertGetCertificateContextProperty(self.0, prop, None, &mut n) }.is_ok()
    }
    fn can_sign(&self) -> bool {
        let key = [
            CERT_KEY_PROV_INFO_PROP_ID,
            CERT_NCRYPT_KEY_HANDLE_PROP_ID,
            CERT_KEY_CONTEXT_PROP_ID,
        ];
        let mut usage = [0u8; 2];
        // SAFETY: the context is valid; the call fills at most the given bytes.
        let limited =
            unsafe { CertGetIntendedKeyUsage(X509_ASN_ENCODING, (*self.0).pCertInfo, &mut usage) }
                .is_ok();
        let fits = !limited
            || usage[0] as u32
                & (CERT_DIGITAL_SIGNATURE_KEY_USAGE | CERT_NON_REPUDIATION_KEY_USAGE)
                != 0;
        fits && key.iter().any(|k| self.has(*k))
    }
    fn der(&self) -> &[u8] {
        // SAFETY: the encoded certificate belongs to the context and lives as long.
        unsafe {
            std::slice::from_raw_parts((*self.0).pbCertEncoded, (*self.0).cbCertEncoded as usize)
        }
    }
    fn id(&self) -> String {
        let mut h = [0u8; 20];
        let mut n = 20;
        // SAFETY: the buffer has the stated size.
        let ok = unsafe {
            CertGetCertificateContextProperty(
                self.0,
                CERT_SHA1_HASH_PROP_ID,
                Some(h.as_mut_ptr() as *mut c_void),
                &mut n,
            )
        };
        ok.map_or(String::new(), |_| {
            h.iter().map(|b| format!("{b:02x}")).collect()
        })
    }
    fn label(&self, flags: u32) -> String {
        let mut b = [0u16; 256];
        // SAFETY: the buffer's length is passed along.
        let n = unsafe {
            CertGetNameStringW(
                self.0,
                CERT_NAME_SIMPLE_DISPLAY_TYPE,
                flags,
                None,
                Some(&mut b),
            )
        };
        String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1)])
    }
    pub fn name(&self) -> String {
        self.label(0)
    }
    pub fn describe(&self) -> Certificate {
        // SAFETY: the certificate details belong to the context.
        let (end, state, own) = unsafe {
            let i = &*(*self.0).pCertInfo;
            (
                day(&i.NotAfter),
                CertVerifyTimeValidity(None, i),
                CertCompareCertificateName(X509_ASN_ENCODING, &i.Subject, &i.Issuer).as_bool(),
            )
        };
        Certificate {
            id: self.id(),
            name: self.name(),
            issuer: self.label(CERT_NAME_ISSUER_FLAG),
            until: end,
            expired: state != 0,
            self_signed: own,
        }
    }
    /// Room that a signature of this certificate needs, with plenty to spare.
    pub fn room(&self) -> usize {
        8192 + self.chain().iter().map(|c| c.der().len()).sum::<usize>()
    }
    /// The certificate and those that issued it, as far as they are on this computer.
    fn chain(&self) -> Vec<Identity> {
        let para = CERT_CHAIN_PARA {
            cbSize: size_of::<CERT_CHAIN_PARA>() as u32,
            ..Default::default()
        };
        let mut c: *mut CERT_CHAIN_CONTEXT = std::ptr::null_mut();
        let mut v = vec![];
        // No downloads: only what is already here.
        let quiet = CERT_CHAIN_CACHE_ONLY_URL_RETRIEVAL | CERT_CHAIN_DISABLE_AUTH_ROOT_AUTO_UPDATE;
        // SAFETY: the chain is freed after its certificates got references of their own.
        unsafe {
            if CertGetCertificateChain(
                None,
                self.0,
                None,
                Some((*self.0).hCertStore),
                &para,
                quiet,
                None,
                &mut c,
            )
            .is_ok()
                && !c.is_null()
            {
                if (*c).cChain > 0 {
                    let s = &**(*c).rgpChain;
                    for i in 0..s.cElement.min(10) as usize {
                        let e = &**s.rgpElement.add(i);
                        v.push(Identity(CertDuplicateCertificateContext(Some(
                            e.pCertContext,
                        ))));
                    }
                }
                CertFreeCertificateChain(c);
            }
            if v.is_empty() {
                v.push(Identity(CertDuplicateCertificateContext(Some(self.0))));
            }
        }
        v
    }
    /// A detached CMS signature (PAdES baseline B) over the parts one after the other. `window` is where Windows shows
    /// its question for a PIN.
    pub fn sign(&self, parts: [&[u8]; 2], window: isize) -> Result<Vec<u8>> {
        if self.describe().expired {
            return Err("This certificate has expired or is not valid yet.".into());
        }
        if parts.iter().any(|p| p.len() > u32::MAX as usize) {
            return Err("This file is too large to sign.".into());
        }
        // SAFETY: every pointer refers to something that lives until the end of this function.
        unsafe {
            // Taking the key first ties the PIN dialog to our window and tells clearly when the key is not there.
            let hwnd = HWND(window as *mut c_void);
            let (mut key, mut free) = (
                HCRYPTPROV_OR_NCRYPT_KEY_HANDLE::default(),
                Default::default(),
            );
            let mut flags = CRYPT_ACQUIRE_CACHE_FLAG
                | CRYPT_ACQUIRE_COMPARE_KEY_FLAG
                | CRYPT_ACQUIRE_PREFER_NCRYPT_KEY_FLAG;
            if window != 0 {
                flags |= CRYPT_ACQUIRE_WINDOW_HANDLE_FLAG;
            }
            CryptAcquireCertificatePrivateKey(
                self.0,
                flags,
                (window != 0).then_some(&hwnd as *const _ as *const c_void),
                &mut key,
                None,
                Some(&mut free),
            )
            .map_err(explain)?;

            // Binds the signature to this very certificate (ESS signing-certificate-v2).
            let mut hash = [0u8; 32];
            let mut n = 32;
            CryptHashCertificate2(
                windows::core::w!("SHA256"),
                0,
                None,
                Some(self.der()),
                Some(hash.as_mut_ptr()),
                &mut n,
            )
            .map_err(explain)?;
            let mut ess = vec![0x30, 38, 0x30, 36, 0x30, 34, 0x04, 32];
            ess.extend(hash);
            let mut value = blob(&ess);
            let mut attr = CRYPT_ATTRIBUTE {
                pszObjId: PSTR(c"1.2.840.113549.1.9.16.2.47".as_ptr() as *mut u8),
                cValue: 1,
                rgValue: &mut value,
            };
            let chain = self.chain();
            let mut certs: Vec<*mut CERT_CONTEXT> = chain.iter().map(|c| c.0).collect();
            let para = CRYPT_SIGN_MESSAGE_PARA {
                cbSize: size_of::<CRYPT_SIGN_MESSAGE_PARA>() as u32,
                dwMsgEncodingType: ENC,
                pSigningCert: self.0,
                HashAlgorithm: CRYPT_ALGORITHM_IDENTIFIER {
                    pszObjId: PSTR(SHA256.as_ptr() as *mut u8),
                    ..Default::default()
                },
                cMsgCert: certs.len() as u32,
                rgpMsgCert: certs.as_mut_ptr(),
                cAuthAttr: 1,
                rgAuthAttr: &mut attr,
                ..Default::default()
            };
            let data = parts.map(<[u8]>::as_ptr);
            let sizes = parts.map(|p| p.len() as u32);
            // Asking for the size first could show a PIN dialog twice, so there is simply enough room.
            let mut out = vec![0u8; self.room()];
            let mut n = out.len() as u32;
            CryptSignMessage(
                &para,
                true,
                2,
                Some(data.as_ptr()),
                sizes.as_ptr(),
                Some(out.as_mut_ptr()),
                &mut n,
            )
            .map_err(explain)?;
            out.truncate(n as usize);
            Ok(out)
        }
    }
}
fn day(t: &FILETIME) -> String {
    let mut s = SYSTEMTIME::default();
    // SAFETY: both are plain values.
    match unsafe { FileTimeToSystemTime(t, &mut s) } {
        Ok(()) => format!("{:04}-{:02}-{:02}", s.wYear, s.wMonth, s.wDay),
        Err(_) => String::new(),
    }
}

/// A new key with a certificate that vouches for itself, as the content of a .pfx file. Valid for five years.
/// Nothing is stored by Windows.
pub fn create_self_signed(name: &str, email: &str, password: &str) -> Result<Vec<u8>> {
    let (name, email) = (name.trim(), email.trim());
    if name.is_empty() || password.is_empty() {
        return Err("A name and a password are needed.".into());
    }
    let quote = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    let mut subject = format!("CN={}", quote(name));
    if !email.is_empty() {
        subject += &format!(", E={}", quote(email));
    }
    let subject = HSTRING::from(subject);
    // SAFETY: handles are owned by guards; pointers live during the calls that use them.
    unsafe {
        let mut n = 0;
        let to_name = |out: Option<*mut u8>, n: &mut u32| {
            CertStrToNameW(
                X509_ASN_ENCODING,
                &subject,
                CERT_X500_NAME_STR,
                None,
                out,
                n,
                None,
            )
        };
        let odd = |_| Error::from("This name cannot be used in a certificate.");
        to_name(None, &mut n).map_err(odd)?;
        let mut der = vec![0u8; n as usize];
        to_name(Some(der.as_mut_ptr()), &mut n).map_err(odd)?;

        let mut provider = NCRYPT_PROV_HANDLE::default();
        NCryptOpenStorageProvider(&mut provider, MS_KEY_STORAGE_PROVIDER, 0).map_err(explain)?;
        let provider = Owned::new(provider);
        // Without a name the key exists only in memory.
        let mut key = NCRYPT_KEY_HANDLE::default();
        NCryptCreatePersistedKey(
            *provider,
            &mut key,
            BCRYPT_RSA_ALGORITHM,
            PCWSTR::null(),
            CERT_KEY_SPEC(0),
            NCRYPT_FLAGS(0),
        )
        .map_err(explain)?;
        let key = Owned::new(key);
        let set = |name, v: u32| {
            NCryptSetProperty(
                NCRYPT_HANDLE(key.0),
                name,
                &v.to_le_bytes(),
                NCRYPT_FLAGS(0),
            )
            .map_err(explain)
        };
        set(NCRYPT_LENGTH_PROPERTY, 3072)?;
        set(
            NCRYPT_EXPORT_POLICY_PROPERTY,
            NCRYPT_ALLOW_EXPORT_FLAG | NCRYPT_ALLOW_PLAINTEXT_EXPORT_FLAG,
        )?;
        NCryptFinalizeKey(*key, NCRYPT_FLAGS(0)).map_err(explain)?;

        // Only for signatures: BIT STRING with digitalSignature and nonRepudiation. And not an issuer of others.
        let usage = [0x03u8, 0x02, 0x06, 0xC0];
        let basic = [0x30u8, 0x00];
        let ext = |id: &'static std::ffi::CStr, v: &[u8]| CERT_EXTENSION {
            pszObjId: PSTR(id.as_ptr() as *mut u8),
            fCritical: true.into(),
            Value: blob(v),
        };
        let mut list = [ext(c"2.5.29.15", &usage), ext(c"2.5.29.19", &basic)];
        let exts = CERT_EXTENSIONS {
            cExtension: 2,
            rgExtension: list.as_mut_ptr(),
        };
        let start = GetSystemTime();
        let mut end = start;
        end.wYear += 5;
        if end.wMonth == 2 && end.wDay == 29 {
            end.wDay = 28;
        }
        let alg = CRYPT_ALGORITHM_IDENTIFIER {
            pszObjId: PSTR(c"1.2.840.113549.1.1.11".as_ptr() as *mut u8), // SHA-256 with RSA
            ..Default::default()
        };
        let cert = CertCreateSelfSignCertificate(
            Some(HCRYPTPROV_OR_NCRYPT_KEY_HANDLE(key.0)),
            &blob(&der),
            CERT_CREATE_SELFSIGN_NO_KEY_INFO,
            None,
            Some(&alg),
            Some(&start),
            Some(&end),
            Some(&exts),
        );
        if cert.is_null() {
            return Err(explain(windows::core::Error::from_thread()));
        }
        let cert = Identity(cert);
        let store = CertOpenStore(
            CERT_STORE_PROV_MEMORY,
            CERT_QUERY_ENCODING_TYPE(0),
            None,
            CERT_OPEN_STORE_FLAGS(0),
            None,
        )
        .map(Store)
        .map_err(explain)?;
        // The copy in the store does not take the link to the key along, so it is set there.
        let mut kept: *mut CERT_CONTEXT = std::ptr::null_mut();
        CertAddCertificateContextToStore(
            Some(store.0),
            cert.0,
            CERT_STORE_ADD_ALWAYS,
            Some(&mut kept),
        )
        .map_err(explain)?;
        let kept = Identity(kept);
        let link = CERT_KEY_CONTEXT {
            cbSize: size_of::<CERT_KEY_CONTEXT>() as u32,
            Anonymous: CERT_KEY_CONTEXT_0 { hNCryptKey: *key },
            dwKeySpec: CERT_NCRYPT_KEY_SPEC.0,
        };
        CertSetCertificateContextProperty(
            kept.0,
            CERT_KEY_CONTEXT_PROP_ID,
            CERT_STORE_NO_CRYPT_RELEASE_FLAG.0,
            Some(&link as *const _ as *const c_void),
        )
        .map_err(explain)?;
        let pw = wide(password);
        // AES-256 with SHA-256 instead of the old default
        let params = PKCS12_PBES2_EXPORT_PARAMS {
            dwSize: size_of::<PKCS12_PBES2_EXPORT_PARAMS>() as u32,
            hNcryptDescriptor: std::ptr::null_mut(),
            pwszPbes2Alg: PWSTR(PKCS12_PBES2_ALG_AES256_SHA256.0 as *mut u16),
        };
        let flags = EXPORT_PRIVATE_KEYS
            | REPORT_NO_PRIVATE_KEY
            | REPORT_NOT_ABLE_TO_EXPORT_PRIVATE_KEY
            | PKCS12_EXPORT_PBES2_PARAMS;
        let mut out = CRYPT_INTEGER_BLOB::default();
        let para = &params as *const _ as *const c_void;
        PFXExportCertStoreEx(store.0, &mut out, pw.ptr(), para, flags).map_err(explain)?;
        let mut pfx = vec![0u8; out.cbData as usize];
        out.pbData = pfx.as_mut_ptr();
        PFXExportCertStoreEx(store.0, &mut out, pw.ptr(), para, flags).map_err(explain)?;
        pfx.truncate(out.cbData as usize);
        Ok(pfx)
    }
}
