use crate::config::Config;
use crate::theme::{self, Palette};
use cosmic::app::Core;
use cosmic::cosmic_config::{self, CosmicConfigEntry};
use cosmic::iced::futures::{SinkExt, channel::mpsc};
use cosmic::iced::{Length, Rectangle, Subscription, window};
use cosmic::surface;
use cosmic::widget::{self, container, space, text};
use cosmic::{Element, Task};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

pub struct AppModel {
    core: Core,
    popup: Option<window::Id>,
    config: Config,
    palette: Option<Palette>,
    busy: bool,
    pending: bool,
    settings_rev: u64,
    current: Option<PathBuf>,
    wallpapers: Vec<PathBuf>,
    thumbs: HashMap<PathBuf, cosmic::widget::image::Handle>,
}

#[derive(Clone, Debug)]
pub enum Message {
    Tick,
    TogglePopup,
    PopupClosed(window::Id),
    ToggleEnabled(bool),
    SetContrast(f32),
    SetVibrancy(f32),
    ApplyDebounced(u64),
    SelectWallpaper(PathBuf),
    Thumb {
        path: PathBuf,
        handle: cosmic::widget::image::Handle,
    },
    Generated {
        path: String,
        apply: bool,
        result: Result<Palette, String>,
    },
    Surface(surface::Action<Message>),
}

impl AppModel {
    fn save(&self) {
        if let Ok(ctx) = cosmic_config::Config::new(super::APP_ID, Config::VERSION) {
            let _ = self.config.write_entry(&ctx);
        }
    }

    fn load_wallpapers(&mut self) {
        self.wallpapers = theme::wallpaper_list();
        self.thumbs
            .retain(|path, _| self.wallpapers.contains(path));
    }

    fn debounce(&mut self) -> Task<cosmic::Action<Message>> {
        self.settings_rev = self.settings_rev.wrapping_add(1);
        let rev = self.settings_rev;
        cosmic::task::future(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            Message::ApplyDebounced(rev)
        })
        .map(cosmic::Action::App)
    }

    fn regenerate(&mut self) -> Task<cosmic::Action<Message>> {
        if self.busy {
            self.pending = true;
            return Task::none();
        }
        match theme::current_wallpaper() {
            Some(path) => {
                self.current = Some(path.clone());
                self.start(path, true)
            }
            None => Task::none(),
        }
    }

    fn start(&mut self, path: PathBuf, apply: bool) -> Task<cosmic::Action<Message>> {
        self.busy = true;
        let path_string = path.to_string_lossy().into_owned();
        let contrast = self.config.contrast;
        let vibrancy = self.config.vibrancy;
        cosmic::task::future(async move {
            let result = theme::generate(&path, apply, contrast, vibrancy);
            Message::Generated {
                path: path_string,
                apply,
                result,
            }
        })
        .map(cosmic::Action::App)
    }
}

impl cosmic::Application for AppModel {
    type Message = Message;
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    const APP_ID: &'static str = super::APP_ID;

