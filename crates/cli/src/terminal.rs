//! Unix terminal input without a buffered reader or an unbounded line allocation.
use std::io::{self, Write};
use std::time::Duration;

use peerunlock::secret::Passphrase;
use peerunlock_protocol::MAX_PASSPHRASE;
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    termios::{LocalModes, OptionalActions, SpecialCodeIndex, Termios, tcgetattr, tcsetattr},
};
use zeroize::{Zeroize, Zeroizing};

struct Terminal {
    input: io::Stdin,
    original: Termios,
    restored: bool,
}

impl Terminal {
    fn hide() -> io::Result<Self> {
        let input = io::stdin();
        let original = tcgetattr(&input)?; // ENOTTY for files and pipes.
        let mut hidden = original.clone();
        hidden.make_raw();
        hidden.input_modes = rustix::termios::InputModes::empty();
        hidden.output_modes = original.output_modes;
        hidden.special_codes[SpecialCodeIndex::VMIN] = 0;
        hidden.special_codes[SpecialCodeIndex::VTIME] = 0;
        let terminal = Self {
            input,
            original,
            restored: false,
        };
        tcsetattr(&terminal.input, OptionalActions::Flush, &hidden)?;
        // Some drivers can accept only part of a termios update. Fail closed
        // before displaying the prompt if echo or canonical editing survived.
        let applied = tcgetattr(&terminal.input)?;
        if applied.local_modes.intersects(
            LocalModes::ECHO | LocalModes::ECHONL | LocalModes::ICANON | LocalModes::ISIG,
        ) || applied.input_modes != hidden.input_modes
            || applied.special_codes[SpecialCodeIndex::VMIN] != 0
            || applied.special_codes[SpecialCodeIndex::VTIME] != 0
        {
            return Err(io::Error::other("terminal refused hidden byte input"));
        }
        Ok(terminal)
    }

    fn restore(&mut self) -> io::Result<()> {
        if !self.restored {
            tcsetattr(&self.input, OptionalActions::Flush, &self.original)?;
            self.restored = true;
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
        let _ = self.restore();
    }
}

pub(super) async fn prompt() -> Result<Passphrase, &'static str> {
    let mut terminal = Terminal::hide().map_err(|_| "an interactive input terminal is required")?;
    write!(io::stderr(), "Passphrase: ").map_err(|_| "cannot display passphrase prompt")?;
    let input = terminal.read().await;
    terminal
        .restore()
        .map_err(|_| "cannot restore terminal settings")?;
    writeln!(io::stderr()).map_err(|_| "terminal output failed")?;
    input
}
