//! Unix terminal input without a buffered reader or an unbounded line allocation.
use std::fs::File;
use std::io::{self, IsTerminal, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::time::Duration;

use peerunlock::secret::Passphrase;
use peerunlock_protocol::MAX_PASSPHRASE;
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{Mode, OFlags, fcntl_getfl, fstat, open},
    process::getpgrp,
    termios::{
        LocalModes, OptionalActions, QueueSelector, SpecialCodeIndex, Termios, tcflush, tcgetattr,
        tcgetpgrp, tcsetattr,
    },
};
use zeroize::{Zeroize, Zeroizing};

struct Terminal {
    tty: File,
    original: Termios,
    restored: bool,
}

fn foreground_terminal() -> Result<File, &'static str> {
    let input = io::stdin();
    let group = getpgrp();
    let foreground_node = |fd: BorrowedFd<'_>| {
        let stat = fstat(fd).ok()?;
        (tcgetpgrp(fd) == Ok(group)).then_some((stat.st_dev, stat.st_ino))
    };
    let input_node = foreground_node(input.as_fd())
        .ok_or("standard input must be the foreground controlling terminal")?;
    if !matches!(
        fcntl_getfl(&input).map(|flags| flags & OFlags::RWMODE),
        Ok(OFlags::RDONLY | OFlags::RDWR)
    ) {
        return Err("a readable input terminal is required");
    }
    let error = "cannot open and verify the input terminal for reading and writing";
    // Darwin's ttyname_r can return ERANGE for an unnamed PTY master at any
    // buffer size. F_GETPATH uses a fixed buffer and also works on PTY slaves.
    #[cfg(target_os = "macos")]
    let name = rustix::fs::getpath(&input);
    #[cfg(not(target_os = "macos"))]
    let name = rustix::termios::ttyname(&input, Vec::new());
    let tty = open(
        name.map_err(|_| error)?,
        OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::empty(),
    )
    .map_err(|_| error)?;
    // A PTY master can report its slave's foreground group. Check both the
    // opened node and its live group before trusting the read/write descriptor.
    if foreground_node(tty.as_fd()) != Some(input_node) {
        return Err(error);
    }
    let stderr = io::stderr();
    if stderr.is_terminal() && foreground_node(stderr.as_fd()) != Some(input_node) {
        return Err("standard error must use the same foreground terminal node as standard input");
    }
    Ok(tty.into())
}

impl Terminal {
    fn hide() -> Result<Self, &'static str> {
        let tty = foreground_terminal()?;
        let original = tcgetattr(&tty).map_err(|_| "cannot inspect terminal settings")?;
        let mut hidden = original.clone();
        hidden.make_raw();
        hidden.input_modes = rustix::termios::InputModes::empty();
        hidden.output_modes = original.output_modes;
        hidden.special_codes[SpecialCodeIndex::VMIN] = 0;
        hidden.special_codes[SpecialCodeIndex::VTIME] = 0;
        let terminal = Self {
            tty,
            original,
            restored: false,
        };
        let error = "terminal refused hidden byte input";
        tcsetattr(&terminal.tty, OptionalActions::Flush, &hidden).map_err(|_| error)?;
        // Some drivers can accept only part of a termios update. Fail closed
        // before displaying the prompt if echo or canonical editing survived.
        let applied = tcgetattr(&terminal.tty).map_err(|_| error)?;
        if applied.local_modes.intersects(
            LocalModes::ECHO | LocalModes::ECHONL | LocalModes::ICANON | LocalModes::ISIG,
        ) || applied.input_modes != hidden.input_modes
            || applied.special_codes[SpecialCodeIndex::VMIN] != 0
            || applied.special_codes[SpecialCodeIndex::VTIME] != 0
        {
            return Err(error);
        }
        Ok(terminal)
    }

    fn finish(&mut self) -> Result<(), &'static str> {
        if !self.restored {
            let error = "cannot restore terminal settings";
            let saved = &self.original;
            // On Linux TCSAFLUSH flushes the line discipline, but bytes written
            // to a PTY master may still be queued for delivery to it. TCIFLUSH
            // discards those bytes while echo is still off.
            tcflush(&self.tty, QueueSelector::IFlush).map_err(|_| error)?;
            tcsetattr(&self.tty, OptionalActions::Flush, saved).map_err(|_| error)?;
            let applied = tcgetattr(&self.tty).map_err(|_| error)?;
            if applied.local_modes != saved.local_modes
                || applied.input_modes != saved.input_modes
                || applied.control_modes != saved.control_modes
                || applied.output_modes != saved.output_modes
                || [SpecialCodeIndex::VMIN, SpecialCodeIndex::VTIME]
                    .iter()
                    .any(|&code| applied.special_codes[code] != saved.special_codes[code])
            {
                return Err(error);
            }
            self.restored = true;
            writeln!(self.tty).map_err(|_| "cannot finish passphrase prompt")?;
        }
        Ok(())
    }

    async fn read(&self) -> Result<Passphrase, &'static str> {
        let mut bytes = Zeroizing::new(Vec::with_capacity(MAX_PASSPHRASE));
        let mut chunk = Zeroizing::new([0; 64]);
        let mut oversized = false;
        loop {
            // Nonblocking terminal reads keep signal cancellation on this task.
            // Poll distinguishes idle input from a hangup returning zero bytes.
            let mut fds = [PollFd::new(&self.tty, PollFlags::IN)];
            let ready =
                poll(&mut fds, Some(&Timespec::default())).map_err(|_| "terminal poll failed")?;
            if ready == 0 {
                tokio::time::sleep(Duration::from_millis(40)).await;
                continue;
            }
            if fds[0]
                .revents()
                .intersects(PollFlags::HUP | PollFlags::ERR | PollFlags::NVAL)
            {
                return Err("terminal input ended");
            }
            let count =
                rustix::io::read(&self.tty, &mut chunk[..]).map_err(|_| "terminal read failed")?;
            if count == 0 {
                return Err("terminal input ended");
            }
            for byte in &chunk[..count] {
                match *byte {
                    3 | 4 => return Err("passphrase entry cancelled"),
                    b'\r' | b'\n' if oversized => return Err("passphrase exceeds 255 bytes"),
                    b'\r' | b'\n' => return Passphrase::new(bytes),
                    _ if oversized => (), // Drain through Enter with echo still off.
                    8 | 127 => {
                        if let Some(last) = bytes.last_mut() {
                            last.zeroize();
                            bytes.pop();
                        }
                    }
                    _ if bytes.len() == MAX_PASSPHRASE => {
                        bytes.zeroize();
                        oversized = true;
                    }
                    _ => bytes.push(*byte),
                }
            }
            chunk.zeroize();
            tokio::task::yield_now().await;
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

pub(super) async fn prompt(server: iroh::EndpointId) -> Result<Passphrase, &'static str> {
    let mut terminal = Terminal::hide()?;
    write!(
        terminal.tty,
        "Authenticated server {server} is awaiting unlock.\nPassphrase: "
    )
    .map_err(|_| "cannot display passphrase prompt")?;
    let input = terminal.read().await;
    terminal.finish()?;
    input
}
