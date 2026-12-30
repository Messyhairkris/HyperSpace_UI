//! L6: the egui editor.
//!
//! A thin front end over [`hs_engine::Session`]: every change it makes is an engine command, so
//! what the UI can do, the Message Box, `stack-cli` and MCP agents can do too. Layout:
//!
//! - top: File menu, Edit / Browse, card / background layer, undo and redo, new card;
//! - left: the card sorter (each card between the bands of its plan and its logic, sections, drag to
//!   reorder) over the list of what is on the card, front-most first; then the tool rail (frame, select, shapes, pen, text, image, prebuilt controls);
//! - centre: the card canvas, a workspace round the card that pans and zooms (draw, select,
//!   move, resize, turn, nudge, edit a path's points in Edit mode; use in Browse mode);
//! - right: the panel of the layer worked on: the design's inspector (properties, style, Auto Layout;
//!   or the card's settings), the plan's or the logic's;
//! - floating: the Message Box, a command line into the engine.

mod app;
#[cfg(test)]
mod ask_tests;
mod asking;
mod autosave;
mod band;
#[cfg(test)]
mod band_tests;
mod browse;
mod canvas;
mod check;
mod components_ui;
mod connections;
mod errands;
#[cfg(test)]
#[cfg(windows)]
mod connection_tests;
mod dialogs;
#[cfg(test)]
mod do_tests;
mod each_row;
mod examples;
mod finder;
mod fonts;
mod formulas;
#[cfg(test)]
mod hand;
mod images;
mod inspector;
mod intake;
mod keep;
mod layers;
mod libraries;
mod logic;
mod logic_panel;
mod look;
mod map_ui;
mod media;
mod message_box;
mod needs;
#[cfg(test)]
mod note_tests;
mod notes;
mod outline;
mod paint;
#[cfg(test)]
mod panel_tests;
mod pen;
mod permissions;
#[cfg(test)]
mod photo_tests;
pub mod photos;
#[cfg(test)]
mod plan_tests;
mod plan_ui;
pub mod printed;
mod program;
mod roles_ui;
mod screens;
mod sections;
mod settings;
mod sheet;
mod sign_in;
pub mod snapshot;
mod sorter;
mod sources;
mod start;
#[cfg(test)]
mod start_tests;
mod surroundings;
pub mod theme;
mod tokens_ui;
#[cfg(test)]
mod tool_tests;
mod tools;
mod tries;
mod turn;
mod versions;
mod viewport;
mod watches;
mod windows_ui;
mod words;

pub use app::EditorApp;
pub use keep::Keeper;
pub use message_box::run_message;

/// Opens the editor window on `session` and runs until it closes.
#[cfg(not(target_arch = "wasm32"))]
pub fn run(session: hs_engine::Session) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("HyperSpace")
            .with_icon(permissions::icon(false))
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([800.0, 500.0]),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "HyperSpace",
        options,
        Box::new(|cc| {
            let mut app = EditorApp::new(&cc.egui_ctx, session);
            app.settings = settings::Settings::at(autosave::data_folder().join("editor.json"));
            app.start.on = true;
            Ok(Box::new(app))
        }),
    )
}

/// Takes the pictures a photo plan asks for (crate::photos), then closes. Nothing is saved.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_photos(session: hs_engine::Session, plan: photos::Plan, base: std::path::PathBuf) -> eframe::Result {
    let [w, h] = plan.window_size();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("HyperSpace photos").with_inner_size([w, h]).with_resizable(false),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "HyperSpace photos",
        options,
        Box::new(move |cc| {
            let mut app = EditorApp::new(&cc.egui_ctx, session);
            app.ask_permissions = false;
            app.check_recovery = false;
            app.photos = Some(photos::Photos::new(plan, base));
            Ok(Box::new(app))
        }),
    )
}

/// The player as an app any eframe runner can show (the web player uses it): Browse mode only,
/// the card fitted to the window.
pub fn player_app(ctx: &egui::Context, session: hs_engine::Session) -> EditorApp {
    let mut app = EditorApp::new(ctx, session);
    app.player = true;
    app.ask_permissions = false;
    app.check_recovery = false;
    app
}

/// Runs `session` as an app (the player): one window the size of a card, Browse mode only.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_player(session: hs_engine::Session) -> eframe::Result {
    let size = session.stack().card_size;
    let title = session.stack().name.clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title.clone())
            .with_icon(permissions::icon(session.stack().works_with_computer))
            .with_inner_size([size.width as f32, size.height as f32])
            .with_min_inner_size([200.0, 150.0]),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        &title,
        options,
        Box::new(|cc| {
            let mut app = EditorApp::new(&cc.egui_ctx, session);
            app.player = true;
            Ok(Box::new(app))
        }),
    )
}
