//! The kernel module that drives a GPU, read from sysfs (`spec/VQS-1.md`
//! section 10.3, member `execution.driver`).
//!
//! Two kernel drivers can drive the same card and give the same bytes, so a
//! run record names the one that was used. The answer is the module the card
//! is bound to: the PCI device's `driver` link in sysfs. These are not used:
//!
//! * `/proc/driver/nvidia/version`: it reads the same under both drivers;
//! * whether `/sys/module/nvidia` exists: a launcher may stage that folder
//!   without the card being bound to it.

use std::fs;
use std::path::Path;

/// The kernel module a GPU is bound to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Driver {
    /// Name of the module, for example `nvidia` or `nvidia_rs`.
    pub module: String,
    /// Contents of `module/<module>/version` in sysfs, trimmed; `None` if the
    /// file is missing or empty.
    pub version: Option<String>,
    /// Contents of `module/<module>/srcversion` in sysfs, trimmed; `None` if
    /// the file is missing or empty.
    pub srcversion: Option<String>,
}

impl Driver {
    /// The module that drives the PCI device `pci_bus_id`, looked up under
    /// `sysfs` (normally `/sys`).
    ///
    /// `pci_bus_id` is as `cuDeviceGetPCIBusId` or `nvidia-smi` print it:
    /// `0000:3B:00.0` or `00000000:3B:00.0`, in either case of hex digit.
    /// Returns `None` if the id is malformed, if the device has no driver
    /// link, or on any I/O error, which includes every system without
    /// sysfs. It never panics.
    #[must_use]
    pub fn of_gpu(sysfs: &Path, pci_bus_id: &str) -> Option<Driver> {
        let bdf = sysfs_bus_id(pci_bus_id)?;
        let link = fs::read_link(sysfs.join("bus/pci/devices").join(bdf).join("driver")).ok()?;
        // The link's last component is a single name: it cannot leave
        // `module/`.
        let module = link.file_name()?.to_str()?.to_owned();
        Some(Driver {
            version: module_attribute(sysfs, &module, "version"),
            srcversion: module_attribute(sysfs, &module, "srcversion"),
            module,
        })
    }
}

