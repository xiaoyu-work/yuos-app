// SPDX-License-Identifier: GPL-3.0-only
//! File choosers through the desktop portal; `Ok(None)` means the user cancelled.

use cosmic::dialog::file_chooser::{self, FileFilter};
use url::Url;

fn chosen<T>(
    result: Result<T, file_chooser::Error>,
    url: impl FnOnce(T) -> Option<Url>,
) -> Result<Option<Url>, String> {
    match result {
        Ok(response) => Ok(url(response)),
        Err(file_chooser::Error::Cancelled) => Ok(None),
        Err(why) => Err(why.to_string()),
    }
}

pub async fn open_file(title: String, modal: bool) -> Result<Option<Url>, String> {
    let result = file_chooser::open::Dialog::new()
        .title(title)
        .modal(modal)
        .open_file()
        .await;
    chosen(result, |response| Some(response.url().clone()))
}

pub async fn open_theme(title: String, modal: bool) -> Result<Option<Url>, String> {
    let result = file_chooser::open::Dialog::new()
        .title(title)
        .modal(modal)
        .filter(FileFilter::glob(FileFilter::new("ron"), "*.ron"))
        .open_file()
        .await;
    chosen(result, |response| Some(response.url().clone()))
}

pub async fn open_folder(title: String, modal: bool) -> Result<Option<Url>, String> {
    let result = file_chooser::open::Dialog::new()
        .title(title)
        .modal(modal)
        .open_folder()
        .await;
    chosen(result, |response| Some(response.url().clone()))
}

pub async fn save_file(title: String, modal: bool, name: String) -> Result<Option<Url>, String> {
    let result = file_chooser::save::Dialog::new()
        .title(title)
        .modal(modal)
        .file_name(name)
        .save_file()
        .await;
    chosen(result, |response| response.url().cloned())
}
