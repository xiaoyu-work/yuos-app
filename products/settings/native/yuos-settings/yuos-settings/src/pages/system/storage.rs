// SPDX-License-Identifier: GPL-3.0-only

use crate::pages::extra::{Row, Spec};
use crate::shell_config;

pub struct Storage;

impl Spec for Storage {
    const ID: &'static str = "storage";
    const ICON: &'static str = "drive-harddisk-symbolic";

    fn title() -> String {
        fl!("storage")
    }

    fn description() -> String {
        fl!("storage-description")
    }

    fn rows() -> Vec<Row> {
        let mut rows = vec![Row::Heading(fl!("storage-disks"))];
        let df = shell_config::run(
            "df",
            &[
                "-h",
                "--output=source,target,size,used,avail,pcent",
                "-t", "ext4", "-t", "btrfs", "-t", "xfs", "-t", "vfat",
                "-t", "exfat", "-t", "ntfs3", "-t", "f2fs",
            ],
        )
        .unwrap_or_default();
        let mut seen = Vec::new();
        for line in df.lines().skip(1) {
            let [source, target, size, used, avail, percent] = line.split_whitespace().collect::<Vec<_>>()[..] else {
                continue;
            };
            if seen.contains(&source) {
                continue;
            }
            seen.push(source);
            rows.push(Row::info(
                target.to_owned(),
                fl!(
                    "storage-usage",
                    used = used,
                    size = size,
                    avail = avail,
                    percent = percent
                ),
            ));
        }
        let trash = dirs::data_dir()
            .unwrap_or_default()
            .join("Trash/files");
        let trash_size = shell_config::run("du", &["-sh", &trash.to_string_lossy()])
            .ok()
            .and_then(|out| out.split_whitespace().next().map(str::to_owned))
            .unwrap_or_else(|| "0".to_owned());
        rows.push(Row::Heading(fl!("storage-trash")));
        rows.push(Row::info(fl!("storage-trash-size"), trash_size));
        rows.push(Row::button(fl!("storage-empty-trash"), || {
            shell_config::run("gio", &["trash", "--empty"]).map(|_| fl!("storage-trash-emptied"))
        }));
        rows
    }
}

pub type Page = crate::pages::extra::Page<Storage>;
