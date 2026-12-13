//! Background work. Every operation that reads or writes a project runs on
//! its own thread with its own session, and hands the result back as a
//! closure that the interface thread applies to the application state. The
//! interface never waits for git, the disk or the network.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use eframe::egui;
use gitvmf_core::Session;
use gitvmf_core::project::setup::driver_program;

use crate::app::App;

/// A change to the application state, applied on the interface thread.
pub type Apply = Box<dyn FnOnce(&mut App) + Send>;

/// Sends results and progress back to the interface.
#[derive(Clone)]
pub struct Progress {
    sender: Sender<Apply>,
    ctx: egui::Context,
}

impl Progress {
    /// Applies `apply` to the application state soon.
    pub fn send(&self, apply: impl FnOnce(&mut App) + Send + 'static) {
        let _ = self.sender.send(Box::new(apply));
        self.ctx.request_repaint();
    }
}

/// Runs tasks off the interface thread.
pub struct Worker {
    progress: Progress,
    receiver: Receiver<Apply>,
    running: Arc<Mutex<Vec<(u64, String)>>>,
    next_id: u64,
}

impl Worker {
    pub fn new(ctx: egui::Context) -> Worker {
        let (sender, receiver) = channel();
        Worker {
            progress: Progress { sender, ctx },
            receiver,
            running: Arc::default(),
            next_id: 0,
        }
    }

    /// Runs `task` on a new thread. `label` describes it while it runs.
    pub fn spawn(
        &mut self,
        label: impl Into<String>,
        task: impl FnOnce(&Session, &Progress) -> Apply + Send + 'static,
    ) {
        let id = self.next_id;
        self.next_id += 1;
        let label = label.into();
        let running = Arc::clone(&self.running);
        if let Ok(mut list) = running.lock() {
            list.push((id, label.clone()));
        }
        let progress = self.progress.clone();
        let spawned = std::thread::Builder::new()
            .name(format!("task {label}"))
            .spawn(move || {
                let apply = match session() {
                    Ok(session) => task(&session, &progress),
                    Err(message) => Box::new(move |app: &mut App| {
                        app.show_error("gitvmf cannot start", message)
                    }) as Apply,
                };
                if let Ok(mut list) = running.lock() {
                    list.retain(|(task, _)| *task != id);
                }
                let _ = progress.sender.send(apply);
                progress.ctx.request_repaint();
            });
        if let Err(error) = spawned
            && let Ok(mut list) = self.running.lock()
        {
            list.retain(|(task, _)| *task != id);
            tracing::error!(%error, "cannot start a task");
        }
    }

    /// The results that arrived since the last call.
    pub fn drain(&self) -> Vec<Apply> {
        self.receiver.try_iter().collect()
    }

    /// Labels of the tasks that are running.
    pub fn running(&self) -> Vec<String> {
        self.running
            .lock()
            .map(|list| list.iter().map(|(_, label)| label.clone()).collect())
            .unwrap_or_default()
    }

    pub fn is_running(&self, label: &str) -> bool {
        self.running
            .lock()
            .is_ok_and(|list| list.iter().any(|(_, running)| running == label))
    }
}

/// The command line tool shipped next to this program. Git runs it for the
/// gitvmf filters and drivers of every project.
pub fn cli_program() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let name = if cfg!(windows) {
        "gitvmf.exe"
    } else {
        "gitvmf"
    };
    let cli = exe.with_file_name(name);
    cli.is_file().then_some(cli)
}

/// A session for one task: the user settings, the command line tool for
/// the git drivers, and sign-in windows allowed for servers.
pub fn session() -> Result<Session, String> {
    let session = Session::load()
        .map_err(|error| format!("{error}"))?
        .with_sign_in_windows(true);
    Ok(match cli_program() {
        Some(cli) => session.with_driver_program(driver_program(&cli)),
        None => session,
    })
}