    fn init(core: Core, _flags: Self::Flags) -> (Self, Task<cosmic::Action<Message>>) {
        let config = cosmic_config::Config::new(Self::APP_ID, Config::VERSION)
            .map(|ctx| Config::get_entry(&ctx).unwrap_or_else(|(_, config)| config))
            .unwrap_or_default();
        let current = theme::current_wallpaper();
        let mut app = Self {
            core,
            popup: None,
            config,
            palette: None,
            busy: false,
            pending: false,
            settings_rev: 0,
            current: current.clone(),
            wallpapers: Vec::new(),
            thumbs: HashMap::new(),
        };
        let task = match current {
            Some(path) => {
                let apply =
                    app.config.enabled && path.to_string_lossy() != app.config.wallpaper;
                app.start(path, apply)
            }
            None => Task::none(),
        };
        (app, task)
    }

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![Subscription::run(|| {
            cosmic::iced::stream::channel(4, |mut output: mpsc::Sender<Message>| async move {
                let mut timer = tokio::time::interval(Duration::from_secs(2));
                loop {
                    timer.tick().await;
                    if output.send(Message::Tick).await.is_err() {
                        break;
                    }
                }
            })
        })];
        if self.popup.is_some() && !self.wallpapers.is_empty() {
            subs.push(Subscription::run_with(
                self.wallpapers.clone(),
                load_thumbs,
            ));
        }
        Subscription::batch(subs)
    }

    fn update(&mut self, message: Message) -> Task<cosmic::Action<Message>> {
        match message {
            Message::Tick => {
                self.current = theme::current_wallpaper();
                if self.config.enabled
                    && !self.busy
                    && let Some(path) = &self.current
                    && path.to_string_lossy() != self.config.wallpaper
                {
                    return self.start(path.clone(), true);
                }
                Task::none()
            }
            Message::TogglePopup => {
                if let Some(id) = self.popup.take() {
                    return cosmic::task::message(cosmic::Action::Surface(
                        surface::action::destroy_popup(id),
                    ));
                }
                Task::none()
            }
            Message::PopupClosed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                }
                Task::none()
            }
            Message::ToggleEnabled(enabled) => {
                self.config.enabled = enabled;
                self.save();
                if enabled
                    && !self.busy
                    && let Some(path) = theme::current_wallpaper()
                    && path.to_string_lossy() != self.config.wallpaper
                {
                    return self.start(path, true);
                }
                Task::none()
            }
            Message::SetContrast(value) => {
                if (self.config.contrast - value).abs() > f32::EPSILON {
                    self.config.contrast = value.clamp(0.0, 1.0);
                    return self.debounce();
                }
                Task::none()
            }
            Message::SetVibrancy(value) => {
                if (self.config.vibrancy - value).abs() > f32::EPSILON {
                    self.config.vibrancy = value.clamp(0.0, 1.0);
                    return self.debounce();
                }
                Task::none()
            }
            Message::ApplyDebounced(rev) => {
                if rev == self.settings_rev {
                    self.save();
                    return self.regenerate();
                }
                Task::none()
            }
            Message::Thumb { path, handle } => {
                self.thumbs.insert(path, handle);
                Task::none()
            }
            Message::SelectWallpaper(path) => {
                if self.busy {
                    return Task::none();
                }
                if let Err(err) = theme::set_wallpaper(&path) {
                    eprintln!("Failed to set wallpaper: {err}");
                    return Task::none();
                }
                self.current = Some(path.clone());
                self.start(path, true)
            }
            Message::Generated {
                path,
                apply,
                result,
            } => {
                self.busy = false;
                match result {
                    Ok(palette) => {
                        if apply {
                            self.config.wallpaper = path;
                            self.save();
                        }
                        self.palette = Some(palette);
                    }
                    Err(err) => eprintln!("Generation failed: {err}"),
                }
                if self.pending {
                    self.pending = false;
                    return self.regenerate();
                }
                Task::none()
            }
            Message::Surface(action) => {
                cosmic::task::message(cosmic::Action::Surface(action))
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let popup = self.popup;
        let button = self
            .core
            .applet
            .icon_button("applications-graphics-symbolic")
            .on_press_with_rectangle(move |offset, bounds| {
                if popup.is_some() {
                    Message::TogglePopup
                } else {
                    let anchor = Rectangle {
                        x: (bounds.x - offset.x) as i32,
                        y: (bounds.y - offset.y) as i32,
                        width: bounds.width as i32,
                        height: bounds.height as i32,
                    };
                    Message::Surface(surface::action::app_popup::<Self>(
                        |_| Default::default(),
                        move |app: &mut Self| {
                            let new_id = window::Id::unique();
                            app.load_wallpapers();
                            app.popup = Some(new_id);
                            let mut settings = app.core.applet.get_popup_settings(
                                app.core.main_window_id().unwrap(),
                                new_id,
                                None,
                                None,
                                None,
                            );
                            settings.positioner.anchor_rect = anchor;
                            settings
                        },
                        None,
                    ))
                }
            });
        Element::from(button)
    }

    fn view_window(&self, _id: window::Id) -> Element<'_, Message> {
        let mut list = widget::list_column().add(widget::settings::item(
            "Automatic from wallpaper",
            widget::toggler(self.config.enabled).on_toggle(Message::ToggleEnabled),
        ));
        list = list
            .add(widget::settings::item(
                format!("Contrast {:.2}", self.config.contrast),
                widget::slider(0.0..=1.0, self.config.contrast, Message::SetContrast)
                    .step(0.01_f32)
                    .width(Length::Fixed(180.0)),
            ))
            .add(widget::settings::item(
                format!("Vibrancy {:.2}", self.config.vibrancy),
                widget::slider(0.0..=1.0, self.config.vibrancy, Message::SetVibrancy)
                    .step(0.01_f32)
                    .width(Length::Fixed(180.0)),
            ));
        if !self.wallpapers.is_empty() {
            list = list
                .add(section_header("Wallpapers"))
                .add(wallpaper_grid(
                    &self.wallpapers,
                    &self.thumbs,
                    self.current.as_deref(),
                    self.busy,
                ));
        }
        if let Some(palette) = &self.palette {
            list = list
                .add(section_header("Palette preview"))
                .add(swatches(palette));
        }
        self.core.applet.popup_container(list).into()
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

