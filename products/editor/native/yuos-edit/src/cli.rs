// SPDX-License-Identifier: GPL-3.0-only

use std::{
    ffi::{OsStr, OsString},
    path::PathBuf,
};

pub(super) fn parse<I>(argv: I, gui_launch: bool) -> Vec<PathBuf>
where
    I: IntoIterator<Item = OsString>,
{
    argv.into_iter()
        .enumerate()
        .filter_map(|(index, argument)| {
            if gui_launch && index == 1 && argument == OsStr::new("--gui") {
                None
            } else {
                Some(argument)
            }
        })
        .skip(1)
        .map(PathBuf::from)
        .collect()
}

#[cfg(test)]
mod tests {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/test/unit/cli.rs"));
}
