//! Certificates and signatures through the cryptography of Windows. Keys in the certificate store and on smart cards or
//! USB tokens stay where they are: Windows signs, and asks for a PIN itself. Keys from a file are held in memory only.
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{create_self_signed, Identity, Store};
#[cfg(not(windows))]
mod none;
#[cfg(not(windows))]
pub use none::{create_self_signed, Identity, Store};

use serde::Serialize;

pub type Result<T> = std::result::Result<T, Error>;
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// the password of a certificate file does not fit
    Password,
    /// the user closed the window that asked for a PIN or a card
    Cancelled,
    Other(String),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Error::Password => "The password of the certificate file is not correct.",
            Error::Cancelled => "Signing was cancelled.",
            Error::Other(s) => s,
        })
    }
}
impl From<&str> for Error {
    fn from(s: &str) -> Self {
        Error::Other(s.into())
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Certificate {
    /// SHA-1 of the certificate, the usual way of naming one; not used for signing
    pub id: String,
    pub name: String,
    pub issuer: String,
    /// last day, such as 2027-05-31
    pub until: String,
    pub expired: bool,
    pub self_signed: bool,
}
