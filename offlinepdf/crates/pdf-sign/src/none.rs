//! Other systems than Windows: signing is not offered there yet, and every call says so.
use crate::{Certificate, Result};

const NOT_HERE: &str = "Signing with a certificate is only available on Windows so far.";

/// Neither can exist, so their methods are never reached.
pub enum Store {}
pub enum Identity {}

impl Store {
    pub fn personal() -> Result<Store> {
        Err(NOT_HERE.into())
    }
    pub fn from_file(_: &[u8], _: &str) -> Result<Store> {
        Err(NOT_HERE.into())
    }
    pub fn list(&self) -> Vec<Certificate> {
        match *self {}
    }
    pub fn find(&self, _: &str) -> Result<Identity> {
        match *self {}
    }
}
impl Identity {
    pub fn name(&self) -> String {
        match *self {}
    }
    pub fn room(&self) -> usize {
        match *self {}
    }
    pub fn sign(&self, _: [&[u8]; 2], _: isize) -> Result<Vec<u8>> {
        match *self {}
    }
}
pub fn create_self_signed(_: &str, _: &str, _: &str) -> Result<Vec<u8>> {
    Err(NOT_HERE.into())
}
