//! Where a WebSocket of an app may go, by its grants and by the addresses behind its name.
use exact_service_http::SocketGrants;
use std::net::IpAddr;

const FEED: &str = "net.websocket wss://feed.test";

fn dials(grants: &[&str], url: &str, ips: &[&str]) -> Result<Vec<String>, String> {
    let lines: Vec<_> = grants.iter().map(|line| line.to_string()).collect();
    let ips: Vec<IpAddr> = ips.iter().map(|ip| ip.parse().unwrap()).collect();
    let addresses = SocketGrants::parse(&lines)?.addresses(url, |_| Ok(ips))?;
    Ok(addresses.iter().map(|a| a.to_string()).collect())
}

#[test]
fn a_socket_dials_the_addresses_that_its_grants_admit() {
    for (grants, url, ips, dialed) in [
        (
            &[FEED][..],
            "wss://feed.test/a",
            &["1.1.1.1", "2606:4700::1"][..],
            &["1.1.1.1:443", "[2606:4700::1]:443"][..],
        ),
        (
            &[FEED, "net.websocket local-network"],
            "wss://feed.test",
            &["10.0.0.1"],
            &["10.0.0.1:443"],
        ),
        (
            &[FEED, "net.websocket wss://10.0.0.1"],
            "wss://feed.test",
            &["10.0.0.1"],
            &["10.0.0.1:443"],
        ),
        (
            &["net.websocket ws://127.0.0.1:3210"],
            "ws://127.0.0.1:3210",
            &["127.0.0.1"],
            &["127.0.0.1:3210"],
        ),
    ] {
        assert_eq!(dials(grants, url, ips).unwrap(), dialed, "{url}");
    }
}

#[test]
fn a_socket_refuses_every_other_address() {
    let every = &[FEED, "net.websocket local-network development"][..];
    for (grants, ips, why) in [
        (
            &[FEED][..],
            &["10.0.0.1"][..],
            "Add `net.websocket local-network`",
        ),
        (
            &[FEED],
            &["1.1.1.1", "192.168.1.4"],
            "Add `net.websocket local-network`",
        ),
        (&[FEED], &["127.0.0.1"], "outside `grants`"),
        (&[FEED], &["::ffff:127.0.0.1"], "outside `grants`"),
        (&[FEED], &["100.64.0.1"], "outside `grants`"),
        // The grant of another capability, port or scheme.
        (&[FEED, "net.fetch https://10.0.0.1"], &["10.0.0.1"], "Add"),
        (
            &[FEED, "net.websocket wss://10.0.0.1:8443"],
            &["10.0.0.1"],
            "Add",
        ),
        (every, &["169.254.169.254"], "outside `grants`"),
        (
            &[FEED, "net.websocket wss://169.254.169.254"],
            &["169.254.169.254"],
            "outside `grants`",
        ),
        (
            &[FEED, "net.websocket wss://100.100.100.200"],
            &["100.100.100.200"],
            "outside `grants`",
        ),
        (every, &["100.100.100.200"], "outside `grants`"),
        (every, &["fd00:ec2::254"], "outside `grants`"),
        (
            &["net.websocket wss://other.test"],
            &["1.1.1.1"],
            "no `net.websocket` line",
        ),
        (
            &["net.fetch https://feed.test"],
            &["1.1.1.1"],
            "no `net.websocket` line",
        ),
        (&[FEED], &[], "no addresses"),
    ] {
        let refused = dials(grants, "wss://feed.test", ips).unwrap_err();
        assert!(refused.contains(why), "{ips:?}: {refused}");
    }
}
