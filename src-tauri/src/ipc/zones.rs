//! Protected zones measured in a scanned tree, for the «Protegida» rows of the Summary manifest
//! (REQ-018, REQ-030). Only measured, never actionable.

use serde::Serialize;
use spacewise_rules::protected::ProtectedSet;
use spacewise_scanner::tree::{NodeId, ROOT, Tree};

/// How deep below the scan root zones are looked for (`C:\Users\<user>\Documents` is depth 3).
const MAX_DEPTH: u32 = 3;
/// Zones kept in the page, largest first.
pub const MAX_ZONES: usize = 12;

/// A protected folder or file of the tree with its size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProtectedZoneDto {
    pub node_id: NodeId,
    /// Last component of the path, as found on disk.
    pub name: String,
    pub path: String,
    /// Friendly name in Spanish and English for the well-known zones («Carpeta de Windows»).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_es: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_en: Option<String>,
    pub on_disk: u64,
    pub logical: u64,
    pub is_dir: bool,
}

/// Friendly names `(es, en)` by the lower-cased last component.
fn friendly(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name.to_lowercase().as_str() {
        "windows" => ("Carpeta de Windows", "Windows folder"),
        "program files" => ("Archivos de programa", "Program Files"),
        "program files (x86)" => ("Archivos de programa (x86)", "Program Files (x86)"),
        "windowsapps" => ("Aplicaciones de la Tienda", "Store apps"),
        "recovery" => ("Recuperación del sistema", "System recovery"),
        "boot" => ("Arranque de Windows", "Windows boot files"),
        "system volume information" => ("Puntos de restauración", "Restore points"),
        "$recycle.bin" => ("Papelera de reciclaje", "Recycle Bin"),
        "pagefile.sys" => ("Archivo de paginación", "Paging file"),
        "hiberfil.sys" => ("Archivo de hibernación", "Hibernation file"),
        "swapfile.sys" => ("Archivo de intercambio", "Swap file"),
        "documents" => ("Documentos", "Documents"),
        "desktop" => ("Escritorio", "Desktop"),
        "pictures" => ("Imágenes", "Pictures"),
        "videos" => ("Vídeos", "Videos"),
        "music" => ("Música", "Music"),
        "package cache" => ("Caché de instaladores", "Installer cache"),
        _ => return None,
    })
}

/// The outermost protected nodes within [`MAX_DEPTH`] levels of the root, largest first and capped
/// at [`MAX_ZONES`]. A protected node is never entered: its children are part of it.
#[must_use]
pub fn measure(tree: &Tree, protected: &ProtectedSet) -> Vec<ProtectedZoneDto> {
    let mut zones = Vec::new();
    let mut level = vec![ROOT];
    for depth in 1..=MAX_DEPTH {
        let mut next = Vec::new();
        for parent in level {
            for child in tree.children(parent) {
                let path = tree.path(child);
                if protected.is_protected(&path) {
                    if tree.on_disk(child) > 0 {
                        zones.push(zone(tree, child, path));
                    }
                } else if depth < MAX_DEPTH && tree.is_dir(child) {
                    next.push(child);
                }
            }
        }
        level = next;
    }
    zones.sort_by(|a, b| b.on_disk.cmp(&a.on_disk).then_with(|| a.path.cmp(&b.path)));
    zones.truncate(MAX_ZONES);
    zones
}

fn zone(tree: &Tree, id: NodeId, path: String) -> ProtectedZoneDto {
    let name = tree.name_lossy(id);
    let known = friendly(&name);
    ProtectedZoneDto {
        node_id: id,
        name,
        path,
        name_es: known.map(|(es, _)| es.to_owned()),
        name_en: known.map(|(_, en)| en.to_owned()),
        on_disk: tree.on_disk(id),
        logical: tree.logical(id),
        is_dir: tree.is_dir(id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn well_known_names_are_translated_and_the_rest_are_not() {
        assert_eq!(
            friendly("WINDOWS"),
            Some(("Carpeta de Windows", "Windows folder"))
        );
        assert_eq!(friendly("Documents").map(|n| n.1), Some("Documents"));
        assert_eq!(friendly("Juegos"), None);
    }
}
