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
        LocalModes, OptionalActions, SpecialCodeIndex, Termios, tcgetattr, tcgetpgrp, tcsetattr,
        ttyname,
    },
};
use zeroize::{Zeroize, Zeroizing};

struct Terminal {
    input: io::Stdin,
    output: File,
    original: Termios,
    restored: bool,
}

fn foreground_output(fd: BorrowedFd<'_>) -> Result<File, &'static str> {
    let group = getpgrp();
    if tcgetpgrp(fd) != Ok(group) {
        return Err("standard input must be the foreground controlling terminal");
    }
    let error = "cannot open and verify the input terminal for prompt output";
    let name = ttyname(fd, Vec::new()).map_err(|_| error)?;
    let output = open(
        name,
        OFlags::WRONLY | OFlags::NOCTTY | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::empty(),
    )
    .map_err(|_| error)?;
    let original = fstat(fd).map_err(|_| error)?;
    let opened = fstat(&output).map_err(|_| error)?;
    // A reopened /dev/tty can resolve differently from an inherited descriptor.
    // A PTY master can report its slave's group, but reopening the multiplexer
    // creates another master. Require both the node and its live foreground group.
    if (original.st_dev, original.st_ino) != (opened.st_dev, opened.st_ino)
        || tcgetpgrp(&output) != Ok(group)
    {
        return Err(error);
    }
    Ok(output.into())
}

impl Terminal {
    fn hide() -> Result<Self, &'static str> {
        let input = io::stdin();
        let original =
            tcgetattr(&input).map_err(|_| "an interactive input terminal is required")?;
        if !matches!(
            fcntl_getfl(&input).map(|flags| flags & OFlags::RWMODE),
            Ok(OFlags::RDONLY | OFlags::RDWR)
        ) {
            return Err("a readable input terminal is required");
        }
        let output = foreground_output(input.as_fd())?;
        if io::stderr().is_terminal() {
            foreground_output(io::stderr().as_fd()).map_err(
                |_| "standard error must use the same foreground terminal as standard input",
            )?;
        }
        let mut hidden = original.clone();
        hidden.make_raw();
        hidden.input_modes = rustix::termios::InputModes::empty();
        hidden.output_modes = original.output_modes;
        hidden.special_codes[SpecialCodeIndex::VMIN] = 0;
        hidden.special_codes[SpecialCodeIndex::VTIME] = 0;
        let terminal = Self {
            input,
            output,
            original,
            restored: false,
        };
        let error = "terminal refused hidden byte input";
        tcsetattr(&terminal.input, OptionalActions::Flush, &hidden).map_err(|_| error)?;
        // Some drivers can accept only part of a termios update. Fail closed
        // before displaying the prompt if echo or canonical editing survived.
        let applied = tcgetattr(&terminal.input).map_err(|_| error)?;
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
            tcsetattr(&self.input, OptionalActions::Flush, saved).map_err(|_| error)?;
            let applied = tcgetattr(&self.input).map_err(|_| error)?;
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
            writeln!(self.output).map_err(|_| "cannot finish passphrase prompt")?;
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
            let mut fds = [PollFd::new(&self.input, PollFlags::IN)];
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
            let count = rustix::io::read(&self.input, &mut chunk[..])
                .map_err(|_| "terminal read failed")?;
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
        terminal.output,
        "Authenticated server {server} is awaiting unlock.\nPassphrase: "
    )
    .map_err(|_| "cannot display passphrase prompt")?;
    let input = terminal.read().await;
    terminal.finish()?;
    input
}
