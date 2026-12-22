//! Whether the NVIDIA card is asleep, and which programs have it open. The
//! driver puts it to sleep by itself once nothing does. Reading this does not
//! wake it.

use std::path::Path;

use crate::sysfs;

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NvidiaState {
    pub asleep: bool,
    /// Only this user's programs can be seen.
    pub held_by: Vec<String>,
}

fn is_nvidia_display(device: &Path) -> bool {
    sysfs::read_str(device.join("vendor")).as_deref() == Some("0x10de")
        && sysfs::read_str(device.join("class")).is_some_and(|class| class.starts_with("0x03"))
}

/// True for `/dev/nvidia0` and its siblings, not `/dev/nvidiactl`.
fn is_card_node(target: &Path) -> bool {
    let number = target.to_str().and_then(|path| path.strip_prefix("/dev/nvidia"));
    number.is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()))
}

fn holders() -> Vec<String> {
    let mut names = Vec::new();
    for process in sysfs::glob("/proc/*/fd") {
        let Ok(open_files) = std::fs::read_dir(&process) else { continue };
        let holds_card = open_files
            .flatten()
            .any(|file| std::fs::read_link(file.path()).is_ok_and(|target| is_card_node(&target)));
        if !holds_card {
            continue;
        }
        if let Some(name) = process.parent().and_then(|folder| sysfs::read_str(folder.join("comm"))) {
            names.push(name);
        }
    }
    names.sort();
    names.dedup();
    names
}

/// `None` when there is no NVIDIA card (switched off in the BIOS).
pub(crate) fn read_nvidia() -> Option<NvidiaState> {
    let devices = sysfs::glob("/sys/bus/pci/devices/*");
    let card = devices.iter().find(|device| is_nvidia_display(device))?;
    let asleep = sysfs::read_str(card.join("power/runtime_status")).as_deref() == Some("suspended");
    Some(NvidiaState { asleep, held_by: holders() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_numbered_nodes_keep_the_card_awake() {
        assert!(is_card_node(Path::new("/dev/nvidia0")));
        assert!(!is_card_node(Path::new("/dev/nvidiactl")));
        assert!(!is_card_node(Path::new("/dev/null")));
    }
}
