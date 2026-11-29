//! Drive the production CLI through an actual terminal and authenticated local peers.
use iroh::{
    Endpoint, EndpointId, SecretKey,
    endpoint::{Connection, presets},
};
use peerunlock_core::network::{CONNECT, bind, receive};
use peerunlock_protocol::{ALPN, DENIED, Message, Status};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::{process::Command, time::timeout};

const ID: [u8; 16] = [0x53; 16];
#[cfg(target_os = "linux")]
const SAMPLE: &[u8] = b" disposable\tfixture\xff ";

struct Fixture {
    _dir: tempfile::TempDir,
    home: PathBuf,
    server: Endpoint,
    client: EndpointId,
}

fn cli(home: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_peerunlock"));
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
}

#[tokio::test]
async fn unlock_requires_authorized_pending_status_and_terminal_input() {
    let f = Fixture::new().await;
    timeout(CONNECT, async {
        for (reply, error) in [
            (
                Some(Message::StatusResponse(Status::NotAwaiting)),
                "no pending unlock request",
            ),
            (
                Some(Message::StatusResponse(Status::Unavailable)),
                "status unavailable",
            ),
            (Some(Message::Pong), "invalid or unsupported"),
            (None, "unauthorized"),
            (
                Some(Message::StatusResponse(Status::Awaiting(ID))),
                "interactive input terminal is required",
            ),
        ] {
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
            assert!(!diagnostic.contains("Passphrase:"));
            assert!(out.stdout.is_empty());
        }

        let (out, ()) = tokio::join!(async { f.unlock("home").output().await.unwrap() }, async {
            f.server.accept().await.unwrap().refuse();
        });
        assert_eq!(out.status.code(), Some(1));
        let diagnostic = String::from_utf8(out.stderr).unwrap();
        assert!(diagnostic.contains("unreachable"));
        assert!(!diagnostic.contains("Passphrase:"));

        let wrong = SecretKey::generate().public().to_string();
        let (out, ()) = tokio::join!(async { f.unlock(&wrong).output().await.unwrap() }, async {
            let _ = f.server.accept().await.unwrap().await;
        });
        assert_eq!(out.status.code(), Some(1));
        let diagnostic = String::from_utf8(out.stderr).unwrap();
        assert!(diagnostic.contains("identity verification failed"));
        assert!(!diagnostic.contains("Passphrase:"));
        let syntax = f
            .unlock("home")
            .arg("accidental-disposable-extra")
            .output()
            .await
            .unwrap();
        assert_eq!(syntax.status.code(), Some(2));
        assert!(!String::from_utf8_lossy(&syntax.stderr).contains("accidental-disposable-extra"));
    })
    .await
    .unwrap();
}

