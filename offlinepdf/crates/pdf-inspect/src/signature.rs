//! Digital signatures, checked with the cryptography of Windows and without any network access.
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]
use crate::{dict, get, name, text};
use lopdf::{Document, ObjectId};
use serde::Serialize;

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Signature {
    pub field: String,
    /// as written in the file; the signer's clock is not proof of the time
    pub date: Option<String>,
    pub reason: Option<String>,
    pub signer: Option<String>,
    pub issuer: Option<String>,
    /// the signed part is exactly as it was signed; None if it could not be checked
    pub intact: Option<bool>,
    /// nothing was added to the file afterwards
    pub whole_file: bool,
    /// the certificate leads to one that Windows trusts
    pub trusted: Option<bool>,
    /// what is wrong, in words for the user
    pub note: Option<String>,
}

pub fn signatures(bytes: &[u8], d: &Document) -> Vec<Signature> {
    let mut v: Vec<(ObjectId, &lopdf::Dictionary)> = d
        .objects
        .iter()
        .filter_map(|(id, o)| Some((*id, o.as_dict().ok()?)))
        .filter(|(_, f)| name(d, f, b"FT") == "Sig" && dict(d, f, b"V").is_some())
        .collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|(_, f)| check(bytes, d, f)).collect()
}

fn check(bytes: &[u8], d: &Document, f: &lopdf::Dictionary) -> Signature {
    let s = dict(d, f, b"V").unwrap();
    let mut r = Signature {
        field: text(d, f, b"T").unwrap_or_default(),
        date: text(d, s, b"M"),
        reason: text(d, s, b"Reason"),
        signer: text(d, s, b"Name"),
        ..Default::default()
    };
    let range: Vec<usize> = get(d, s, b"ByteRange")
        .and_then(|a| a.as_array().ok())
        .into_iter()
        .flatten()
        .filter_map(|n| n.as_i64().ok().and_then(|n| n.try_into().ok()))
        .collect();
    let [0, a, b, c] = range[..] else {
        r.note =
            Some("The signed range is missing or unusual, so nothing can be confirmed.".into());
        return r;
    };
    let end = b.checked_add(c);
    if a >= b || end.is_none_or(|e| e > bytes.len()) {
        r.intact = Some(false);
        r.note = Some(
            "The signed range does not fit this file. The file was changed or cut off.".into(),
        );
        return r;
    }
    let end = end.unwrap();
    // Only the signature itself may be left out of the signed range.
    let gap = &bytes[a..b];
    let hex: Vec<u8> = match gap {
        [b'<', h @ .., b'>']
            if h.iter()
                .all(|c| c.is_ascii_hexdigit() || c.is_ascii_whitespace()) =>
        {
            h.iter().copied().filter(u8::is_ascii_hexdigit).collect()
        }
        _ => {
            r.intact = Some(false);
            r.note = Some("Part of the document lies outside the signed range, so the signature proves nothing.".into());
            return r;
        }
    };
    r.whole_file = bytes[end..].iter().all(u8::is_ascii_whitespace);
    let sig: Vec<u8> = hex
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| {
            (p[0] as char).to_digit(16).unwrap() as u8 * 16
                + (p[1] as char).to_digit(16).unwrap() as u8
        })
        .collect();
    let kind = name(d, s, b"SubFilter");
    if !matches!(kind.as_str(), "adbe.pkcs7.detached" | "ETSI.CAdES.detached") {
        r.note = Some(if kind == "ETSI.RFC3161" {
            "This is a time stamp. Time stamps cannot be checked here.".into()
        } else {
            format!("This kind of signature ({kind}) cannot be checked here.")
        });
        return r;
    }
    verify(&sig, [&bytes[..a], &bytes[b..end]], &mut r);
    if r.intact == Some(true) && !r.whole_file {
        r.note = Some(
            "The signed version is unchanged. Something was added to the file afterwards, which can be a further signature or a change."
                .into(),
        );
    }
    r
}
/// The signature is followed by zeros as filling; its own header says how long it is.
fn der(b: &[u8]) -> Option<&[u8]> {
    let n = *b.get(1)? as usize;
    let len = if n < 128 {
        2 + n
    } else {
        let k = n - 128;
        if k == 0 {
            return Some(b); // open-ended form
        }
        2 + k
            + b.get(2..2 + k)
                .filter(|_| k <= 4)?
                .iter()
                .fold(0usize, |a, x| a << 8 | *x as usize)
    };
    b.get(..len)
}

