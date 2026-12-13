//! Drive the production CLI through an actual terminal and authenticated local peers.
use iroh::{
    Endpoint, EndpointId, SecretKey,
    endpoint::{Connection, presets},
};
use peerunlock_core::network::{CONNECT, bind, receive, verified_peer_group};
use peerunlock_protocol::{ALPN, DENIED, Message, Status};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::{process::Command, time::timeout};

const ID: [u8; 16] = [0x53; 16];
const SAMPLE: &[u8] = b" disposable\tfixture\xff ";

struct Fixture {
    _dir: tempfile::TempDir,
    home: PathBuf,
    server: Endpoint,
    client: EndpointId,
}

fn cli(home: &Path) -> Command {
    // Packaging experiments can run the PTY regressions against the installed release binary.
    let mut cmd = Command::new(
        option_env!("PEERUNLOCK_TEST_CLI").unwrap_or(env!("CARGO_BIN_EXE_peerunlock")),
    );
    cmd.env("HOME", home)
        .env_remove("XDG_CONFIG_HOME")
        .env("TOKIO_WORKER_THREADS", "2")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    cmd
}

impl Fixture {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let init = cli(&home).arg("init").output().await.unwrap();
        assert!(init.status.success());
        let client = std::str::from_utf8(&init.stdout)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let builder = Endpoint::builder(presets::Minimal)
            .clear_ip_transports()
            .bind_addr("127.0.0.1:0")
            .unwrap()
            .alpns(vec![ALPN.to_vec()]);
        let server = bind(builder, SecretKey::generate()).await.unwrap();
        assert!(
            cli(&home)
                .args(["pair", "home", &server.id().to_string()])
                .status()
                .await
                .unwrap()
                .success()
        );
        Self {
            _dir: dir,
            home,
            client,
            server,
        }
    }

    fn unlock(&self, target: &str) -> Command {
        let mut cmd = cli(&self.home);
        cmd.args([
            "unlock",
            target,
            "--direct-addr",
            &self.server.bound_sockets()[0].to_string(),
        ]);
        cmd
    }

    async fn connection(&self) -> Connection {
        let conn = self.server.accept().await.unwrap().await.unwrap();
        assert_eq!(conn.remote_id(), self.client);
        assert_eq!(verified_peer_group(&conn), Some("X25519MLKEM768"));
        conn
    }

    async fn status_reply(&self, response: Message) {
        let conn = self.connection().await;
        conn.set_max_concurrent_bi_streams(1u32.into());
        let (mut send, mut recv) = conn.accept_bi().await.unwrap();
        assert_eq!(receive(&mut recv).await.unwrap(), Message::StatusRequest);
        send.write_all(&response.frame()).await.unwrap();
        send.finish().unwrap();
        conn.closed().await;
    }

    async fn no_submission(&self) {
        assert!(
            timeout(std::time::Duration::from_millis(100), self.server.accept())
                .await
                .is_err()
        );
    }
}

#[tokio::test]
async fn unlock_requires_authorized_pending_status_and_terminal_input() {
    for (reply, error) in [
        (
            Some(Message::StatusResponse(Status::NotAwaiting)),
            "no eligible remote unlock request",
        ),
        (
            Some(Message::StatusResponse(Status::Unavailable)),
            "status unavailable",
        ),
        (Some(Message::Pong), "invalid or unsupported"),
        (None, "unauthorized"),
        (
            Some(Message::StatusResponse(Status::Awaiting(ID))),
            "standard input must be the foreground controlling terminal",
        ),
    ] {
        let f = Fixture::new().await;
        timeout(CONNECT, async {
            let (out, ()) = tokio::join!(
                async {
                    f.unlock("home")
                        .stdin(Stdio::piped())
                        .output()
                        .await
                        .unwrap()
                },
                async {
                    if let Some(reply) = reply {
                        f.status_reply(reply).await;
                    } else {
                        f.connection().await.close(DENIED.into(), b"");
                    }
                }
            );
            assert_eq!(out.status.code(), Some(1));
            let diagnostic = String::from_utf8(out.stderr).unwrap();
            assert!(diagnostic.contains(error));
            assert!(!diagnostic.contains("Unlock home") && !diagnostic.contains("Passphrase:"));
            assert!(out.stdout.is_empty());
            f.no_submission().await;
        })
        .await
        .unwrap_or_else(|_| panic!("timed out testing rejection: {error}"));
    }
}

