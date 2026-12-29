//! Minimal hand-written bindings to the PDFium C API, loaded at run time.
#![allow(non_snake_case, clippy::type_complexity)]
use std::os::raw::{c_char, c_double, c_float, c_int, c_uint, c_ulong, c_ushort, c_void};

pub type Ptr = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct RectF {
    pub left: c_float,
    pub top: c_float,
    pub right: c_float,
    pub bottom: c_float,
}

/// Mirrors IFSDK_PAUSE, used to interrupt progressive rendering.
#[repr(C)]
pub struct Pause {
    pub version: c_int,
    pub need_to_pause_now: unsafe extern "C" fn(*mut Pause) -> c_int,
    pub user: *mut c_void,
}

macro_rules! api {
    ($($(#[$when:meta])* $name:ident: fn($($t:ty),*) $(-> $r:ty)?;)*) => {
        pub struct Api { $($(#[$when])* pub $name: unsafe extern "C" fn($($t),*) $(-> $r)?,)* _lib: libloading::Library }
        impl Api {
            /// # Safety
            /// `path` must be a genuine PDFium library.
            pub unsafe fn load(path: &std::path::Path) -> Result<Self, libloading::Error> {
                let lib = libloading::Library::new(path)?;
                $($(#[$when])* let $name = *lib.get::<unsafe extern "C" fn($($t),*) $(-> $r)?>(concat!(stringify!($name), "\0").as_bytes())?;)*
                Ok(Api { $($(#[$when])* $name,)* _lib: lib })
            }
        }
    };
}

api! {
    FPDF_InitLibrary: fn();
    FPDF_LoadMemDocument64: fn(*const c_void, usize, *const c_char) -> Ptr;
    FPDF_LoadCustomDocument: fn(*mut FileAccess, *const c_char) -> Ptr;
    FPDF_CloseDocument: fn(Ptr);
    FPDF_GetLastError: fn() -> c_ulong;
    FPDF_GetPageCount: fn(Ptr) -> c_int;
    FPDF_GetPageSizeByIndexF: fn(Ptr, c_int, *mut SizeF) -> c_int;
    FPDF_GetDocPermissions: fn(Ptr) -> c_ulong;
    FPDF_GetSecurityHandlerRevision: fn(Ptr) -> c_int;
    FPDF_GetFileVersion: fn(Ptr, *mut c_int) -> c_int;
    FPDF_GetMetaText: fn(Ptr, *const c_char, *mut c_void, c_ulong) -> c_ulong;
    FPDF_LoadPage: fn(Ptr, c_int) -> Ptr;
    FPDF_ClosePage: fn(Ptr);
    FPDFPage_GetRotation: fn(Ptr) -> c_int;
    FPDFBitmap_CreateEx: fn(c_int, c_int, c_int, *mut c_void, c_int) -> Ptr;
    FPDFBitmap_Destroy: fn(Ptr);
    FPDF_RenderPageBitmap_Start: fn(Ptr, Ptr, c_int, c_int, c_int, c_int, c_int, c_int, *mut Pause) -> c_int;
    FPDF_RenderPage_Continue: fn(Ptr, *mut Pause) -> c_int;
    FPDF_RenderPage_Close: fn(Ptr);
    // Draws on a Windows device; the library has it on no other system.
    #[cfg(windows)]
    FPDF_RenderPage: fn(Ptr, Ptr, c_int, c_int, c_int, c_int, c_int, c_int);
    FPDFText_LoadPage: fn(Ptr) -> Ptr;
    FPDFText_ClosePage: fn(Ptr);
    FPDFText_CountChars: fn(Ptr) -> c_int;
    FPDFText_GetUnicode: fn(Ptr, c_int) -> c_uint;
    FPDFText_GetLooseCharBox: fn(Ptr, c_int, *mut RectF) -> c_int;
    FPDFText_GetFontSize: fn(Ptr, c_int) -> c_double;
    FPDFText_GetFontWeight: fn(Ptr, c_int) -> c_int;
    FPDFBookmark_GetFirstChild: fn(Ptr, Ptr) -> Ptr;
    FPDFBookmark_GetNextSibling: fn(Ptr, Ptr) -> Ptr;
    FPDFBookmark_GetTitle: fn(Ptr, *mut c_void, c_ulong) -> c_ulong;
    FPDFBookmark_GetDest: fn(Ptr, Ptr) -> Ptr;
    FPDFBookmark_GetAction: fn(Ptr) -> Ptr;
    FPDFAction_GetType: fn(Ptr) -> c_ulong;
    FPDFAction_GetDest: fn(Ptr, Ptr) -> Ptr;
    FPDFAction_GetURIPath: fn(Ptr, Ptr, *mut c_void, c_ulong) -> c_ulong;
    FPDFDest_GetDestPageIndex: fn(Ptr, Ptr) -> c_int;
    FPDFLink_Enumerate: fn(Ptr, *mut c_int, *mut Ptr) -> c_int;
    FPDFLink_GetDest: fn(Ptr, Ptr) -> Ptr;
    FPDFLink_GetAction: fn(Ptr) -> Ptr;
    FPDFLink_GetAnnotRect: fn(Ptr, *mut RectF) -> c_int;
    FPDFPage_GetAnnotCount: fn(Ptr) -> c_int;
    FPDFPage_GetAnnot: fn(Ptr, c_int) -> Ptr;
    FPDFPage_CloseAnnot: fn(Ptr);
    FPDFAnnot_GetStringValue: fn(Ptr, *const c_char, *mut c_ushort, c_ulong) -> c_ulong;
    FPDFAnnot_GetSubtype: fn(Ptr) -> c_int;
    FPDFAnnot_GetRect: fn(Ptr, *mut RectF) -> c_int;
    FPDFAnnot_GetFlags: fn(Ptr) -> c_int;
    FPDFAnnot_SetFlags: fn(Ptr, c_int) -> c_int;
    FPDFAnnot_GetFormFieldType: fn(Ptr, Ptr) -> c_int;
    FPDFAnnot_GetFormFieldFlags: fn(Ptr, Ptr) -> c_int;
    FPDFAnnot_GetFormFieldName: fn(Ptr, Ptr, *mut c_ushort, c_ulong) -> c_ulong;
    FPDFAnnot_GetFormFieldValue: fn(Ptr, Ptr, *mut c_ushort, c_ulong) -> c_ulong;
    FPDFAnnot_GetFormFieldExportValue: fn(Ptr, Ptr, *mut c_ushort, c_ulong) -> c_ulong;
    FPDFAnnot_GetOptionCount: fn(Ptr, Ptr) -> c_int;
    FPDFAnnot_GetOptionLabel: fn(Ptr, Ptr, c_int, *mut c_ushort, c_ulong) -> c_ulong;
    FPDFAnnot_IsChecked: fn(Ptr, Ptr) -> c_int;
    FPDFAnnot_IsOptionSelected: fn(Ptr, Ptr, c_int) -> c_int;
    FPDF_GetPageBoundingBox: fn(Ptr, *mut RectF) -> c_int;
    FPDFDOC_InitFormFillEnvironment: fn(Ptr, *mut FormFillInfo) -> Ptr;
    FPDFDOC_ExitFormFillEnvironment: fn(Ptr);
    FPDF_GetFormType: fn(Ptr) -> c_int;
    FORM_OnAfterLoadPage: fn(Ptr, Ptr);
    FORM_OnBeforeClosePage: fn(Ptr, Ptr);
    FPDF_FFLDraw: fn(Ptr, Ptr, Ptr, c_int, c_int, c_int, c_int, c_int, c_int);
    FPDF_SaveAsCopy: fn(Ptr, *mut FileWrite, c_ulong) -> c_int;
}

#[repr(C)]
#[derive(Default)]
pub struct SizeF {
    pub width: c_float,
    pub height: c_float,
}

#[repr(C)]
pub struct FileAccess {
    pub len: c_ulong,
    pub get_block: unsafe extern "C" fn(*mut c_void, c_ulong, *mut u8, c_ulong) -> c_int,
    pub param: *mut c_void,
}

#[repr(C)]
pub struct FileWrite {
    pub version: c_int,
    pub write_block: unsafe extern "C" fn(*mut FileWrite, *const c_void, c_ulong) -> c_int,
    pub out: Vec<u8>,
}

/// Version-1 FPDF_FORMFILLINFO with every callback null; enough for drawing widgets.
#[repr(C)]
pub struct FormFillInfo {
    pub version: c_int,
    pub callbacks: [usize; 40],
}
