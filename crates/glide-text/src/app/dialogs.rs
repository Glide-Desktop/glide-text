use std::path::PathBuf;

use glide_sdk::anim::Reveal;
use glide_sdk::theme::motion;
use iced::Task;

use super::{Answer, App, Message};
use crate::document::Hazard;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    Close,
    Window,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogKind {
    Unsaved {
        docs: Vec<u64>,
        then: After,
    },
    Revert(u64),
    Encoding {
        id: u64,
        path: PathBuf,
        hazard: Hazard,
    },
    /// The file changed outside the editor since it was read.
    Overwrite {
        id: u64,
        path: PathBuf,
    },
    About,
    Statistics,
    Settings,
    Shortcuts,
}

#[derive(Debug, Clone)]
pub struct Dialog {
    pub kind: DialogKind,
    pub reveal: Reveal,
}

impl App {
    pub(super) fn show(&mut self, kind: DialogKind) -> Task<Message> {
        let mut reveal = Reveal::closed().with_eases(motion::ease_out, motion::ease_io);
        reveal.open(motion::t2());
        self.dialog = Some(Dialog { kind, reveal });
        Task::none()
    }

    fn hide_dialog(&mut self) {
        if let Some(mut dialog) = self.dialog.take() {
            dialog.reveal.close(motion::t2());
            self.closing = Some(dialog);
        }
    }

    pub(super) fn answer(&mut self, answer: Answer) -> Task<Message> {
        let Some(dialog) = self.dialog.clone() else { return Task::none() };
        self.hide_dialog();
        if let DialogKind::Revert(id) = dialog.kind {
            return if answer == Answer::Discard { self.revert(id) } else { Task::none() };
        }
        if let DialogKind::Encoding { id, path, hazard } = dialog.kind {
            return match (answer, self.index_of(id)) {
                (Answer::Save, Some(index)) => {
                    self.docs[index].accept(hazard);
                    self.write(id, path)
                }
                _ => self.abort_queue(),
            };
        }
        if let DialogKind::Overwrite { id, path } = dialog.kind {
            return if answer == Answer::Save { self.write(id, path) } else { self.abort_queue() };
        }
        let DialogKind::Unsaved { docs, then } = dialog.kind else { return Task::none() };
        match answer {
            Answer::Cancel => self.abort_queue(),
            Answer::Discard => {
                for doc in self.docs.iter_mut().filter(|doc| then == After::Window || docs.contains(&doc.id)) {
                    doc.saved = doc.history.generation();
                }
                self.finish(then)
            }
            Answer::Save => {
                self.queue = docs;
                self.after = Some(then);
                self.next_in_queue()
            }
        }
    }
}