#[cfg(windows)]
fn verify(sig: &[u8], parts: [&[u8]; 2], r: &mut Signature) {
    use windows::core::PCSTR;
    use windows::Win32::Security::Cryptography::*;
    let Some(sig) = der(sig) else {
        r.intact = Some(false);
        r.note = Some("The signature is damaged.".into());
        return;
    };
    let enc = X509_ASN_ENCODING.0 | PKCS_7_ASN_ENCODING.0;
    // SAFETY: all pointers refer to buffers that live until the end of this block; every handle is released once.
    unsafe {
        let para = CRYPT_VERIFY_MESSAGE_PARA {
            cbSize: size_of::<CRYPT_VERIFY_MESSAGE_PARA>() as u32,
            dwMsgAndCertEncodingType: enc,
            ..Default::default()
        };
        let mut cert: *mut CERT_CONTEXT = std::ptr::null_mut();
        let data = parts.map(|p| p.as_ptr());
        let sizes = parts.map(|p| p.len() as u32);
        if parts.iter().any(|p| p.len() > u32::MAX as usize) {
            r.note = Some("The file is too large to check.".into());
            return;
        }
        let ok = CryptVerifyDetachedMessageSignature(
            &para,
            0,
            sig,
            2,
            data.as_ptr(),
            sizes.as_ptr(),
            Some(&mut cert),
        );
        match ok {
            Ok(()) => r.intact = Some(true),
            Err(e) => match e.code().0 as u32 {
                // the hash or the signature does not match
                0x80091007 | 0x80090006 => {
                    r.intact = Some(false);
                    r.note = Some("The document was changed after it was signed.".into());
                }
                _ => {
                    r.note = Some(format!(
                        "The signature could not be checked: {}",
                        e.message()
                    ))
                }
            },
        }
        if cert.is_null() {
            return;
        }
        let label = |flags: u32| {
            let mut b = [0u16; 256];
            let n = CertGetNameStringW(
                cert,
                CERT_NAME_SIMPLE_DISPLAY_TYPE,
                flags,
                None,
                Some(&mut b),
            );
            String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1)])
        };
        r.signer = Some(label(0));
        r.issuer = Some(label(CERT_NAME_ISSUER_FLAG));
        // Certificates in between usually come inside the signature.
        let blob = CRYPT_INTEGER_BLOB {
            cbData: sig.len() as u32,
            pbData: sig.as_ptr() as *mut u8,
        };
        let store = CertOpenStore(
            PCSTR(5 as *const u8),
            CERT_QUERY_ENCODING_TYPE(enc),
            None,
            CERT_OPEN_STORE_FLAGS(0),
            Some(&blob as *const _ as *const _),
        )
        .ok();
        let chain_para = CERT_CHAIN_PARA {
            cbSize: size_of::<CERT_CHAIN_PARA>() as u32,
            ..Default::default()
        };
        let mut chain: *mut CERT_CHAIN_CONTEXT = std::ptr::null_mut();
        // Only what is on this computer: no downloads, no revocation lists.
        let quiet = CERT_CHAIN_CACHE_ONLY_URL_RETRIEVAL | CERT_CHAIN_DISABLE_AUTH_ROOT_AUTO_UPDATE;
        if CertGetCertificateChain(
            None,
            cert,
            None,
            store,
            &chain_para,
            quiet,
            None,
            &mut chain,
        )
        .is_ok()
            && !chain.is_null()
        {
            let bad = (*chain).TrustStatus.dwErrorStatus;
            r.trusted = Some(bad == 0);
            if r.note.is_none() && bad != 0 {
                r.note = Some(
                    if bad & CERT_TRUST_IS_NOT_TIME_VALID != 0 {
                        "The certificate has expired or is not valid yet."
                    } else {
                        "Windows does not know who issued this certificate, so the signer's name is not confirmed."
                    }
                    .into(),
                );
            }
            CertFreeCertificateChain(chain);
        }
        if let Some(s) = store {
            let _ = CertCloseStore(Some(s), 0);
        }
        let _ = CertFreeCertificateContext(Some(cert));
    }
}
#[cfg(not(windows))]
fn verify(_: &[u8], _: [&[u8]; 2], r: &mut Signature) {
    r.note = Some("Signatures can only be checked on Windows so far.".into());
}
