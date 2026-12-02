// Este crate no tiene módulo ffi: el bloque unsafe debe fallar.
pub fn leer(p: *const u8) -> u8 {
    unsafe { *p }
}
