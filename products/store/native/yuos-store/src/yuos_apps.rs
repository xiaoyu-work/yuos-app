use std::sync::Arc;

use cosmic::{Element, iced::Length, widget};
use serde::Deserialize;
use serde_json::json;

use crate::{App, AppId, AppInfo, Message, OperationKind, backend::BackendName, fl};

pub(crate) const SOURCE_ID: &str = "yuos-apps";

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Catalog {
    pub apps: Vec<Release>,
    pub checked_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Release {
    pub id: String,
    pub name: String,
    pub description: String,
    pub package: String,
    pub released: String,
    pub installed: Option<String>,
    pub update: bool,
}

pub(crate) fn load() -> Result<Catalog, String> {
    let value = crate::product::query("store", json!({})).map_err(|error| error.to_string())?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

/// Refresh APT indexes and the Yu App catalog through Root, then reload.
pub(crate) fn refresh_and_load() -> Result<Catalog, String> {
    if let Err(error) = crate::product::query("refresh", json!({})) {
        log::warn!("Yu OS source refresh failed: {error}");
    }
    load()
}

impl App {
    pub(crate) fn source_check_button(&self) -> Element<'_, Message> {
        crate::glass::pill_button(
            if self.refreshing_sources {
                fl!("checking-for-updates")
            } else {
                fl!("check-for-updates")
            },
            crate::glass::Pill::Plain,
            (!self.refreshing_sources && self.pending_operations.is_empty())
                .then_some(Message::CheckUpdates),
        )
    }

    pub(crate) fn yuos_apps_view(&self, updates: bool) -> Element<'_, Message> {
        let mut column = widget::column::with_capacity(4).width(Length::Fill);
        if let Some(result) = &self.yuos_catalog {
            match result {
                Ok(catalog) => {
                    let query = if !updates && self.search_active {
                        self.search_input.trim().to_lowercase()
                    } else {
                        String::new()
                    };
                    let mut shown = std::collections::HashSet::new();
                    let mut rows = catalog
                        .apps
                        .iter()
                        .filter(|app| !updates || app.update)
                        .filter(|app| {
                            query.is_empty()
                                || app.name.to_lowercase().contains(&query)
                                || app.id.contains(&query)
                        })
                        .collect::<Vec<_>>();
                    rows.sort_by(|left, right| {
                        crate::LANGUAGE_SORTER.compare(&left.name, &right.name)
                    });
                    if rows.is_empty() {
                        return column
                            .push(widget::text::body(if updates {
                                fl!("yuos-no-updates")
                            } else if query.is_empty() {
                                fl!("yuos-no-apps")
                            } else {
                                fl!("no-results", search = self.search_input.trim())
                            }))
                            .into();
                    }
                    if !updates && query.is_empty() {
                        column = column.push(
                            widget::container(
                                widget::row::with_children(vec![
                                    widget::text::body(fl!("yuos-apps"))
                                        .size(42)
                                        .font(cosmic::font::semibold())
                                        .width(Length::Fill)
                                        .into(),
                                    widget::icon::from_name("com.yuos.Store").size(140).into(),
                                ])
                                .spacing(24)
                                .align_y(cosmic::iced::Alignment::Center),
                            )
                            .width(Length::Fill)
                            .padding(36)
                            .height(Length::Fixed(250.0))
                            .class(crate::glass::banner_class()),
                        );
                        column = column.push(widget::space::vertical().height(24));
                    }
                    let width = self.size.get().map_or(900, |size| size.width as usize)
                        .saturating_sub(80);
                    let metrics = crate::search::GridMetrics::new(width, 350, 28);
                    let mut grid = widget::grid().column_spacing(metrics.column_spacing);
                    let mut col = 0;
                    for app in rows {
                        if updates && !shown.insert(&app.package) {
                            continue;
                        }
                        let status = match &app.installed {
                            Some(current) if current == &app.released => {
                                fl!("yuos-installed", version = current.as_str())
                            }
                            Some(current) => fl!(
                                "yuos-version-pair",
                                current = current.as_str(),
                                available = app.released.as_str()
                            ),
                            None => fl!("yuos-release", version = app.released.as_str()),
                        };
                        let app_id = AppId::new(&app.id);
                        let info = Arc::new(AppInfo {
                            source_id: SOURCE_ID.into(),
                            source_name: fl!("yuos-apps"),
                            name: app.name.clone(),
                            pkgnames: vec![app.package.clone()],
                            releases: vec![crate::app_info::AppRelease {
                                version: app.released.clone(),
                                timestamp: None,
                                description: None,
                                url: None,
                            }],
                            ..AppInfo::default()
                        });
                        let request_status =
                            self.package_request_status(BackendName::Packagekit, &app_id, &info);
                        let busy = matches!(request_status, Some((_, true)));
                        let mut row = widget::row::with_capacity(3)
                            .spacing(14)
                            .padding([18, 0])
                            .align_y(cosmic::iced::Alignment::Center);
                        row = row.push(
                            widget::container(
                                widget::text::body(
                                    app.name.chars().next().unwrap_or(' ').to_uppercase().to_string(),
                                )
                                .size(28),
                            )
                            .center_x(56)
                            .center_y(56)
                            .class(cosmic::theme::Container::custom(crate::glass::ask_tile)),
                        );
                        row = row.push(
                            widget::column::with_capacity(3)
                                .spacing(2)
                                .width(Length::Fill)
                                .push(
                                    widget::text::body(app.name.as_str())
                                        .font(cosmic::font::semibold()),
                                )
                                .push(
                                    widget::text::body(app.description.as_str())
                                        .size(12)
                                        .class(crate::glass::secondary_text()),
                                )
                                .push(
                                    widget::text::body(status)
                                        .size(12)
                                        .class(crate::glass::tertiary_text()),
                                ),
                        );
                        if let Some((request_status, _)) = request_status {
                            row = row.push(App::package_status_link(request_status));
                        }
                        if !busy && (app.installed.is_none() || app.update) {
                            let (label, kind) = if app.update {
                                (fl!("update"), OperationKind::Update)
                            } else {
                                (fl!("install"), OperationKind::Install)
                            };
                            row = row.push(crate::glass::pill_button(
                                label,
                                crate::glass::Pill::Accent,
                                Some(Message::Operation(
                                    kind,
                                    BackendName::Packagekit,
                                    app_id,
                                    info,
                                )),
                            ));
                        }
                        if col >= metrics.cols {
                            grid = grid.insert_row();
                            col = 0;
                        }
                        grid = grid.push(
                            widget::column::with_children(vec![
                                row.into(),
                                crate::glass::hairline(),
                            ])
                            .width(Length::Fixed(metrics.item_width as f32)),
                        );
                        col += 1;
                    }
                    column = column.push(grid);
                }
                Err(error) => {
                    column = column.push(widget::text::body(fl!(
                        "yuos-catalog-unavailable",
                        error = error.as_str()
                    )));
                }
            }
        } else {
            column = column.push(widget::text::body(fl!("yuos-catalog-loading")));
        }
        column.into()
    }
}
