use std::path::{Path, PathBuf};

use iced::Task;
use iced::futures::channel::oneshot;

use super::Message;

pub(super) fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static, done: impl FnOnce(T) -> Message + Send + 'static,
) -> Task<Message> {
    let (sender, receiver) = oneshot::channel();
    let spawned = std::thread::Builder::new().name("glide-text-io".into()).spawn(move || {
        let _ = sender.send(work());
    });
    drop(spawned);
    Task::perform(receiver, move |result| result.map_or(Message::Noop, done))
}

pub(super) fn open_detached(program: &str, args: &[&str]) {
    let program = program.to_string();
    let args: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
    let _ = std::thread::Builder::new().name("glide-text-launch".into()).spawn(move || {
        if let Ok(mut child) = std::process::Command::new(&program).args(&args).spawn() {
            let _ = child.wait();
        }
    });
}

pub(super) fn show_in_files(path: PathBuf) {
    let _ = std::thread::Builder::new().name("glide-text-reveal".into()).spawn(move || {
        let uri = glide_config::uri::file_uri(&path);
        let shown = zbus::blocking::Connection::session().and_then(|connection| {
            connection.call_method(
                Some("org.freedesktop.FileManager1"),
                "/org/freedesktop/FileManager1",
                Some("org.freedesktop.FileManager1"),
                "ShowItems",
                &(vec![uri.as_str()], ""),
            )
        });
        if shown.is_err()
            && let Some(folder) = path.parent()
            && let Ok(mut child) = std::process::Command::new("xdg-open").arg(folder).spawn()
        {
            let _ = child.wait();
        }
    });
}

pub(super) fn intern(family: &str) -> &'static str {
    static NAMES: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut names = NAMES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(name) = names.iter().find(|name| **name == family) {
        return name;
    }
    let name: &'static str = Box::leak(family.to_string().into_boxed_str());
    names.push(name);
    name
}

pub(super) fn tilde(folder: &Path) -> String {
    match glide_config::home().as_deref().and_then(|home| folder.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => String::from("~"),
        Some(rest) => format!("~/{}", rest.display()),
        None => folder.display().to_string(),
    }
}
