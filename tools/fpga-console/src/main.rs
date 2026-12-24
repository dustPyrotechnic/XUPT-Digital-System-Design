use std::path::PathBuf;

use fpga_console::app::{FpgaConsoleApp, MainView};
use fpga_console::theme;
use fpga_console::workspace::detect_default_workspace;

struct CliArgs {
    workspace: Option<PathBuf>,
    screenshot: Option<PathBuf>,
    lab: Option<String>,
    view: MainView,
    file: Option<String>,
}

fn parse_cli_args() -> CliArgs {
    let mut workspace = None;
    let mut screenshot = None;
    let mut lab = None;
    let mut view = MainView::Console;
    let mut file = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--workspace" || arg == "-w" {
            if let Some(path) = args.next() {
                workspace = Some(PathBuf::from(path));
            }
        } else if arg == "--screenshot" {
            if let Some(path) = args.next() {
                screenshot = Some(PathBuf::from(path));
            }
        } else if arg == "--lab" {
            if let Some(name) = args.next() {
                lab = Some(name);
            }
        } else if arg == "--view" {
            if let Some(v) = args.next() {
                if v.eq_ignore_ascii_case("code") {
                    view = MainView::Code;
                }
            }
        } else if arg == "--file" {
            if let Some(f) = args.next() {
                file = Some(f);
                view = MainView::Code;
            }
        } else if !arg.starts_with('-') && workspace.is_none() {
            workspace = Some(PathBuf::from(arg));
        }
    }
    CliArgs {
        workspace,
        screenshot,
        lab,
        view,
        file,
    }
}

fn main() -> eframe::Result {
    let cli = parse_cli_args();
    let initial_workspace = cli
        .workspace
        .or_else(detect_default_workspace)
        .or_else(|| {
            // Finder launches the installed app outside the course workspace.
            option_env!("FPGA_CONSOLE_WORKSPACE")
                .map(PathBuf::from)
                .filter(|root| root.join("labs").is_dir())
        })
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let screenshot_path = cli.screenshot;
    let initial_lab = cli.lab;
    let initial_view = cli.view;
    let initial_file = cli.file;

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("FPGA Console — Nexys 4 DDR")
            .with_inner_size([1220.0, 780.0])
            .with_min_inner_size([920.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "FPGA Console",
        native_options,
        Box::new(move |cc| {
            theme::install_fonts_and_style(&cc.egui_ctx);
            let mut app = FpgaConsoleApp::new(initial_workspace, cc.egui_ctx.clone());
            if let Some(lab_name) = initial_lab {
                app.select_lab_by_name(&lab_name);
            }
            app.set_main_view(initial_view);
            if let Some(rel) = initial_file {
                app.open_code_file(&rel, None);
            }
            if let Some(path) = screenshot_path {
                app.enable_auto_screenshot(path);
            }
            Ok(Box::new(app))
        }),
    )
}