/// A text attribute of a module, trimmed; `None` if missing, empty or not
/// UTF-8.
fn module_attribute(sysfs: &Path, module: &str, attribute: &str) -> Option<String> {
    let text = fs::read_to_string(sysfs.join("module").join(module).join(attribute)).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// `domain:bus:device.function` as sysfs names a PCI device: lower-case hex,
/// at least 4 domain digits, 2 bus digits, 2 device digits and 1 function
/// digit (`0000:3b:00.0`). Accepts a 4-digit or an 8-digit domain
/// (`nvidia-smi`); a domain above `0xffff` keeps the digits it needs, as the
/// kernel prints it. `None` for anything else. The id is never used as a
/// path before it has been rebuilt from numbers, so it cannot name another
/// folder.
fn sysfs_bus_id(id: &str) -> Option<String> {
    let mut parts = id.split(':');
    let (domain, bus, rest) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let (device, function) = rest.split_once('.')?;

    let domain = hex(domain, &[4, 8])?;
    let bus = hex(bus, &[2])?;
    let device = hex(device, &[2])?;
    let function = hex(function, &[1])?;
    if bus > 0xff || device > 0x1f || function > 7 {
        return None;
    }
    Some(format!("{domain:04x}:{bus:02x}:{device:02x}.{function:x}"))
}

/// `digits` as a number if it is exactly one of `lengths` ASCII hex digits
/// (no sign, no space).
fn hex(digits: &str, lengths: &[usize]) -> Option<u32> {
    if !lengths.contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bus_ids_are_written_as_sysfs_names_them() {
        for id in [
            "0000:3b:00.0",
            "0000:3B:00.0",
            "00000000:3B:00.0",
            "00000000:3b:00.0",
        ] {
            assert_eq!(sysfs_bus_id(id).as_deref(), Some("0000:3b:00.0"), "{id}");
        }
        assert_eq!(
            sysfs_bus_id("0000:AF:1F.7").as_deref(),
            Some("0000:af:1f.7")
        );
        assert_eq!(
            sysfs_bus_id("0000:00:00.0").as_deref(),
            Some("0000:00:00.0")
        );
        // A domain above 0xffff is not shortened to its last 4 digits, which
        // would name another card.
        assert_eq!(
            sysfs_bus_id("00010000:3B:00.0").as_deref(),
            Some("10000:3b:00.0")
        );
    }

    #[test]
    fn malformed_bus_ids_are_rejected() {
        for id in [
            "",
            ":",
            "::",
            "3b:00.0",
            "0000:3b:00",
            "0000:3b:00.",
            "0000:3b:.0",
            "0000:3b:00.8",
            "0000:3b:20.0",
            "0000:3b:00.00",
            "0000:3b:0.0",
            "0000:3:00.0",
            "0000:3bb:00.0",
            "0000:3g:00.0",
            "0000:+b:00.0",
            "000:3b:00.0",
            "00000:3b:00.0",
            "000000000:3b:00.0",
            "0000:3b:00.0:0",
            "0000:3b:00:0",
            "0000:3b.00.0",
            " 0000:3b:00.0",
            "0000:3b:00.0 ",
            "0000:3b:00.0\n",
            "0000:3b:00.0\0",
            "0000:3b:00.0/..",
            "../../0000:3b:00.0",
            "0000:../:00.0",
            "\u{ff10}\u{ff10}\u{ff10}\u{ff10}:3b:00.0",
        ] {
            assert_eq!(sysfs_bus_id(id), None, "{id:?}");
        }
    }

    #[test]
    fn a_system_without_sysfs_has_no_driver() {
        let missing = Path::new("/this/folder/does/not/exist");
        assert_eq!(Driver::of_gpu(missing, "0000:3b:00.0"), None);
        assert_eq!(Driver::of_gpu(missing, "not a bus id"), None);
        assert_eq!(Driver::of_gpu(Path::new(""), "0000:3b:00.0"), None);
    }

    /// A fake sysfs tree needs symbolic links.
    #[cfg(unix)]
    mod fake_sysfs {
        use super::*;
        use std::os::unix::fs::symlink;
        use std::path::PathBuf;
        use std::sync::atomic::{AtomicUsize, Ordering};

        /// A temporary folder holding `sys/` (and a sibling `proc/`), removed
        /// when dropped.
        struct Fake {
            root: PathBuf,
        }

        impl Fake {
            fn new() -> Self {
                static NEXT: AtomicUsize = AtomicUsize::new(0);
                let root = std::env::temp_dir().join(format!(
                    "vikshep-driver-test-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                let _ = fs::remove_dir_all(&root);
                fs::create_dir_all(root.join("sys/bus/pci/devices")).unwrap();
                fs::create_dir_all(root.join("sys/bus/pci/drivers")).unwrap();
                fs::create_dir_all(root.join("sys/module")).unwrap();
                fs::create_dir_all(root.join("proc/driver/nvidia")).unwrap();
                Fake { root }
            }

            fn sys(&self) -> PathBuf {
                self.root.join("sys")
            }

            /// A card at `bdf` (sysfs spelling) bound to `module`, laid out
            /// as in the kernel: the entry under `bus/pci/devices` is itself
            /// a link, and its `driver` link is relative.
            fn card(&self, bdf: &str, module: &str) {
                let real = self
                    .root
                    .join("sys/devices/pci0000:00/0000:00:01.0")
                    .join(bdf);
                fs::create_dir_all(&real).unwrap();
                symlink(
                    format!("../../../devices/pci0000:00/0000:00:01.0/{bdf}"),
                    self.root.join("sys/bus/pci/devices").join(bdf),
                )
                .unwrap();
                fs::create_dir_all(self.root.join("sys/bus/pci/drivers").join(module)).unwrap();
                symlink(
                    format!("../../../bus/pci/drivers/{module}"),
                    real.join("driver"),
                )
                .unwrap();
            }

            /// `sys/module/<module>/<file>`.
            fn module_file(&self, module: &str, file: &str, text: &str) {
                let dir = self.root.join("sys/module").join(module);
                fs::create_dir_all(&dir).unwrap();
                fs::write(dir.join(file), text).unwrap();
            }
        }

        impl Drop for Fake {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.root);
            }
        }

        fn driver(module: &str, version: Option<&str>, srcversion: Option<&str>) -> Driver {
            Driver {
                module: module.into(),
                version: version.map(Into::into),
                srcversion: srcversion.map(Into::into),
            }
        }

        #[test]
        fn a_card_bound_to_nvidia() {
            let f = Fake::new();
            f.card("0000:3b:00.0", "nvidia");
            f.module_file("nvidia", "version", "550.54.15\n");
            f.module_file("nvidia", "srcversion", "0A1B2C3D4E5F\n");
            assert_eq!(
                Driver::of_gpu(&f.sys(), "0000:3b:00.0"),
                Some(driver("nvidia", Some("550.54.15"), Some("0A1B2C3D4E5F")))
            );
        }

        #[test]
        fn a_card_bound_to_nvidia_rs() {
            let f = Fake::new();
            f.card("0000:3b:00.0", "nvidia_rs");
            f.module_file("nvidia_rs", "version", "  0.3.1 \n\n");
            f.module_file("nvidia_rs", "srcversion", "FEDCBA987654321\n");
            assert_eq!(
                Driver::of_gpu(&f.sys(), "0000:3b:00.0"),
                Some(driver("nvidia_rs", Some("0.3.1"), Some("FEDCBA987654321")))
            );
        }

        #[test]
        fn bus_id_spellings_find_the_same_card() {
            let f = Fake::new();
            f.card("0000:3b:00.0", "nvidia");
            f.card("0000:af:00.0", "nvidia_rs");
            f.module_file("nvidia", "version", "550.54.15");
            f.module_file("nvidia_rs", "version", "0.3.1");
            for id in ["0000:3b:00.0", "0000:3B:00.0", "00000000:3B:00.0"] {
                let d = Driver::of_gpu(&f.sys(), id).unwrap();
                assert_eq!(d.module, "nvidia", "{id}");
                assert_eq!(d.version.as_deref(), Some("550.54.15"), "{id}");
            }
            for id in ["0000:AF:00.0", "00000000:af:00.0"] {
                assert_eq!(Driver::of_gpu(&f.sys(), id).unwrap().module, "nvidia_rs");
            }
        }

        #[test]
        fn a_missing_version_or_srcversion_is_none() {
            let f = Fake::new();
            f.card("0000:3b:00.0", "nvidia_rs");
            assert_eq!(
                Driver::of_gpu(&f.sys(), "0000:3b:00.0"),
                Some(driver("nvidia_rs", None, None))
            );
            f.module_file("nvidia_rs", "srcversion", "ABC\n");
            f.module_file("nvidia_rs", "version", " \n");
            assert_eq!(
                Driver::of_gpu(&f.sys(), "0000:3b:00.0"),
                Some(driver("nvidia_rs", None, Some("ABC")))
            );
        }

        #[test]
        fn no_driver_link_is_none() {
            let f = Fake::new();
            // A card with no driver bound, and a bus id with no card.
            let real = f.root.join("sys/devices/pci0000:00/0000:3b:00.0");
            fs::create_dir_all(&real).unwrap();
            symlink(
                "../../../devices/pci0000:00/0000:3b:00.0",
                f.sys().join("bus/pci/devices/0000:3b:00.0"),
            )
            .unwrap();
            f.module_file("nvidia", "version", "550.54.15");
            assert_eq!(Driver::of_gpu(&f.sys(), "0000:3b:00.0"), None);
            assert_eq!(Driver::of_gpu(&f.sys(), "0000:af:00.0"), None);
            // A `driver` that is a plain file, not a link.
            fs::write(real.join("driver"), "nvidia").unwrap();
            assert_eq!(Driver::of_gpu(&f.sys(), "0000:3b:00.0"), None);
        }

        #[test]
        fn a_malformed_bus_id_is_none_even_if_the_card_exists() {
            let f = Fake::new();
            f.card("0000:3b:00.0", "nvidia");
            for id in ["", "3b:00.0", "0000:3b:00.8", "0000:3b:00.0\n", "../.."] {
                assert_eq!(Driver::of_gpu(&f.sys(), id), None, "{id:?}");
            }
        }

        #[test]
        fn a_staged_nvidia_folder_does_not_name_the_driver() {
            // The launcher of the other driver stages `module/nvidia`, but
            // the card is bound to `nvidia_rs`.
            let f = Fake::new();
            f.card("0000:3b:00.0", "nvidia_rs");
            f.module_file("nvidia", "version", "550.54.15");
            f.module_file("nvidia", "srcversion", "STAGED");
            f.module_file("nvidia_rs", "version", "0.3.1");
            assert_eq!(
                Driver::of_gpu(&f.sys(), "0000:3b:00.0"),
                Some(driver("nvidia_rs", Some("0.3.1"), None))
            );
            // Nothing leaks from the staged folder into the missing fields.
            fs::remove_file(f.sys().join("module/nvidia_rs/version")).unwrap();
            assert_eq!(
                Driver::of_gpu(&f.sys(), "0000:3b:00.0"),
                Some(driver("nvidia_rs", None, None))
            );
        }

        #[test]
        fn the_proc_version_file_is_ignored() {
            let f = Fake::new();
            let text =
                "NVRM version: NVIDIA UNIX x86_64 Kernel Module  550.54.15  Tue Mar  5 2024\n";
            fs::write(f.root.join("proc/driver/nvidia/version"), text).unwrap();
            // Also where a caller that passes `/` as the root would find it.
            fs::create_dir_all(f.sys().join("proc/driver/nvidia")).unwrap();
            fs::write(f.sys().join("proc/driver/nvidia/version"), text).unwrap();
            f.card("0000:3b:00.0", "nvidia_rs");
            assert_eq!(
                Driver::of_gpu(&f.sys(), "0000:3b:00.0"),
                Some(driver("nvidia_rs", None, None))
            );
            // And without a card, the file does not make up a driver.
            assert_eq!(Driver::of_gpu(&f.sys(), "0000:af:00.0"), None);
        }
    }
}
