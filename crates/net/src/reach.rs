//! Opening a host to the internet and telling the host, in plain words,
//! whether friends can reach it.
//!
//! Only the host's own router is asked anything; no outside service is
//! contacted, unless the player names a STUN server for the public address
//! the router did not report. The router forwards the game port (UPnP IGD, then NAT-PMP) and
//! reports its outside address, and the host then probes that address over
//! the game port. A router that loops the probe back proves the path works;
//! one that does not leaves a "should work" verdict. A router whose outside
//! address is itself private or carrier-grade sits behind someone else's
//! NAT, and the host is told so, because no setting on their side helps.
use crate::{
    client::{HostPin, probe},
    invite::{host_key, invite},
    upnp::is_public,
};
use std::{
    net::{IpAddr, SocketAddr, UdpSocket},
    time::Duration,
};

/// Router forwards held open while a host runs. Dropping removes them.
pub enum Forward {
    Upnp(crate::upnp::PortMapping),
    NatPmp(crate::natpmp::Mapping),
}
impl Forward {
    pub fn renew_after(&self) -> Option<Duration> {
        match self {
            Self::Upnp(mapping) => mapping.renew_after(),
            Self::NatPmp(mapping) => Some(mapping.renew_after()),
        }
    }

    /// Blocking: extend the lease.
    pub fn renew(&mut self) -> anyhow::Result<()> {
        match self {
            Self::Upnp(mapping) => mapping.renew(),
            Self::NatPmp(mapping) => mapping.renew(),
        }
    }
    fn method(&self) -> &'static str {
        match self {
            Self::Upnp(_) => "UPnP",
            Self::NatPmp(_) => "NAT-PMP",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The host answered at its public address: confirmed.
    Reachable,
    /// The router opened the port, but could not be tested from inside.
    Likely,
    /// Behind a shared public address: outside players cannot connect.
    SharedAddress,
    /// The router did not open the port for us. This is not proof that
    /// friends cannot join: the port may already be forwarded by hand, and
    /// the game has no outside helper to test it.
    NeedsForward,
    /// This computer is not on a network that leads anywhere.
    Unknown,
}

/// Everything the check learned, for the host player and logs. Its `Debug`
/// output is safe to log and to paste into a bug report: addresses and
/// invites show only whether they exist.
#[derive(Clone)]
pub struct Report {
    pub verdict: Verdict,
    pub port: u16,
    /// This computer's address on the home network.
    pub local_ip: Option<IpAddr>,
    /// The address friends connect to, when the router reported it.
    pub public: Option<SocketAddr>,
    /// The router's own outside address, when it reported one.
    pub router_ip: Option<IpAddr>,
    /// How the port was opened ("UPnP", "NAT-PMP").
    pub method: Option<&'static str>,
    /// Why automatic forwarding failed.
    pub forward_error: Option<String>,
    /// The invite to share, when there is a public address.
    pub invite: Option<String>,
    /// The short join code for the public address ([`crate::address_code`]),
    /// typed by a friend instead of the invite.
    pub code: Option<String>,
    /// An invite at this PC's home network address, for players on the same
    /// network (and friends once the port is forwarded, with the public
    /// address swapped in).
    pub lan_invite: Option<String>,
}

impl std::fmt::Debug for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let set = |present: bool| if present { "<set>" } else { "none" };
        f.debug_struct("Report")
            .field("verdict", &self.verdict)
            .field("port", &self.port)
            .field("local_ip", &set(self.local_ip.is_some()))
            .field("public", &set(self.public.is_some()))
            .field("router_ip", &set(self.router_ip.is_some()))
            .field("method", &self.method)
            .field(
                "forward_error",
                &self.forward_error.as_deref().map(redact_addresses),
            )
            .field("invite", &set(self.invite.is_some()))
            .field("code", &set(self.code.is_some()))
            .field("lan_invite", &set(self.lan_invite.is_some()))
            .finish()
    }
}

/// Replaces every IPv4 address in `text` with `<ip>`; router errors often
/// quote the router's own address.
pub fn redact_addresses(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        let parts: Vec<&str> = run.trim_matches('.').split('.').collect();
        let address = parts.len() == 4
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.len() <= 3 && p.bytes().all(|b| b.is_ascii_digit()));
        if address {
            out.push_str("<ip>");
            out.extend(run.chars().rev().take_while(|c| *c == '.'));
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for ch in text.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            run.push(ch);
        } else {
            flush(&mut run, &mut out);
            out.push(ch);
        }
    }
    flush(&mut run, &mut out);
    out
}