#[cfg(target_os = "linux")]
mod pty {
    use super::*;
    use peerunlock_core::network::receive_request;
    use peerunlock_protocol::{UnlockRequest, UnlockResult};
    use rustix::{
        fs::{Mode, OFlags, open},
        process::{Pid, Signal, kill_process},
        pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt},
        termios::{LocalModes, tcgetattr},
    };
    use std::os::fd::OwnedFd;
    use tokio::io::AsyncReadExt;

    struct Input {
        master: OwnedFd,
        slave: OwnedFd,
    }

    impl Input {
        fn new() -> Self {
            let master =
                openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC).unwrap();
            grantpt(&master).unwrap();
            unlockpt(&master).unwrap();
            let slave = open(
                ptsname(&master, Vec::new()).unwrap(),
                OFlags::RDONLY | OFlags::NOCTTY | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .unwrap();
            Self { master, slave }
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

    async fn prompt(f: &Fixture, target: &str, tty: &Input) -> tokio::process::Child {
        assert!(tty.echo());
        let mut child = f
            .unlock(target)
            .stdin(tty.slave.try_clone().unwrap())
            .spawn()
            .unwrap();
        let prompt = format!(
            "Authenticated server {} is awaiting unlock.\nPassphrase: ",
            f.server.id()
        );
        let mut seen = vec![0; prompt.len()];
        tokio::join!(
            f.status_reply(Message::StatusResponse(Status::Awaiting(ID))),
            async {
                child
                    .stderr
                    .as_mut()
                    .unwrap()
                    .read_exact(&mut seen)
                    .await
                    .unwrap();
            }
        );
        assert!(seen == prompt.as_bytes());
        child
    }

    #[tokio::test]
    async fn hidden_input_cancel_eof_signals_and_overflow_restore_echo() {
        let f = Fixture::new().await;
        timeout(CONNECT, async {
            let tty = Input::new();
            for (bytes, diagnostic) in [
                (b"fixture-prefix\x03".to_vec(), "cancelled"),
                (b"fixture-prefix\x04".to_vec(), "cancelled"),
                (
                    [b"fixture-prefix".repeat(20), vec![b'\n']].concat(),
                    "exceeds 255",
                ),
                (vec![b'\n'], "must contain"),
                (vec![], "cancelled"),
            ] {
                let child = prompt(&f, "home", &tty).await;
                if bytes.is_empty() {
                    kill_process(
                        Pid::from_raw(child.id().unwrap() as i32).unwrap(),
                        Signal::TERM,
                    )
                    .unwrap();
                } else {
                    tty.type_bytes(&bytes);
                }
                let out = child.wait_with_output().await.unwrap();
                assert_eq!(out.status.code(), Some(1));
                assert!(tty.echo());
                let stderr = String::from_utf8(out.stderr).unwrap();
                assert!(stderr.contains(diagnostic));
                assert!(!stderr.contains("fixture-prefix"));
                assert!(out.stdout.is_empty());
            }
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn human_entry_outlives_status_deadline_and_admission_can_change() {
        let f = Fixture::new().await;
        let tty = Input::new();
        timeout(CONNECT, async {
            let child = prompt(&f, "home", &tty).await;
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
            assert!(tty.echo());

            let child = prompt(&f, "home", &tty).await;
            drop(tty.master);
            let out = child.wait_with_output().await.unwrap();
            assert_eq!(out.status.code(), Some(1));
            assert!(String::from_utf8_lossy(&out.stderr).contains("passphrase not submitted"));
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn retained_pin_exact_bytes_results_and_interruption() {
        use UnlockResult::*;
        let f = Fixture::new().await;
        let tty = Input::new();
        let explicit = f.server.id().to_string();
        for (i, (result, code, diagnostic)) in [
            (Some(Unlocked), 0, "Disk unlocked."),
            (Some(Incorrect), 3, "Incorrect passphrase."),
            (Some(Stale), 4, "Stale unlock request."),
            (Some(NoPending), 4, "No pending"),
            (Some(Busy), 4, "in progress"),
            (Some(Unavailable), 4, "backend unavailable"),
            (
                Some(ObservedUnlocked),
                0,
                "Which attempt unlocked it is unknown.",
            ),
            (Some(NewRequest), 7, "new password request"),
            (Some(UnsupportedPassphrase), 4, "NUL byte"),
            (Some(Unknown), 5, "could not verify"),
            (None, 5, "interrupted"),
        ]
        .into_iter()
        .enumerate()
        {
            timeout(CONNECT, async {
                let child = prompt(&f, if i == 0 { "home" } else { &explicit }, &tty).await;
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
                if let Some(result) = result {
                    send.write_all(&Message::UnlockResult(result).frame())
                        .await
                        .unwrap();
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
                assert_eq!(out.status.code(), Some(code));
                assert!(tty.echo());
                let output = [out.stdout, out.stderr].concat();
                assert!(String::from_utf8_lossy(&output).contains(diagnostic));
                assert!(!String::from_utf8_lossy(&output).contains("fixture"));
            })
            .await
            .unwrap();
        }
        // All invocations exited and no retransmission is pending.
        assert!(
            timeout(std::time::Duration::from_millis(100), f.server.accept())
                .await
                .is_err()
        );
    }
}
