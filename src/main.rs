mod app;
mod config;
mod theme;

const APP_ID: &str = "com.darkfox.CosmicThemeGen";

fn main() -> cosmic::iced::Result {
    cosmic::applet::run::<app::AppModel>(())
}