impl Report {
    /// Plain sentences for the host player, most important first.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = self.verdict_lines();
        if let Some(code) = &self.code
            && !matches!(self.verdict, Verdict::SharedAddress | Verdict::Unknown)
        {
            lines.push(format!(
                "Or give friends your join code: {code} (they type it in Join Server)."
            ));
        }
        if self.invite.is_none()
            && let Some(lan) = &self.lan_invite
        {
            lines.push(format!("Players on your own network can join with: {lan}"));
        }
        lines
    }
    fn verdict_lines(&self) -> Vec<String> {
        let port = self.port;
        let invite = self.invite.as_deref().unwrap_or("");
        let here = self
            .local_ip
            .map_or("this PC".to_string(), |ip| format!("this PC ({ip})"));
        match self.verdict {
            Verdict::Reachable => vec![
                "Friends can join you over the internet: your game answered at your public address.".into(),
                format!("Share your invite: {invite}"),
            ],
            Verdict::Likely => {
                let mut lines = vec![format!(
                    "Your router opened port {port} ({}). Friends should be able to join; your router does not let the game test this from inside your home.",
                    self.method.unwrap_or("automatically")
                )];
                lines.push(if invite.is_empty() {
                    format!("Give friends your public IP address (your router's status page shows it) and port {port}.")
                } else {
                    format!("Share your invite: {invite}")
                });
                lines
            }
            Verdict::SharedAddress => vec![
                "Friends outside your home probably cannot join: your router did not report a publicly reachable address. This often means your provider or another router shares one public address.".into(),
                "Ask your provider for a public IP address, or play together through a virtual LAN tool such as Tailscale or ZeroTier. Players on your own network can still join.".into(),
            ],
            Verdict::NeedsForward => {
                let mut lines = vec![format!(
                    "The game could not open port {port} on your router by itself: it asked over UPnP and then NAT-PMP, and your router did not agree. Friends may still be able to join if you already forwarded this port; the game cannot test that from here."
                )];
                lines.push(format!(
                    "If friends cannot connect: turn on UPnP in your router's settings and host again, or forward UDP port {port} to {here} in the router, and allow Blockland ReImagined through Windows Firewall."
                ));
                lines.push(if invite.is_empty() {
                    format!("Friends then need your public IP address (your router's status page shows it) and port {port}.")
                } else {
                    format!("Share your invite: {invite}")
                });
                lines
            }
            Verdict::Unknown => vec![
                "This PC does not seem to be connected to a network, so friends cannot join yet.".into(),
            ],
        }
    }
}

/// How long the self-probe waits for the host's own public address.
const SELF_PROBE: Duration = Duration::from_secs(3);

/// Open `port` on the router and check whether the host serving
/// `certificate` on it can be reached. Returns the forward to hold for as
/// long as the host runs.
pub async fn open_and_check(port: u16, certificate: Vec<u8>) -> (Report, Option<Forward>) {
    open_and_check_with(port, certificate, None).await
}

/// [`open_and_check`], asking the STUN server `stun` (`host:port`) for the
/// public address when the router reported none.
pub async fn open_and_check_with(
    port: u16,
    certificate: Vec<u8>,
    stun: Option<&str>,
) -> (Report, Option<Forward>) {
    let local_ip = local_ip();
    let forward = tokio::task::spawn_blocking(move || open_forward(port, local_ip)).await;
    let (forward, forward_error) = match forward {
        Ok(Ok(forward)) => (Some(forward), None),
        Ok(Err(error)) => (None, Some(error)),
        Err(error) => (None, Some(error.to_string())),
    };
    let router_ip = forward.as_ref().and_then(|f| match f {
        Forward::Upnp(m) => m.external_ip,
        Forward::NatPmp(m) => m.external_ip.map(IpAddr::V4),
    });
    let external_port = match &forward {
        Some(Forward::NatPmp(m)) if m.external_port != 0 => m.external_port,
        _ => port,
    };
    let mut forward_error = forward_error;
    let mut router_ip = router_ip;
    if router_ip.is_none()
        && let Some(server) = stun.filter(|s| !s.trim().is_empty())
    {
        match crate::stun::public_ip(server.trim()).await {
            Ok(ip) => router_ip = Some(IpAddr::V4(ip)),
            Err(error) => {
                let note = format!("STUN: {error:#}");
                forward_error = Some(match forward_error {
                    Some(earlier) => format!("{earlier}; {note}"),
                    None => note,
                });
            }
        }
    }
    let public = router_ip
        .filter(|ip| is_public(*ip))
        .map(|ip| SocketAddr::new(ip, external_port));
    let reached = match public {
        Some(address) => probe(address, &HostPin::Key(host_key(&certificate)), SELF_PROBE)
            .await
            .is_ok(),
        None => false,
    };
    let verdict = verdict(local_ip.is_some(), reached, router_ip, forward.is_some());
    let report = Report {
        verdict,
        port,
        local_ip,
        public,
        router_ip,
        method: forward.as_ref().map(Forward::method),
        forward_error,
        invite: public.map(|address| invite(address, &certificate)),
        code: public.and_then(crate::address_code::encode),
        lan_invite: local_ip.map(|ip| invite(SocketAddr::new(ip, port), &certificate)),
    };
    (report, forward)
}

