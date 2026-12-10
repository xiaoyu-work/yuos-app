// SPDX-License-Identifier: GPL-3.0-only

//! Video wallpaper trim dialog: a frame strip with draggable start and end handles.

use std::path::PathBuf;

use cosmic::Element;
use cosmic::iced::runtime::core::image::Handle as ImageHandle;
use cosmic::iced::widget::Stack;
use cosmic::iced::{Alignment, Background, Border, Color, ContentFit, Length, Point};
use cosmic::widget::{self, container, row};

use super::Message;

pub const FRAMES: usize = 10;
pub const FRAME_WIDTH: u32 = 480;
const WIDTH: f32 = 520.0;
const STRIP_HEIGHT: f32 = 56.0;
const HANDLE: f32 = 14.0;
const MIN_GAP: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Start,
    End,
}

pub struct Trim {
    pub path: PathBuf,
    pub duration: f64,
    pub frames: Vec<ImageHandle>,
    pub start: f64,
    pub end: f64,
    drag: Option<Edge>,
    cursor: f32,
}

impl Trim {
    pub fn new(
        path: PathBuf,
        duration: f64,
        frames: Vec<ImageHandle>,
        clip: Option<(f64, f64)>,
    ) -> Self {
        let min_gap = ((HANDLE * 2.0 / WIDTH) as f64 * duration)
            .max(MIN_GAP)
            .min(duration);
        let (start, end) = clip
            .filter(|(s, e)| *s >= 0.0 && *e <= duration && e - s >= min_gap)
            .unwrap_or((0.0, duration));
        Self {
            path,
            duration,
            frames,
            start,
            end,
            drag: None,
            cursor: 0.0,
        }
    }

    fn min_gap(&self) -> f64 {
        ((HANDLE * 2.0 / WIDTH) as f64 * self.duration)
            .max(MIN_GAP)
            .min(self.duration)
    }

    fn x(&self, t: f64) -> f32 {
        (t / self.duration) as f32 * WIDTH
    }

    fn time(&self, x: f32) -> f64 {
        (x.clamp(0.0, WIDTH) / WIDTH) as f64 * self.duration
    }

    pub fn press(&mut self) {
        let t = self.time(self.cursor);
        self.drag = Some(if (t - self.start).abs() <= (t - self.end).abs() {
            Edge::Start
        } else {
            Edge::End
        });
        self.apply();
    }

    pub fn release(&mut self) {
        self.drag = None;
    }

    pub fn moved(&mut self, point: Point) {
        self.cursor = point.x;
        self.apply();
    }

    fn apply(&mut self) {
        let t = self.time(self.cursor);
        let gap = self.min_gap();
        match self.drag {
            Some(Edge::Start) => self.start = t.min(self.end - gap).max(0.0),
            Some(Edge::End) => self.end = t.max(self.start + gap).min(self.duration),
            None => {}
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let accent: Color = cosmic::theme::active().cosmic().accent_color().into();
        let focus = if self.drag == Some(Edge::End) {
            self.end
        } else {
            self.start
        };
        let index = ((focus / self.duration * FRAMES as f64) as usize).min(self.frames.len() - 1);

        let preview = widget::image(self.frames[index].clone())
            .width(Length::Fixed(WIDTH))
            .height(Length::Fixed(WIDTH * 9.0 / 16.0))
            .content_fit(ContentFit::Cover)
            .border_radius([12.0; 4]);

        let strip = row::with_children(
            self.frames
                .iter()
                .map(|frame| {
                    widget::image(frame.clone())
                        .width(Length::Fixed(WIDTH / FRAMES as f32))
                        .height(Length::Fixed(STRIP_HEIGHT))
                        .content_fit(ContentFit::Cover)
                        .into()
                })
                .collect::<Vec<_>>(),
        );

        let dim = |width: Length| {
            container(widget::Space::new().width(width).height(Length::Fill)).class(
                cosmic::theme::Container::custom(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.55))),
                    ..Default::default()
                }),
            )
        };

        let handle = || {
            container(
                container(widget::Space::new().width(3.0).height(18.0)).class(
                    cosmic::theme::Container::custom(|_| container::Style {
                        background: Some(Background::Color(Color::WHITE)),
                        border: Border {
                            radius: 1.5.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                ),
            )
            .center(Length::Fixed(HANDLE))
            .height(Length::Fill)
            .class(cosmic::theme::Container::custom(move |_| {
                container::Style {
                    background: Some(Background::Color(accent)),
                    ..Default::default()
                }
            }))
        };

        let (sx, ex) = (self.x(self.start), self.x(self.end));
        let sel_w = (ex - sx).max(HANDLE * 2.0).min(WIDTH);
        let left_w = sx.clamp(0.0, WIDTH - sel_w);
        let right_w = (WIDTH - left_w - sel_w).max(0.0);
        let selection = container(
            row::with_children(vec![
                handle().into(),
                widget::Space::new().width(Length::Fill).into(),
                handle().into(),
            ])
            .height(Length::Fill),
        )
        .width(Length::Fixed(sel_w))
        .height(Length::Fill)
        .class(cosmic::theme::Container::custom(move |_| {
            container::Style {
                border: Border {
                    color: accent,
                    width: 3.0,
                    radius: 6.0.into(),
                },
                ..Default::default()
            }
        }));

        let overlay = row::with_children(vec![
            dim(Length::Fixed(left_w)).into(),
            selection.into(),
            dim(Length::Fixed(right_w)).into(),
        ])
        .height(Length::Fill);

        let strip = widget::mouse_area(
            container(Stack::with_children(vec![strip.into(), overlay.into()]))
                .width(Length::Fixed(WIDTH))
                .height(Length::Fixed(STRIP_HEIGHT)),
        )
        .on_move(Message::TrimMove)
        .on_press(Message::TrimPress)
        .on_release(Message::TrimRelease)
        .on_exit(Message::TrimRelease);

        widget::column::with_children(vec![
            preview.into(),
            strip.into(),
            widget::text::body(format!("{} – {}", clock(self.start), clock(self.end))).into(),
        ])
        .spacing(16)
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .into()
    }
}

fn clock(t: f64) -> String {
    let tenths = (t * 10.0).round() as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}
