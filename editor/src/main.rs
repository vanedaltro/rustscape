//! An editor for rustscape models, as text and as a block diagram, for a
//! browser and for the desktop.

// Without this, Windows opens a console behind the window. Debug builds keep
// it for messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cad;
mod catalogue;
mod design;
#[cfg(test)]
mod desk;
mod diagram;
mod document;
mod engine;
#[cfg(not(target_family = "wasm"))]
mod examples;
mod faults;
mod fit;
mod form;
mod icons;
mod inputs;
mod model_tests;
mod motion;
#[cfg(target_family = "wasm")]
mod page;
mod paint;
mod palette;
mod parameters;
mod radio;
mod results;
mod runner;
mod save;
mod scape;
mod settings;
mod taking;
mod theme;
#[cfg(not(target_family = "wasm"))]
mod trial;
#[cfg(target_family = "wasm")]
mod web;
mod why;
mod window;
mod work;
mod zip;

use gpui::{
    App, AppContext as _, KeyBinding, Size, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use gpui_component::input::{ShowCompletions, ShowHover};
use gpui_component::{Root, Theme};

use window::{Run, Shell};

/// A browser gets a program without threads, which needs no special headers.
#[cfg(target_family = "wasm")]
fn application() -> gpui::Application {
    gpui_platform::web_init();
    gpui_platform::single_threaded_web()
}

#[cfg(not(target_family = "wasm"))]
fn application() -> gpui::Application {
    gpui_platform::application()
}

/// Ends the program, since it has no window.
#[cfg(target_family = "wasm")]
fn give_up(cx: &mut App) {
    cx.quit();
}

#[cfg(not(target_family = "wasm"))]
fn give_up(_: &mut App) {
    std::process::exit(1);
}

fn main() {
    application().with_assets(icons::Icons).run(open);
}

/// The keys of the window, besides those of the text editor.
fn bind_keys(cx: &mut App) {
    let (run, hover) = if cx.platform_info().is_mac() {
        ("cmd-enter", "cmd-k cmd-i")
    } else {
        ("ctrl-enter", "ctrl-k ctrl-i")
    };
    // Without the second one, the text editor would make a new line.
    cx.bind_keys([None, Some("Input")].map(|place| KeyBinding::new(run, Run, place)));
    // The menu of proposals, and the documentation at the cursor.
    let text = Some("Input && mode == editor");
    cx.bind_keys([
        KeyBinding::new("ctrl-space", ShowCompletions, text),
        KeyBinding::new("alt-escape", ShowCompletions, text),
        KeyBinding::new(hover, ShowHover, text),
    ]);
    diagram::bind_keys(cx);
    #[cfg(target_family = "wasm")]
    web::bind_keys(cx);
}

fn open(cx: &mut App) {
    gpui_component::init(cx);
    theme::prepare(cx);
    bind_keys(cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(1440.0), px(900.0)), cx)),
        window_min_size: Some(Size::new(px(800.0), px(500.0))),
        titlebar: Some(TitlebarOptions { title: Some("rustscape".into()), ..Default::default() }),
        // Linux finds the name and the icon in the file `rustscape-editor.desktop`.
        app_id: Some("rustscape-editor".to_owned()),
        ..Default::default()
    };
    let opened = cx.open_window(options, |window, cx| {
        Theme::sync_system_appearance(Some(window), cx);
        let shell = cx.new(|cx| Shell::new(window, cx));
        #[cfg(target_family = "wasm")]
        // The page shows that it is loading until the first picture is there.
        window.on_next_frame(|window, _| window.on_next_frame(|_, _| web::opened(None)));
        #[cfg(not(target_family = "wasm"))]
        trial::begin(&shell, window, cx);
        cx.new(|cx| Root::new(shell, window, cx))
    });
    cx.spawn(async move |cx| {
        if let Err(problem) = opened.await {
            #[cfg(target_family = "wasm")]
            web::opened(Some(&problem.to_string()));
            eprintln!("the window could not be opened: {problem}");
            cx.update(give_up);
        }
    })
    .detach();
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
    cx.activate(true);
}