fn verdict(networked: bool, reached: bool, router_ip: Option<IpAddr>, forwarded: bool) -> Verdict {
    if reached {
        Verdict::Reachable
    } else if !networked {
        Verdict::Unknown
    } else if router_ip.is_some_and(|ip| !is_public(ip)) {
        // The router's own outside address is private or carrier-grade:
        // another router or the provider's NAT sits in front of it.
        Verdict::SharedAddress
    } else if forwarded {
        Verdict::Likely
    } else {
        Verdict::NeedsForward
    }
}

/// Ask the router to forward `port`: UPnP first, then NAT-PMP.
fn open_forward(port: u16, local_ip: Option<IpAddr>) -> Result<Forward, String> {
    let upnp = match crate::upnp::PortMapping::open(&[port]) {
        Ok(mapping) => return Ok(Forward::Upnp(mapping)),
        Err(error) => format!("{error:#}"),
    };
    let gateway = crate::natpmp::default_gateway().ok().or_else(|| {
        // Without a route table, guess the usual router address.
        match local_ip {
            Some(IpAddr::V4(ip)) => {
                let [a, b, c, _] = ip.octets();
                Some(std::net::Ipv4Addr::new(a, b, c, 1))
            }
            _ => None,
        }
    });
    match gateway.map(|g| crate::natpmp::Mapping::open(g, port, crate::upnp::LEASE_SECONDS)) {
        Some(Ok(mapping)) => Ok(Forward::NatPmp(mapping)),
        Some(Err(natpmp)) => Err(format!("{upnp}; {natpmp:#}")),
        None => Err(upnp),
    }
}