fn section_header(title: &'static str) -> Element<'static, Message> {
    container(text::body(title))
        .padding([4, 0])
        .width(Length::Fill)
        .into()
}

fn swatches(palette: &Palette) -> Element<'static, Message> {
    let children: Vec<Element<'static, Message>> = palette
        .colors
        .iter()
        .map(|color| swatch(cosmic::iced::Color::from_rgb(color.red, color.green, color.blue)))
        .collect();
    let row = cosmic::iced::widget::Row::with_children(children)
        .spacing(6)
        .padding([4, 0]);
    Element::from(row)
}

fn swatch(color: cosmic::iced::Color) -> Element<'static, Message> {
    container(
        space::horizontal()
            .width(Length::Fixed(28.0))
            .height(Length::Fixed(28.0)),
    )
    .class(cosmic::theme::Container::custom(move |_| {
        widget::container::Style {
            snap: true,
            background: Some(cosmic::iced::core::Background::Color(color)),
            border: cosmic::iced::core::Border {
                radius: cosmic::iced::Radius::from(6.0),
                ..Default::default()
            },
            ..Default::default()
        }
    }))
    .into()
}

fn load_thumbs(paths: &Vec<PathBuf>) -> impl cosmic::iced::futures::Stream<Item = Message> + use<> {
    let paths = paths.clone();
    cosmic::iced::stream::channel(16, move |mut output: mpsc::Sender<Message>| async move {
        for path in paths {
            let source = path.clone();
            let handle = tokio::task::spawn_blocking(move || {
                let image = image::open(&source).ok()?.thumbnail(192, 120).into_rgba8();
                Some(cosmic::widget::image::Handle::from_rgba(
                    image.width(),
                    image.height(),
                    image.into_raw(),
                ))
            })
            .await
            .ok()
            .flatten();
            if let Some(handle) = handle
                && output.send(Message::Thumb { path, handle }).await.is_err()
            {
                break;
            }
        }
    })
}

fn wallpaper_grid(
    wallpapers: &[PathBuf],
    thumbs: &HashMap<PathBuf, cosmic::widget::image::Handle>,
    current: Option<&std::path::Path>,
    busy: bool,
) -> Element<'static, Message> {
    let mut rows: Vec<Element<'static, Message>> = Vec::new();
    for chunk in wallpapers.chunks(3) {
        let mut cells: Vec<Element<'static, Message>> = Vec::new();
        for path in chunk {
            let selected = current == Some(path.as_path());
            let content: Element<'static, Message> = match thumbs.get(path) {
                Some(handle) => widget::image(handle.clone())
                    .width(Length::Fixed(78.0))
                    .height(Length::Fixed(44.0))
                    .content_fit(cosmic::iced::ContentFit::Contain)
                    .border_radius(6.0)
                    .into(),
                None => container(
                    space::horizontal()
                        .width(Length::Fixed(78.0))
                        .height(Length::Fixed(44.0)),
                )
                .class(cosmic::theme::Container::custom(|theme| {
                    widget::container::Style {
                        snap: true,
                        background: Some(cosmic::iced::core::Background::Color(
                            theme.cosmic().bg_component_color().into(),
                        )),
                        border: cosmic::iced::core::Border {
                            radius: cosmic::iced::Radius::from(6.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                }))
                .into(),
            };
            let thumb = container(content)
                .padding(3)
                .class(cosmic::theme::Container::custom(move |theme| {
                    widget::container::Style {
                        snap: true,
                        background: Some(cosmic::iced::core::Background::Color(
                            theme.cosmic().bg_component_color().into(),
                        )),
                        border: cosmic::iced::core::Border {
                            color: if selected {
                                theme.cosmic().accent_color().into()
                            } else {
                                theme.cosmic().bg_divider().into()
                            },
                            width: if selected { 2.0 } else { 1.0 },
                            radius: cosmic::iced::Radius::from(10.0),
                        },
                        ..Default::default()
                    }
                }));
            let button = widget::button::custom(thumb)
                .class(cosmic::theme::Button::Transparent)
                .padding(0)
                .on_press_maybe((!busy).then(|| Message::SelectWallpaper(path.clone())));
            cells.push(button.into());
        }
        rows.push(
            cosmic::iced::widget::Row::with_children(cells)
                .spacing(6)
                .into(),
        );
    }
    let column = cosmic::iced::widget::Column::with_children(rows).spacing(6);
    container(
        widget::scrollable::vertical(column)
            .spacing(6.0)
            .height(Length::Fixed(300.0)),
    )
    .padding([4, 0])
    .width(Length::Fill)
    .into()
}
