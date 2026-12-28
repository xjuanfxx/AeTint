//! Plugin de Premiere Pro y Media Encoder (`AeTint.prm`, en `PlugIns\Common`). Se presenta como un importador que no
//! admite ningún formato: estos programas cargan los importadores en cada arranque, y eso basta para cargar
//! `aetint_menu.dll` (lo hace `DllMain`, igual que en el plugin de After Effects).

#[path = "../../loader/src/lib.rs"]
mod loader;
pub use loader::*;

const IM_INIT: i32 = 0;
const IM_GET_IND_FORMAT: i32 = 14;
const IM_NO_ERR: i32 = 0;
const IM_UNSUPPORTED: i32 = 3;
const IM_BAD_FORMAT_INDEX: i32 = 301;

/// `csSDK_int32 xImportEntry(csSDK_int32 selector, imStdParms*, void* param1, void* param2)`.
/// En `imInit` se devuelve `imNoErr` y no `imIsCacheable`: así se vuelve a cargar en cada arranque.
#[no_mangle]
pub unsafe extern "C" fn xImportEntry(selector: i32, _parms: *mut core::ffi::c_void, _p1: *mut core::ffi::c_void, _p2: *mut core::ffi::c_void) -> i32 {
    match selector {
        IM_INIT => IM_NO_ERR,
        IM_GET_IND_FORMAT => IM_BAD_FORMAT_INDEX,
        _ => IM_UNSUPPORTED,
    }
}

/// Photoshop (`AeTint.8li`, en `Plug-ins`): `SPErr AutoPluginMain(const char* caller, const char* selector, void* message)`.
/// Lo llama al arrancar y al cerrar; no hay nada que hacer salvo decir que todo va bien.
#[no_mangle]
pub unsafe extern "C" fn AutoPluginMain(_caller: *const u8, _selector: *const u8, _message: *mut core::ffi::c_void) -> i32 {
    0
}