/// This computer's address on the network that leads to the internet.
pub fn local_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect(("192.0.2.1", 9)).ok()?;
    Some(socket.local_addr().ok()?.ip()).filter(|ip| !ip.is_unspecified())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }
    #[test]
    fn verdicts_follow_the_evidence() {
        let public = Some(ip("8.8.8.8"));
        assert_eq!(verdict(true, true, public, true), Verdict::Reachable);
        assert_eq!(verdict(true, false, public, true), Verdict::Likely);
        // Forwarded by a router that did not say its outside address.
        assert_eq!(verdict(true, false, None, true), Verdict::Likely);
        assert_eq!(verdict(true, false, None, false), Verdict::NeedsForward);
        // The router's outside address is private: someone else's NAT is in front.
        assert_eq!(
            verdict(true, false, Some(ip("100.72.1.2")), true),
            Verdict::SharedAddress
        );
        assert_eq!(
            verdict(true, false, Some(ip("10.0.0.2")), false),
            Verdict::SharedAddress
        );
        assert_eq!(verdict(false, false, None, false), Verdict::Unknown);
    }
    #[test]
    fn every_verdict_reads_as_plain_advice() {
        for verdict in [
            Verdict::Reachable,
            Verdict::Likely,
            Verdict::SharedAddress,
            Verdict::NeedsForward,
            Verdict::Unknown,
        ] {
            let report = Report {
                verdict,
                port: 28000,
                local_ip: Some(ip("192.168.1.23")),
                public: Some("203.0.113.10:28000".parse().unwrap()),
                router_ip: None,
                method: Some("UPnP"),
                forward_error: None,
                invite: Some("bri://203.0.113.10:28000/key".into()),
                code: None,
                lan_invite: Some("bri://192.168.1.23:28000/key".into()),
            };
            let text = report.lines().join(" ");
            assert!(!text.is_empty());
            match verdict {
                Verdict::Reachable | Verdict::Likely => assert!(text.contains("bri://"), "{text}"),
                Verdict::NeedsForward => {
                    assert!(
                        text.contains("UDP port 28000") && text.contains("192.168.1.23"),
                        "{text}"
                    )
                }
                _ => assert!(!text.contains("bri://"), "{text}"),
            }
        }
    }
    fn report(verdict: Verdict) -> Report {
        Report {
            verdict,
            port: 28000,
            local_ip: Some(ip("192.168.1.23")),
            public: Some("203.0.113.10:28000".parse().unwrap()),
            router_ip: Some(ip("203.0.113.10")),
            method: None,
            forward_error: Some("UPnP: no gateway at http://192.168.1.1:5000/rootDesc.xml".into()),
            invite: Some("bri://203.0.113.10:28000/SECRETKEY".into()),
            code: Some("SECRET-CODE".into()),
            lan_invite: Some("bri://192.168.1.23:28000/SECRETKEY".into()),
        }
    }
    /// A router that refuses UPnP and NAT-PMP (the blocked condition) gets
    /// manual steps, and no sentence claims the host is unreachable.
    #[test]
    fn a_blocked_router_gets_manual_steps_without_a_false_unreachable_claim() {
        let text = report(Verdict::NeedsForward).lines().join(" ");
        assert!(text.contains("UPnP") && text.contains("NAT-PMP"), "{text}");
        assert!(text.contains("forward UDP port 28000"), "{text}");
        assert!(text.contains("Windows Firewall"), "{text}");
        assert!(text.contains("may still be able to join"), "{text}");
        assert!(!text.contains("cannot join yet"), "{text}");
        // A normally working router says so plainly instead.
        let ok = report(Verdict::Reachable).lines().join(" ");
        assert!(ok.contains("Friends can join"), "{ok}");
        assert!(!ok.contains("forward UDP"), "{ok}");
    }
    #[test]
    fn a_join_code_is_offered_only_where_friends_can_use_it() {
        for verdict in [Verdict::Reachable, Verdict::Likely, Verdict::NeedsForward] {
            let text = report(verdict).lines().join(" ");
            assert!(
                text.contains("join code: SECRET-CODE"),
                "{verdict:?}: {text}"
            );
        }
        for verdict in [Verdict::SharedAddress, Verdict::Unknown] {
            let text = report(verdict).lines().join(" ");
            assert!(!text.contains("SECRET-CODE"), "{verdict:?}: {text}");
        }
    }
    /// What goes to the console, logs and bug reports carries no address or
    /// invite key.
    #[test]
    fn the_logged_report_leaks_no_address_or_invite() {
        let logged = format!("{:?}", report(Verdict::NeedsForward));
        for secret in [
            "SECRETKEY",
            "203.0.113.10",
            "192.168.1.23",
            "192.168.1.1",
            "bri://",
        ] {
            assert!(!logged.contains(secret), "{secret} leaked: {logged}");
        }
        assert!(
            logged.contains("NeedsForward") && logged.contains("28000"),
            "{logged}"
        );
        assert!(
            logged.contains("no gateway at http://<ip>:5000"),
            "{logged}"
        );
        assert_eq!(redact_addresses("v1.2.3 at 10.0.0.1."), "v1.2.3 at <ip>.");
    }
    #[test]
    fn without_a_public_address_the_host_still_gets_a_home_network_invite() {
        let report = Report {
            verdict: Verdict::NeedsForward,
            port: 28000,
            local_ip: Some(ip("192.168.88.254")),
            public: None,
            router_ip: None,
            method: None,
            forward_error: Some("no UPnP router".into()),
            invite: None,
            code: None,
            lan_invite: Some("bri://192.168.88.254:28000/key".into()),
        };
        let text = report.lines().join(" ");
        assert!(
            text.contains("forward UDP port 28000 to this PC (192.168.88.254)"),
            "{text}"
        );
        assert!(
            text.contains("own network can join with: bri://192.168.88.254:28000/key"),
            "{text}"
        );
    }
}
