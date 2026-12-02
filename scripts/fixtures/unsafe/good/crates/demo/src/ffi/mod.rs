#![allow(unsafe_code)]
// unsafe en un módulo ffi está permitido
pub fn llamar() -> u32 {
    unsafe { 1 }
}
