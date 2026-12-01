//! Proceso del shell + PTY + estado del emulador (`alacritty_terminal`).

use std::{borrow::Cow, collections::HashMap, path::PathBuf, sync::Arc};

use alacritty_terminal::{
    event::{Event, EventListener, WindowSize},
    event_loop::{EventLoop, EventLoopSender, Msg},
    grid::Dimensions,
    sync::FairMutex,
    term::{Config, Term},
    tty,
};

/// Reenvía los eventos del emulador al hilo de la interfaz.
#[derive(Clone)]
pub struct Listener(async_channel::Sender<Event>);

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        let _ = self.0.try_send(event);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridSize {
    pub cols: usize,
    pub lines: usize,
    pub cell_width: f32,
    pub cell_height: f32,
}

impl Default for GridSize {
    fn default() -> Self {
        Self { cols: 80, lines: 24, cell_width: 8.0, cell_height: 18.0 }
    }
}

impl Dimensions for GridSize {
    fn total_lines(&self) -> usize {
        self.lines
    }

    fn screen_lines(&self) -> usize {
        self.lines
    }

    fn columns(&self) -> usize {
        self.cols
    }
}

impl From<GridSize> for WindowSize {
    fn from(size: GridSize) -> Self {
        WindowSize {
            num_lines: size.lines as u16,
            num_cols: size.cols as u16,
            cell_width: size.cell_width as u16,
            cell_height: size.cell_height as u16,
        }
    }
}

pub struct Pty {
    pub term: Arc<FairMutex<Term<Listener>>>,
    sender: EventLoopSender,
    size: GridSize,
}

impl Pty {
    /// Lanza el shell por defecto del usuario en `cwd`.
    pub fn spawn(cwd: Option<PathBuf>) -> anyhow::Result<(Self, async_channel::Receiver<Event>)> {
        let size = GridSize::default();
        let (tx, rx) = async_channel::unbounded();
        let listener = Listener(tx);

        let config = Config { scrolling_history: 10_000, ..Config::default() };
        let term = Arc::new(FairMutex::new(Term::new(config, &size, listener.clone())));

        let mut env = HashMap::new();
        env.insert("TERM".to_string(), "xterm-256color".to_string());
        env.insert("COLORTERM".to_string(), "truecolor".to_string());
        env.insert("TERM_PROGRAM".to_string(), "S-IDE".to_string());

        let options =
            tty::Options { shell: None, working_directory: cwd, drain_on_exit: true, env };
        let pty = tty::new(&options, size.into(), 0)?;
        let event_loop = EventLoop::new(term.clone(), listener, pty, true, false)?;
        let sender = event_loop.channel();
        event_loop.spawn();

        Ok((Self { term, sender, size }, rx))
    }

    pub fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let _ = self.sender.send(Msg::Input(bytes.into()));
    }

    pub fn size(&self) -> GridSize {
        self.size
    }

    pub fn resize(&mut self, size: GridSize) {
        if size == self.size {
            return;
        }
        self.size = size;
        self.term.lock().resize(size);
        let _ = self.sender.send(Msg::Resize(size.into()));
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        let _ = self.sender.send(Msg::Shutdown);
    }
}
