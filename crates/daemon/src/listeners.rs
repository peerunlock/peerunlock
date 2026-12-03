//! Server UDP listeners and independent connectivity mode.
use iroh::{
    Endpoint, SecretKey,
    endpoint::{BindError, Builder, presets},
};
use peerunlock_core::network::{CONNECT, configured_endpoint};
use rustix::io::Errno;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use tokio::time::timeout;

pub(crate) struct Listeners {
    listen_port: u16,
    addresses: Vec<IpAddr>,
    direct_only: bool,
}

impl Listeners {
    pub(crate) fn new(
        listen_port: u16,
        addresses: Vec<IpAddr>,
        direct_only: bool,
    ) -> Result<Self, &'static str> {
        if addresses.is_empty() {
            return Err("at least one listen address is required");
        }
        for (i, ip) in addresses.iter().enumerate() {
            if ip.is_multicast()
                || *ip == IpAddr::V4(Ipv4Addr::BROADCAST)
                || matches!(ip, IpAddr::V6(v6) if v6.to_ipv4_mapped().is_some() || v6.is_unicast_link_local())
            {
                return Err(
                    "listen address must be unicast or wildcard, without an IPv6 scope or IPv4 mapping",
                );
            }
            if addresses[..i]
                .iter()
                .any(|prev| prev.is_ipv4() == ip.is_ipv4())
            {
                return Err("supply at most one listen address per IP family");
            }
        }
        Ok(Self {
            listen_port,
            addresses,
            direct_only,
        })
    }

    fn builder(&self, addresses: &[IpAddr]) -> Result<Builder, String> {
        let preset = if self.direct_only {
            Endpoint::builder(presets::Minimal)
        } else {
            Endpoint::builder(presets::N0)
        };
        let mut builder = preset.clear_ip_transports();
        for &ip in addresses {
            builder = builder
                .bind_addr((ip, self.listen_port))
                .map_err(|_| format!("invalid UDP listener {ip}"))?;
        }
        Ok(builder.alpns(vec![peerunlock_protocol::ALPN.to_vec()]))
    }

    pub(crate) async fn bind(&self, key: SecretKey) -> Result<Endpoint, String> {
        let requested = &self.addresses[..];
        eprintln!(
            "UDP listen addresses {requested:?}, port {}, mode {}",
            self.listen_port,
            if self.direct_only {
                "direct-only"
            } else {
                "direct and relay"
            }
        );
        let ipv4 = [IpAddr::V4(Ipv4Addr::UNSPECIFIED)];
        // Iroh binds in builder order. Detect missing IPv6 before acquiring the
        // IPv4 port, so the fallback never has to release and reacquire it.
        let ipv6_first = [IpAddr::V6(Ipv6Addr::UNSPECIFIED), ipv4[0]];
        let dual_wildcard = requested.len() == 2 && requested.iter().all(IpAddr::is_unspecified);
        timeout(CONNECT, async {
            // Bind all sockets as required. Iroh's optional BindOpts would also swallow
            // port collisions. Only the dual wildcard policy tolerates a missing IPv6 stack.
            let ipv4_key = dual_wildcard.then(|| key.clone());
            let mut expected = if dual_wildcard {
                &ipv6_first[..]
            } else {
                requested
            };
            let mut result = configured_endpoint(self.builder(expected)?, key)
                .bind()
                .await;
            if let (Some(key), Err(BindError::Sockets { source, .. })) = (ipv4_key, &result)
                && matches!(
                    Errno::from_io_error(source),
                    Some(Errno::AFNOSUPPORT | Errno::PROTONOSUPPORT | Errno::ADDRNOTAVAIL)
                )
            {
                eprintln!("Dual wildcard bind unavailable ({source}), trying IPv4 wildcard only");
                expected = &ipv4;
                result = configured_endpoint(self.builder(expected)?, key)
                    .bind()
                    .await;
            }
            let ep = result.map_err(|err| match err {
                BindError::Sockets { source, .. } => {
                    format!(
                        "cannot bind UDP {expected:?} port {}: {source}",
                        self.listen_port
                    )
                }
                _ => "cannot initialize endpoint; check local network configuration".into(),
            })?;
            let bound = ep.bound_sockets();
            if bound.len() != expected.len()
                || !expected.iter().all(|ip| {
                    bound.iter().any(|a| {
                        a.ip() == *ip
                            && a.port() != 0
                            && (self.listen_port == 0 || a.port() == self.listen_port)
                    })
                })
            {
                ep.close().await;
                return Err(format!(
                    "unexpected UDP sockets {bound:?} for {expected:?} port {}",
                    self.listen_port
                ));
            }
            Ok(ep)
        })
        .await
        .map_err(|_| "endpoint setup timed out; check local networking")?
    }
}
