//! Arrastrar archivos sobre la isla: mientras pasan por encima se abre en Compartir y dice a
//! quién irán; al soltarlos, los envía.
//!
//! Windows llama a `IDropTarget` en el hilo de la ventana, dentro de su propio bucle de
//! arrastre: aquí solo se anotan los datos y se avisa a la ventana con mensajes, que los
//! atiende fuera de ese bucle (y sin chocar con el estado de la app).

use std::cell::RefCell;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows::core::{implement, Ref, Result};
use windows::Win32::Foundation::{HWND, LPARAM, POINTL, WPARAM};
use windows::Win32::System::Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{
    IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium, CF_HDROP,
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// Entraron archivos arrastrados: `wparam` = cantidad (0 = salieron sin soltarse).
pub const WM_DRAG_FILES: u32 = WM_APP + 20;
/// Se soltaron: los archivos se recogen con `take_dropped`.
pub const WM_DROP_FILES: u32 = WM_APP + 21;

thread_local! {
    /// Archivos del arrastre en curso o recién soltados, y cuántos bytes suman.
    static DRAGGED: RefCell<(Vec<PathBuf>, u64)> = const { RefCell::new((Vec::new(), 0)) };
}

/// Los archivos recién soltados, si los hay.
pub fn take_dropped() -> Vec<PathBuf> {
    DRAGGED.with_borrow_mut(|(files, bytes)| {
        *bytes = 0;
        std::mem::take(files)
    })
}

/// Cantidad y tamaño de lo que se está arrastrando.
pub fn dragged() -> (usize, u64) {
    DRAGGED.with_borrow(|(files, bytes)| (files.len(), *bytes))
}

/// Registra la ventana como destino de arrastre. Si falla, queda `DragAcceptFiles`: se
/// puede soltar igual, solo que sin el aviso previo.
pub fn register(hwnd: HWND) -> bool {
    unsafe {
        // Ya se inició COM en este hilo como STA; OLE solo suma lo que falta para arrastrar.
        if OleInitialize(None).is_err() {
            return false;
        }
        let target: IDropTarget = DropTarget {
            hwnd: hwnd.0 as isize,
        }
        .into();
        RegisterDragDrop(hwnd, &target).is_ok()
    }
}

#[implement(IDropTarget)]
struct DropTarget {
    hwnd: isize,
}

impl DropTarget {
    fn post(&self, msg: u32, count: usize) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.hwnd as _)), msg, WPARAM(count), LPARAM(0));
        }
    }
}

/// Rutas de los archivos que trae el arrastre (formato del Explorador); vacío si no son archivos.
fn files_of(data: &IDataObject) -> Vec<PathBuf> {
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    unsafe {
        let Ok(mut medium) = data.GetData(&format) else {
            return Vec::new();
        };
        let drop = HDROP(medium.u.hGlobal.0);
        let count = DragQueryFileW(drop, u32::MAX, None);
        let files = (0..count.min(crate::share::MAX_ITEMS as u32 + 1))
            .filter_map(|index| {
                let len = DragQueryFileW(drop, index, None);
                let mut path = vec![0; len as usize + 1];
                let written = DragQueryFileW(drop, index, Some(&mut path));
                (written != 0)
                    .then(|| PathBuf::from(OsString::from_wide(&path[..written as usize])))
            })
            .collect();
        ReleaseStgMedium(&mut medium);
        files
    }
}

impl IDropTarget_Impl for DropTarget_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let files = data.as_ref().map(files_of).unwrap_or_default();
        let bytes = files
            .iter()
            .filter_map(|file| std::fs::metadata(file).ok())
            .map(|info| info.len())
            .sum();
        let count = files.len();
        DRAGGED.with_borrow_mut(|dragged| *dragged = (files, bytes));
        unsafe {
            *effect = if count > 0 {
                DROPEFFECT_COPY
            } else {
                DROPEFFECT_NONE
            };
        }
        if count > 0 {
            self.post(WM_DRAG_FILES, count);
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let any = DRAGGED.with_borrow(|(files, _)| !files.is_empty());
        unsafe {
            *effect = if any {
                DROPEFFECT_COPY
            } else {
                DROPEFFECT_NONE
            };
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        DRAGGED.with_borrow_mut(|dragged| *dragged = (Vec::new(), 0));
        self.post(WM_DRAG_FILES, 0);
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let files = data.as_ref().map(files_of).unwrap_or_default();
        let count = files.len();
        DRAGGED.with_borrow_mut(|dragged| *dragged = (files, 0));
        unsafe {
            *effect = if count > 0 {
                DROPEFFECT_COPY
            } else {
                DROPEFFECT_NONE
            };
        }
        self.post(WM_DROP_FILES, count);
        Ok(())
    }
}
