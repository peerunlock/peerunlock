use super::*;

#[test]
fn serve_listener_arguments() {
    let id = SecretKey::generate().public().to_string();
    let parse = |flags: &[&str]| {
        serve_command().try_get_matches_from(
            ["serve", "--authorized-peer", &id]
                .into_iter()
                .chain(flags.iter().copied()),
        )
    };
    let defaults = parse(&[]).unwrap();
    assert_eq!(defaults.get_one::<u16>("listen-port"), Some(&61212));
    assert!(!defaults.get_flag("direct-only"));
    assert_eq!(
        defaults
            .get_many::<IpAddr>("listen-address")
            .unwrap()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["0.0.0.0", "::"]
    );
    let single = parse(&[
        "--listen-address",
        "::1",
        "--listen-port",
        "0",
        "--direct-only",
    ])
    .unwrap();
    assert_eq!(
        single.get_many::<IpAddr>("listen-address").unwrap().len(),
        1
    );
    assert_eq!(single.get_one::<u16>("listen-port"), Some(&0));
    assert!(single.get_flag("direct-only"));
    for ip in ["", "host", "[::1]", "192.0.2.1/24", "fe80::1%2"] {
        assert!(parse(&["--listen-address", ip]).is_err(), "{ip}");
    }
    assert!(parse(&["--listen-address"]).is_err());
    assert!(parse(&["--listen-port", "65536"]).is_err());
}