// Iroh exposes incoming attempts before authentication. Keep handshake failures
// on separate listeners from cases that require an empty accept queue.
#[tokio::test]
async fn unlock_reports_connection_refusal_without_prompting() {
    let f = Fixture::new().await;
    timeout(CONNECT, async {
        let (out, ()) = tokio::join!(async { f.unlock("home").output().await.unwrap() }, async {
            f.server.accept().await.unwrap().refuse();
        });
        assert_eq!(out.status.code(), Some(1));
        let diagnostic = String::from_utf8(out.stderr).unwrap();
        assert!(diagnostic.contains("unreachable"));
        assert!(!diagnostic.contains("Passphrase:"));
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn unlock_rejects_wrong_server_identity_without_prompting() {
    let f = Fixture::new().await;
    timeout(CONNECT, async {
        let wrong = SecretKey::generate().public().to_string();
        let (out, ()) = tokio::join!(async { f.unlock(&wrong).output().await.unwrap() }, async {
            if let Ok(conn) = f.server.accept().await.unwrap().await {
                conn.set_max_concurrent_bi_streams(1u32.into());
                assert!(
                    conn.accept_bi().await.is_err(),
                    "wrong server received a stream"
                );
            }
        });
        assert_eq!(out.status.code(), Some(1));
        let diagnostic = String::from_utf8(out.stderr).unwrap();
        assert!(diagnostic.contains("identity verification failed"));
        assert!(!diagnostic.contains("Passphrase:"));
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn unlock_rejects_extra_arguments_before_dialing() {
    let f = Fixture::new().await;
    timeout(CONNECT, async {
        let syntax = f
            .unlock("home")
            .arg("accidental-disposable-extra")
            .output()
            .await
            .unwrap();
        assert_eq!(syntax.status.code(), Some(2));
        assert!(!String::from_utf8_lossy(&syntax.stderr).contains("accidental-disposable-extra"));
        f.no_submission().await;
    })
    .await
    .unwrap();
}

mod pty {
    use super::*;
    use peerunlock_core::network::receive_request;
    use peerunlock_protocol::UnlockRequest;
    use rustix::{
        event::{PollFd, PollFlags, Timespec, poll},
        fs::{Mode, OFlags, open},
        process::{Pid, Signal, ioctl_tiocsctty, kill_process, setsid},
        pty::{grantpt, ptsname, unlockpt},
        termios::{LocalModes, SpecialCodeIndex, Termios, tcgetattr},
    };
    use std::{
        fs::File,
        io::{self, Read},
        os::fd::OwnedFd,
        time::Instant,
    };

    // Isolate session-wide job control from concurrent tests and the caller's terminal.
    async fn private_session() -> bool {
        if std::env::var_os("PEERUNLOCK_PTY_TEST_CHILD").is_none() {
            let mut cmd = Command::new(std::env::current_exe().unwrap());
            cmd.args(["--exact", std::thread::current().name().unwrap()])
                .env("PEERUNLOCK_PTY_TEST_CHILD", "1")
                .kill_on_drop(true);
            assert!(
                timeout(CONNECT * 12, cmd.status())
                    .await
                    .unwrap()
                    .unwrap()
                    .success()
            );
            return false;
        }
        setsid().unwrap();
        // The session leader also receives SIGHUP when the fixture closes its master.
        drop(tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()).unwrap());
        true
    }

    struct Input {
        master: File,
        slave: OwnedFd,
        original: Termios,
    }

    impl Input {
        fn new() -> Self {
            let master = open(
                "/dev/ptmx",
                OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC | OFlags::NONBLOCK,
                Mode::empty(),
            )
            .unwrap();
            grantpt(&master).unwrap();
            unlockpt(&master).unwrap();
            let slave = open(
                ptsname(&master, Vec::new()).unwrap(),
                OFlags::RDONLY | OFlags::NOCTTY | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .unwrap();
            let original = tcgetattr(&slave).unwrap();
            Self {
                master: master.into(),
                slave,
                original,
            }
        }

        fn foreground() -> Self {
            let tty = Self::new();
            ioctl_tiocsctty(&tty.slave).unwrap();
            tty
        }

        fn open_slave(&self, access: OFlags) -> OwnedFd {
            open(
                ptsname(&self.master, Vec::new()).unwrap(),
                access | OFlags::CLOEXEC | OFlags::NOCTTY,
                Mode::empty(),
            )
            .unwrap()
        }

        fn expect(&self, bytes: &[u8]) {
            let deadline = Instant::now() + CONNECT;
            let mut seen = vec![0; bytes.len()];
            let mut remaining = &mut seen[..];
            while !remaining.is_empty() {
                let limit =
                    Timespec::try_from(deadline.saturating_duration_since(Instant::now())).unwrap();
                let mut fds = [PollFd::new(&self.master, PollFlags::IN)];
                assert_eq!(
                    poll(&mut fds, Some(&limit)).unwrap(),
                    1,
                    "timed out waiting for terminal output"
                );
                let count = (&self.master).read(remaining).unwrap();
                assert_ne!(count, 0);
                remaining = &mut remaining[count..];
            }
            assert_eq!(seen, bytes);
        }

        fn remaining_output(&self) -> Vec<u8> {
            let mut bytes = Vec::new();
            let err = (&self.master).read_to_end(&mut bytes).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
            bytes
        }

        fn expect_completion(&self) {
            // After child exit and restoration, send a line behind all earlier
            // master input. Its echo orders even bytes still in the driver.
            assert_eq!(rustix::io::write(&self.master, b"!\n").unwrap(), 2);
            self.expect(b"\r\n!\r\n");
            let mut line = [0; 2];
            File::from(self.slave.try_clone().unwrap())
                .read_exact(&mut line)
                .unwrap();
            assert_eq!(&line, b"!\n");
            assert!(self.remaining_output().is_empty());
        }

        fn assert_restored(&self) {
            let now = tcgetattr(&self.slave).unwrap();
            assert_eq!(now.local_modes, self.original.local_modes);
            assert_eq!(now.input_modes, self.original.input_modes);
            assert_eq!(now.output_modes, self.original.output_modes);
            assert_eq!(now.control_modes, self.original.control_modes);
            for code in [SpecialCodeIndex::VMIN, SpecialCodeIndex::VTIME] {
                assert_eq!(now.special_codes[code], self.original.special_codes[code]);
            }
        }

        fn echo(&self) -> bool {
            tcgetattr(&self.slave)
                .unwrap()
                .local_modes
                .contains(LocalModes::ECHO)
        }

        fn type_bytes(&self, bytes: &[u8]) {
            assert!(!self.echo());
            assert_eq!(rustix::io::write(&self.master, bytes).unwrap(), bytes.len());
        }
    }

    async fn prompt(
        f: &Fixture,
        mut cmd: Command,
        tty: &Input,
        label: &str,
    ) -> tokio::process::Child {
        assert!(tty.echo());
        let child = cmd.stdin(tty.slave.try_clone().unwrap()).spawn().unwrap();
        let prompt = format!("Unlock {label}\r\nPassphrase: ");
        f.status_reply(Message::StatusResponse(Status::Awaiting(ID)))
            .await;
        tty.expect(prompt.as_bytes());
        assert!(!tty.echo());
        child
    }

    #[tokio::test]
    async fn distinct_interactive_terminals_are_rejected() {
        if !private_session().await {
            return;
        }
        let f = Fixture::new().await;
        let input = Input::foreground();
        let diagnostics = Input::new();
        timeout(CONNECT, async {
            // An unrelated PTY and a different node aliasing stdin are both rejected.
            for (stderr, output) in [
                (diagnostics.open_slave(OFlags::WRONLY), &diagnostics),
                (
                    File::options().write(true).open("/dev/tty").unwrap().into(),
                    &input,
                ),
            ] {
                let child = f
                    .unlock("home")
                    .stdin(input.slave.try_clone().unwrap())
                    .stderr(stderr)
                    .spawn()
                    .unwrap();
                f.status_reply(Message::StatusResponse(Status::Awaiting(ID)))
                    .await;
                let out = child.wait_with_output().await.unwrap();
                assert_eq!(out.status.code(), Some(1));
                assert!(out.stdout.is_empty());
                output.expect(b"peerunlock: passphrase not submitted: ");
                output.expect(b"standard error must use the same foreground terminal node as standard input\r\n");
                assert!(diagnostics.remaining_output().is_empty());
                assert!(input.remaining_output().is_empty());
                input.assert_restored();
                diagnostics.assert_restored();
            }
            f.no_submission().await;
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn foreground_terminal_with_interactive_or_captured_stderr() {
        if !private_session().await {
            return;
        }
        let f = Fixture::new().await;
        let mut tty = Input::foreground();
        tty.slave = tty.open_slave(OFlags::RDWR);
        let capture = f.home.join("diagnostics");
        timeout(CONNECT, async {
            for (stderr, to_file) in [
                (Stdio::from(tty.open_slave(OFlags::WRONLY)), false),
                (File::create(&capture).unwrap().into(), true),
            ] {
                let mut cmd = f.unlock("home");
                cmd.stderr(stderr);
                let child = prompt(&f, cmd, &tty, "home").await;
                tty.type_bytes(b"fixture-prefix\x03");
                let out = child.wait_with_output().await.unwrap();
                assert_eq!(out.status.code(), Some(1));
                assert!(out.stdout.is_empty() && out.stderr.is_empty());
                tty.assert_restored();
                let captured = std::fs::read(&capture).unwrap();
                let on_tty = tty.remaining_output();
                let message = "peerunlock: passphrase not submitted: passphrase entry cancelled";
                if to_file {
                    assert!(on_tty == b"\r\n" && captured == format!("{message}\n").as_bytes());
                } else {
                    assert!(
                        captured.is_empty() && on_tty == format!("\r\n{message}\r\n").as_bytes()
                    );
                }
            }
            f.no_submission().await;
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn terminal_setup_rejections_never_reach_submission() {
        if !private_session().await {
            return;
        }
        let f = Fixture::new().await;
        let tty = Input::new();
        let rejected = async |case: &str, mut cmd: Command, stdin: OwnedFd, reason: &str| {
            let child = cmd.stdin(stdin).spawn().unwrap();
            f.status_reply(Message::StatusResponse(Status::Awaiting(ID)))
                .await;
            let out = child.wait_with_output().await.unwrap();
            assert_eq!(out.status.code(), Some(1), "{case}: {}", out.status);
            assert_eq!(
                out.stderr,
                format!("peerunlock: passphrase not submitted: {reason}\n").as_bytes(),
                "{case}"
            );
            assert!(out.stdout.is_empty() && tty.remaining_output().is_empty());
            tty.assert_restored();
            f.no_submission().await;
        };
        timeout(CONNECT, async {
            let foreground = "standard input must be the foreground controlling terminal";
            rejected(
                "detached",
                f.unlock("home"),
                tty.slave.try_clone().unwrap(),
                foreground,
            )
            .await;
            ioctl_tiocsctty(&tty.slave).unwrap();
            let mut background = f.unlock("home");
            background.process_group(0);
            rejected(
                "background",
                background,
                tty.slave.try_clone().unwrap(),
                foreground,
            )
            .await;
            rejected(
                "write-only stdin",
                f.unlock("home"),
                tty.open_slave(OFlags::WRONLY),
                "a readable input terminal is required",
            )
            .await;
            let output_error = "cannot open and verify the input terminal for reading and writing";
            // The master reports the slave's foreground group but cannot supply operator input.
            rejected(
                "PTY master",
                f.unlock("home"),
                tty.master.try_clone().unwrap().into(),
                output_error,
            )
            .await;
            // Existing input still works, but an unprivileged open for output must fail.
            #[cfg(not(target_os = "macos"))]
            rustix::termios::ioctl_tiocexcl(&tty.slave).unwrap();
            // Darwin's PTY slave permits an unprivileged reopen after TIOCEXCL.
            #[cfg(target_os = "macos")]
            rustix::fs::fchmod(&tty.slave, Mode::RUSR).unwrap();
            rejected(
                "read/write reopen denied",
                f.unlock("home"),
                tty.slave.try_clone().unwrap(),
                output_error,
            )
            .await;
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn hidden_input_cancel_eof_signals_and_overflow_restore_echo() {
        if !private_session().await {
            return;
        }
        let f = Fixture::new().await;
        timeout(CONNECT, async {
            let tty = Input::foreground();
            let cancelled = "cancelled before submission";
            for (bytes, signal, diagnostic) in [
                (b"fixture-prefix\x03".to_vec(), None, "entry cancelled"),
                (b"fixture-prefix\x04".to_vec(), None, "entry cancelled"),
                (
                    [b"fixture-prefix".repeat(20), vec![b'\n']].concat(),
                    None,
                    "exceeds 255",
                ),
                (vec![b'\n'], None, "must contain"),
                (b"fixture-prefix".to_vec(), Some(Signal::INT), cancelled),
                (b"fixture-prefix".to_vec(), Some(Signal::TERM), cancelled),
                (b"fixture-prefix".to_vec(), Some(Signal::HUP), cancelled),
            ] {
                let child = prompt(&f, f.unlock("home"), &tty, "home").await;
                tty.type_bytes(&bytes);
                if let Some(signal) = signal {
                    kill_process(Pid::from_raw(child.id().unwrap() as i32).unwrap(), signal)
                        .unwrap();
                }
                let out = child.wait_with_output().await.unwrap();
                assert_eq!(out.status.code(), Some(1));
                tty.assert_restored();
                tty.expect_completion();
                let stderr = String::from_utf8(out.stderr).unwrap();
                assert!(stderr.contains(diagnostic));
                assert!(!stderr.contains("fixture-prefix"));
                assert!(!stderr.contains("Unlock home") && !stderr.contains("Passphrase:"));
                assert!(out.stdout.is_empty());
            }
            f.no_submission().await;
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn human_entry_outlives_status_deadline_and_admission_can_change() {
        if !private_session().await {
            return;
        }
        let f = Fixture::new().await;
        let tty = Input::foreground();
        timeout(CONNECT, async {
            let child = prompt(&f, f.unlock("home"), &tty, "home").await;
            // No second connection while the operator is still thinking.
            assert!(
                timeout(peerunlock_core::network::REQUEST, f.server.accept())
                    .await
                    .is_err()
            );
            tty.type_bytes(&[b'z'; 255]);
            tty.type_bytes(b"\r");
            let conn = f.connection().await;
            conn.close(DENIED.into(), b"");
            let out = child.wait_with_output().await.unwrap();
            assert_eq!(out.status.code(), Some(1));
            let diagnostic = String::from_utf8(out.stderr).unwrap();
            assert!(diagnostic.contains("passphrase not submitted: unauthorized"));
            assert!(!diagnostic.contains("zzz"));
            tty.assert_restored();
            tty.expect_completion();

            let child = prompt(&f, f.unlock("home"), &tty, "home").await;
            drop(tty.master);
            let out = child.wait_with_output().await.unwrap();
            assert_eq!(out.status.code(), Some(1));
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(
                error.contains("passphrase not submitted")
                    || error.contains("cancelled before submission")
            );
            f.no_submission().await;
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn classical_peer_never_receives_application_bytes() {
        use noq::rustls::crypto::aws_lc_rs;
        use peerunlock_client::{Client, QueryError};
        if !private_session().await {
            return;
        }
        let f = Fixture::new().await;
        let tty = Input::foreground();
        // Select a classical-only TLS configuration for an individual incoming
        // dial. Keep the exact pin, listener, ALPN and client invocation.
        let mut provider = aws_lc_rs::default_provider();
        provider.kx_groups = vec![aws_lc_rs::kx_group::X25519];
        let classical = Endpoint::builder(presets::Minimal)
            .clear_ip_transports()
            .bind_addr("127.0.0.1:0")
            .unwrap()
            .crypto_provider(provider.into())
            .secret_key(f.server.secret_key().clone())
            .bind()
            .await
            .unwrap();
        let config = classical
            .create_server_config_builder(vec![ALPN.to_vec()])
            .build();
        let reject = async |id| {
            let incoming = f.server.accept().await.unwrap();
            let conn = incoming
                .accept_with(config.clone().into())
                .unwrap()
                .await
                .unwrap();
            assert_eq!(conn.remote_id(), id);
            // The classical server grants credit. Even one request byte would
            // make a bidi stream visible before the client closes.
            assert!(conn.accept_bi().await.is_err());
        };
        timeout(CONNECT, async {
            for reject_submission in [false, true] {
                let child = if reject_submission {
                    let child = prompt(&f, f.unlock("home"), &tty, "home").await;
                    tty.type_bytes(&[SAMPLE, b"\r"].concat());
                    child
                } else {
                    f.unlock("home")
                        .stdin(tty.slave.try_clone().unwrap())
                        .spawn()
                        .unwrap()
                };
                reject(f.client).await;
                let out = child.wait_with_output().await.unwrap();
                assert_eq!(out.status.code(), Some(1));
                assert!(out.stdout.is_empty());
                let reason = String::from_utf8(out.stderr).unwrap();
                assert!(reason.contains("passphrase not submitted: required peer key exchange"));
                tty.assert_restored();
                if reject_submission {
                    tty.expect_completion();
                } else {
                    assert!(tty.remaining_output().is_empty());
                }
                f.no_submission().await;
            }

            let key = SecretKey::generate();
            let id = key.public();
            let addr = f.server.addr();
            let client = Client::open(key, true, None).await.unwrap();
            let (ping, ()) = tokio::join!(client.ping(addr.clone()), reject(id));
            assert_eq!(ping, Err(QueryError::KeyExchange));
            let (status, ()) = tokio::join!(client.status(addr.clone()), reject(id));
            assert_eq!(status, Err(QueryError::KeyExchange));
            let secret = peerunlock_client::Passphrase::new(SAMPLE.to_vec().into()).unwrap();
            let (unlock, ()) = tokio::join!(client.unlock(addr, [7; 16], secret), reject(id));
            assert_eq!(
                unlock,
                Err(peerunlock_client::UnlockError::NotSubmitted(
                    QueryError::KeyExchange
                ))
            );
            client.shutdown().await.unwrap();
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn retained_pin_exact_bytes_results_and_interruption() {
        if !private_session().await {
            return;
        }
        let f = Fixture::new().await;
        let tty = Input::foreground();
        let explicit = f.server.id().to_string();
        let abbreviated = format!("{}...{}", &explicit[..12], &explicit[56..]);
        let missing_reply = "No valid reply. Passphrase delivery and unlock are unconfirmed.";
        // Send literal wire codes so the CLI interpretation is independent of the encoder.
        for (i, (wire_code, exit_code, diagnostic)) in [
            (Some(0), 0, "Target unlocked."),
            (Some(1), 7, "Another password request is pending."),
            (Some(2), 4, "Stale unlock request."),
            (Some(3), 4, "No eligible remote unlock request."),
            (Some(4), 4, "Local backend temporarily busy."),
            (Some(5), 4, "Local backend unavailable or operation failed."),
            (
                Some(6),
                4,
                "Passphrase contains a NUL byte unsupported by this backend.",
            ),
            (Some(7), 5, "Unlock could not be confirmed."),
            (Some(8), 5, missing_reply),
            (None, 5, missing_reply),
        ]
        .into_iter()
        .enumerate()
        {
            timeout(CONNECT, async {
                let (target, label) = if i == 0 {
                    ("home", "home")
                } else {
                    (explicit.as_str(), abbreviated.as_str())
                };
                let child = prompt(&f, f.unlock(target), &tty, label).await;
                if i == 0 {
                    for args in [
                        vec!["unpair", "home"],
                        vec!["pair", "home", &SecretKey::generate().public().to_string()],
                    ] {
                        assert!(cli(&f.home).args(args).status().await.unwrap().success());
                    }
                }
                // Include spaces, a tab and a non-UTF-8 byte. DEL erases one byte.
                tty.type_bytes(&[SAMPLE, b"x\x7f\r"].concat());
                let conn = f.connection().await;
                conn.set_max_concurrent_bi_streams(1u32.into());
                let (mut send, mut recv) = conn.accept_bi().await.unwrap();
                let frame = receive_request(&mut recv).await.unwrap();
                assert_eq!(frame.bytes().len(), 278);
                let request = UnlockRequest::decode_payload(frame.bytes()).unwrap();
                assert_eq!(request.id, ID);
                assert!(request.passphrase() == SAMPLE);
                if let Some(byte) = wire_code {
                    send.write_all(&[0, 0, 0, 3, 0x82, 5, byte]).await.unwrap();
                    send.finish().unwrap();
                } else {
                    // External cancellation after delivery cannot undo acceptance.
                    kill_process(
                        Pid::from_raw(child.id().unwrap() as i32).unwrap(),
                        Signal::INT,
                    )
                    .unwrap();
                }
                let out = child.wait_with_output().await.unwrap();
                assert_eq!(out.status.code(), Some(exit_code));
                tty.assert_restored();
                tty.expect_completion();
                let (result, empty) = if exit_code == 0 {
                    (out.stdout, out.stderr)
                } else {
                    (out.stderr, out.stdout)
                };
                assert!(empty.is_empty());
                // Exact bytes also exclude prompt text, extra receipts and secret material.
                // Keep captured bytes out of the failure diagnostic.
                assert!(
                    result == format!("{diagnostic}\n").as_bytes(),
                    "unexpected result text for {wire_code:?}"
                );
            })
            .await
            .unwrap();
        }
        // All invocations exited and no retransmission is pending.
        f.no_submission().await;
    }
}
