//! Unidades lógicas y montajes del sistema en Linux.
//!
//! Se combinan las raíces habituales (`/`, `$HOME`, `/mnt`, `/media`,
//! `/run/media`) con los montajes reales de `/proc/mounts`, filtrando los
//! sistemas de archivos pseudo y las rutas internas del sistema, y se
//! deduplica conservando el orden. El parseo es puro y se prueba con entradas
//! inyectadas; solo la lectura de disco depende del host.
//!
//! Este módulo solo se compila en Linux (y sus tests solo corren allí).

use std::{
    ffi::OsString,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
};

/// true para los sistemas de archivos que no son espacios de usuario.
fn is_pseudo_filesystem(fstype: &str) -> bool {
    matches!(
        fstype,
        "proc"
            | "sysfs"
            | "devtmpfs"
            | "devpts"
            | "tmpfs"
            | "cgroup"
            | "cgroup2"
            | "pstore"
            | "bpf"
            | "tracefs"
            | "debugfs"
            | "securityfs"
            | "fusectl"
            | "configfs"
            | "mqueue"
            | "hugetlbfs"
            | "autofs"
            | "rpc_pipefs"
            | "binfmt_misc"
            | "nsfs"
            | "squashfs"
    )
}

/// true para montajes internos que el usuario no elige como carpeta.
fn is_hidden_mount(point: &Path) -> bool {
    let point = point.to_string_lossy();
    point.starts_with("/proc")
        || point.starts_with("/sys")
        || point.starts_with("/dev")
        || (point.starts_with("/run") && !point.starts_with("/run/media"))
        || point.starts_with("/snap")
        || point.starts_with("/var/lib/docker")
        || point.starts_with("/var/lib/containers")
}

/// Deshace los escapes octales de `/proc/mounts` (`\040` espacio, `\134`
/// barra invertida...).
fn unescape_mount(field: &str) -> PathBuf {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\\'
            && index + 3 < bytes.len()
            && bytes[index + 1..index + 4]
                .iter()
                .all(|byte| (b'0'..=b'7').contains(byte))
        {
            let value = bytes[index + 1..index + 4]
                .iter()
                .fold(0u16, |acc, byte| acc * 8 + u16::from(byte - b'0'));
            out.push(value as u8);
            index += 4;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    PathBuf::from(OsString::from_vec(out))
}

/// Puntos de montaje visibles de un contenido de `/proc/mounts`.
fn visible_mounts(mounts: &str) -> Vec<PathBuf> {
    mounts
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let _device = fields.next()?;
            let mount = fields.next()?;
            let fstype = fields.next()?;
            if is_pseudo_filesystem(fstype) {
                return None;
            }
            let point = unescape_mount(mount);
            (!is_hidden_mount(&point)).then_some(point)
        })
        .collect()
}

/// Filtra las rutas que existen y quita duplicados conservando el orden.
fn existing_roots(
    candidates: impl IntoIterator<Item = PathBuf>,
    exists: impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for candidate in candidates {
        if exists(&candidate) && !roots.contains(&candidate) {
            roots.push(candidate);
        }
    }
    roots
}

/// Raíces del sistema de archivos que el usuario puede elegir como carpeta.
///
/// La raíz siempre existe en POSIX; el hogar y los directorios de montaje se
/// incluyen solo si están en disco. Si `/proc/mounts` no se puede leer, quedan
/// las raíces habituales.
pub fn logical_drives() -> Vec<PathBuf> {
    let mut candidates = vec![PathBuf::from("/")];
    if let Some(home) = std::env::var_os("HOME").filter(|home| !home.is_empty()) {
        candidates.push(PathBuf::from(home));
    }
    candidates.extend(["/mnt", "/media", "/run/media"].map(PathBuf::from));
    if let Ok(mounts) = std::fs::read_to_string("/proc/mounts") {
        candidates.extend(visible_mounts(&mounts));
    }
    existing_roots(candidates, |path| path.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOUNTS: &str = "\
/dev/sda2 / ext4 rw,relatime 0 0
/dev/sda3 /home ext4 rw,relatime 0 0
proc /proc proc rw,nosuid 0 0
sysfs /sys sysfs rw 0 0
devtmpfs /dev devtmpfs rw 0 0
tmpfs /run/user/1000 tmpfs rw 0 0
tmpfs /run tmpfs rw 0 0
/dev/sdb1 /run/media/ana/USB\\040disk vfat rw 0 0
/dev/sr0 /media/ana/CDROM iso9660 ro 0 0
/dev/sdc1 /mnt/data ext4 rw 0 0
/dev/loop0 /snap/core/1 squashfs ro 0 0
";

    #[test]
    fn real_mounts_are_kept_and_internal_ones_dropped() {
        assert_eq!(
            visible_mounts(MOUNTS),
            vec![
                PathBuf::from("/"),
                PathBuf::from("/home"),
                PathBuf::from("/run/media/ana/USB disk"),
                PathBuf::from("/media/ana/CDROM"),
                PathBuf::from("/mnt/data"),
            ]
        );
    }

    #[test]
    fn octal_escapes_are_decoded() {
        assert_eq!(unescape_mount("/media/a b"), PathBuf::from("/media/a b"));
        assert_eq!(
            unescape_mount(r"/media/100\134x"),
            PathBuf::from(r"/media/100\x")
        );
        // Un escape incompleto se deja tal cual.
        assert_eq!(
            unescape_mount(r"/media/a\04"),
            PathBuf::from(r"/media/a\04")
        );
    }

    #[test]
    fn existing_roots_dedupe_and_keep_order() {
        let candidates = [
            PathBuf::from("/"),
            PathBuf::from("/home/ana"),
            PathBuf::from("/"),
            PathBuf::from("/no-existe"),
            PathBuf::from("/home/ana"),
        ];
        assert_eq!(
            existing_roots(candidates, |path| path != Path::new("/no-existe")),
            vec![PathBuf::from("/"), PathBuf::from("/home/ana")]
        );
    }

    #[test]
    fn the_root_always_exists_on_posix() {
        // logical_drives toca el disco real, pero la raíz nunca puede faltar.
        assert!(logical_drives().contains(&PathBuf::from("/")));
    }
}
