pub mod app;
pub mod builder;
pub mod full_tex;
pub mod git;
pub mod icons;
pub mod outline;
pub mod pdf;
pub mod starter;
pub mod synctex;
pub mod syntax;
pub mod theme;
pub mod ui_git;
pub mod workspace;

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
