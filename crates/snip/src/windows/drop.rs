//! What the shell of Windows does for a file: carrying it into another program, and asking for a name.

use std::{io, os::windows::ffi::OsStrExt, path::Path, path::PathBuf};
use windows::{
    core::{w, Interface, HSTRING, PCWSTR},
    Win32::{
        Foundation::{ERROR_CANCELLED, HWND},
        System::{
            Com::{CoCreateInstance, CoTaskMemFree, IDataObject, CLSCTX_INPROC_SERVER},
            Ole::{OleInitialize, OleUninitialize, DROPEFFECT_COPY, DROPEFFECT_NONE},
        },
        UI::Shell::{
            BHID_DataObject, Common::COMDLG_FILTERSPEC, FileSaveDialog, IFileSaveDialog,
            IShellItem, SHCreateItemFromParsingName, SHDoDragDrop, FOS_FORCEFILESYSTEM,
            FOS_OVERWRITEPROMPT, SIGDN_FILESYSPATH,
        },
    },
};

/// The shell needs this on the thread that calls it.
pub struct Ole;

impl Ole {
    pub fn start() -> io::Result<Self> {
        unsafe { OleInitialize(None) }?;
        Ok(Self)
    }
}

impl Drop for Ole {
    fn drop(&mut self) {
        unsafe { OleUninitialize() };
    }
}

fn item(file: &Path) -> windows::core::Result<IShellItem> {
    let name: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    unsafe { SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None) }
}

/// Lets the user carry the file away. True if a program took it.
pub fn drag_out(window: *mut core::ffi::c_void, file: &Path) -> io::Result<bool> {
    unsafe {
        let data: IDataObject = item(file)?.BindToHandler(None, &BHID_DataObject)?;
        let effect = SHDoDragDrop(Some(HWND(window)), &data, None, DROPEFFECT_COPY)?;
        Ok(effect != DROPEFFECT_NONE)
    }
}

/// Asks where to save a copy. `None` if the user does not want to after all.
pub fn ask_for_name(file: &Path) -> io::Result<Option<PathBuf>> {
    let kind = |name, pattern| COMDLG_FILTERSPEC {
        pszName: name,
        pszSpec: pattern,
    };
    let is_video = file.extension().is_some_and(|kind| kind == "mp4");
    let (kinds, usual) = if is_video {
        (vec![kind(w!("MP4"), w!("*.mp4"))], w!("mp4"))
    } else {
        let pictures = vec![
            kind(w!("PNG"), w!("*.png")),
            kind(w!("JPEG"), w!("*.jpg;*.jpeg")),
            kind(w!("WebP"), w!("*.webp")),
        ];
        (pictures, w!("png"))
    };
    unsafe {
        let dialog: IFileSaveDialog =
            CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT)?;
        dialog.SetFileTypes(&kinds)?;
        dialog.SetDefaultExtension(usual)?;
        dialog.SetFileName(&HSTRING::from(file.file_stem().unwrap_or_default()))?;
        match dialog.Show(None) {
            Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            shown => shown?,
        }
        let name = dialog
            .GetResult()?
            .cast::<IShellItem>()?
            .GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = PathBuf::from(name.to_hstring().to_os_string());
        CoTaskMemFree(Some(name.0.cast()));
        Ok(Some(path))
    }
}
