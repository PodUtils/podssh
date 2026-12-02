//! `podssh node --routes auto,cloud` (T-1095): the network of the cloud
//! whose VM this host is, from that cloud's metadata service, beside the
//! kernel's routes of `crate::routes_auto`. A VM on a cloud often has a
//! route to its own subnet alone (GCP gives a `/32` and a gateway), while
//! the network that it reaches is the VPC's.
//!
//! The service is asked only when `/sys/class/dmi/id` names the VM's maker
//! as one of the four clouds; one service, within 1 s in all, on one TCP
//! connection to `169.254.169.254:80` where the service keeps it open. The
//! address is on the VM's own link, so no proxy is between. This is a
//! connection beside the node's road, which the user asks for by the word
//! `cloud` alone (the entry's Decision: a ruling of the owner on rule 2 of
//! `AGENTS.md`). A step that fails is one line, and the node goes on.
//!
//! - AWS: IMDSv2, a token by `PUT /latest/api/token` (60 s), then the MAC
//!   of the first interface, then its VPC's `vpc-ipv4-cidr-blocks`.
//! - GCP: each interface's address and subnet mask.
//! - Azure: each interface's subnets (`/metadata/instance/network`).
//! - OCI: each VNIC's `subnetCidrBlock` (`/opc/v2/vnics/`).

use std::io::Write;
use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

use serde_json::Value;
use tokio::net::TcpStream;

use crate::routes_auto::{say, text_of, Found, Net};

/// Each cloud's metadata service: link-local, on the VM's own host.
const METADATA: &str = "169.254.169.254:80";
/// The bound on the whole read, each step and each connection in it.
const LIMIT: Duration = Duration::from_secs(1);
const MAX_BODY: usize = 64 * 1024;
/// Where Linux names the maker of the machine.
const DMI: &str = "/sys/class/dmi/id";
/// The chassis asset tag of each Azure VM; Hyper-V's own VMs have another.
const AZURE_TAG: &str = "7783-7084-3265-9085-8269-3286-77";
const GCP_PATH: &str = "/computeMetadata/v1/instance/network-interfaces/?recursive=true";
const AZURE_PATH: &str = "/metadata/instance/network?api-version=2021-02-01";
const OCI_PATH: &str = "/opc/v2/vnics/";

/// A cloud whose metadata service podssh reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cloud {
    Aws,
    Gcp,
    Azure,
    Oci,
}

impl Cloud {
    fn name(self) -> &'static str {
        match self {
            Cloud::Aws => "AWS",
            Cloud::Gcp => "GCP",
            Cloud::Azure => "Azure",
            Cloud::Oci => "OCI",
        }
    }

    /// What its answer names.
    fn network(self) -> &'static str {
        match self {
            Cloud::Aws => "the VPC",
            _ => "the subnet",
        }
    }

    /// The `Host` of its requests.
    fn host(self) -> &'static str {
        match self {
            Cloud::Gcp => "metadata.google.internal",
            _ => "169.254.169.254",
        }
    }
}

/// The files of `/sys/class/dmi/id` that name a VM's maker, each trimmed;
/// empty where missing.
#[derive(Debug, Default, Clone)]
pub(crate) struct Dmi {
    pub sys_vendor: String,
    pub product_name: String,
    pub bios_vendor: String,
    pub bios_version: String,
    pub chassis_asset_tag: String,
}

/// The cloud whose VM `dmi` names, if one of the four: by the words that
/// each cloud writes there, and never by a guess.
pub(crate) fn cloud_of(dmi: &Dmi) -> Option<Cloud> {
    let amazon = |text: &str| text.to_ascii_lowercase().contains("amazon");
    if dmi.chassis_asset_tag == "OracleCloud.com" {
        Some(Cloud::Oci)
    } else if dmi.chassis_asset_tag == AZURE_TAG {
        Some(Cloud::Azure)
    } else if amazon(&dmi.sys_vendor) || amazon(&dmi.bios_vendor) || amazon(&dmi.bios_version) {
        Some(Cloud::Aws)
    } else if dmi.sys_vendor == "Google" || dmi.product_name.contains("Google Compute Engine") {
        Some(Cloud::Gcp)
    } else {
        None
    }
}

fn dmi() -> Dmi {
    let read = |name: &str| text_of(&format!("{DMI}/{name}")).map(|text| text.trim().to_string()).unwrap_or_default();
    Dmi {
        sys_vendor: read("sys_vendor"),
        product_name: read("product_name"),
        bios_vendor: read("bios_vendor"),
        bios_version: read("bios_version"),
        chassis_asset_tag: read("chassis_asset_tag"),
    }
}

/// The networks of this VM's cloud, each a line of the caller's; none, with
/// a line, where it is no VM of the four, or the read fails.
pub(crate) fn find(err: &mut dyn Write) -> Vec<Found> {
    if podssh_relay::open::offline() {
        say(err, &format!("cloud: {}", podssh_relay::open::offline_line()));
        return Vec::new();
    }
    let Some(cloud) = cloud_of(&dmi()) else {
        say(err, &format!("cloud: {DMI} names no VM of AWS, GCP, Azure or OCI, so no metadata service is asked"));
        return Vec::new();
    };
    // A runtime cannot start inside another one's thread.
    if tokio::runtime::Handle::try_current().is_ok() {
        say(err, "cloud: not asked here, inside a runtime that runs already");
        return Vec::new();
    }
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(e) => {
            say(err, &format!("cloud: no async runtime: {}", podssh_ws::text::said(&e)));
            return Vec::new();
        }
    };
    let service = format!("{}'s metadata service", cloud.name());
    let answer = runtime.block_on(async { tokio::time::timeout(LIMIT, ask(cloud)).await });
    let nets = match answer {
        Ok(Ok(nets)) => nets,
        Ok(Err(why)) => {
            say(err, &format!("cloud: {service}: {why}; its network is not found"));
            return Vec::new();
        }
        Err(_) => {
            say(
                err,
                &format!("cloud: {service} gave no answer within {} s; its network is not found", LIMIT.as_secs()),
            );
            return Vec::new();
        }
    };
    if nets.is_empty() {
        say(err, &format!("cloud: {service} answered with no network that podssh reads"));
    }
    let from = format!("{service}, {}", cloud.network());
    nets.into_iter().map(|net| Found { net, from: from.clone() }).collect()
}

/// The steps of `cloud`'s service, on one connection where it stays open.
async fn ask(cloud: Cloud) -> Result<Vec<Net>, String> {
    let mut link = Link { host: cloud.host(), stream: None };
    Ok(match cloud {
        Cloud::Aws => {
            let ttl = [("X-aws-ec2-metadata-token-ttl-seconds", "60")];
            let token = aws_token(&link.get("PUT", "/latest/api/token", &ttl).await?)?;
            // The token goes in no line: a refusal names the path alone.
            let with = [("X-aws-ec2-metadata-token", token.as_str())];
            let mac = aws_mac(&link.get("GET", "/latest/meta-data/mac", &with).await?)?;
            let path = format!("/latest/meta-data/network/interfaces/macs/{mac}/vpc-ipv4-cidr-blocks");
            nets_of_lines(&link.get("GET", &path, &with).await?)
        }
        Cloud::Gcp => gcp_nets(&link.get("GET", GCP_PATH, &[("Metadata-Flavor", "Google")]).await?),
        Cloud::Azure => azure_nets(&link.get("GET", AZURE_PATH, &[("Metadata", "true")]).await?),
        Cloud::Oci => oci_nets(&link.get("GET", OCI_PATH, &[("Authorization", "Bearer Oracle")]).await?),
    })
}

/// One connection to the service, kept between steps while it stays open.
struct Link {
    host: &'static str,
    stream: Option<TcpStream>,
}

impl Link {
    /// The body of a `200` answer to `method path`; why not, else.
    async fn get(&mut self, method: &str, path: &str, headers: &[(&str, &str)]) -> Result<String, String> {
        let mut stream = match self.stream.take() {
            Some(stream) => stream,
            None => {
                TcpStream::connect(METADATA).await.map_err(|e| format!("{METADATA}: {}", podssh_ws::text::said(&e)))?
            }
        };
        let response = podssh_ws::http::exchange(&mut stream, method, self.host, path, headers, b"", MAX_BODY)
            .await
            .map_err(|e| format!("{path}: {}", podssh_ws::text::said(&e)))?;
        if response.status != 200 {
            return Err(format!("{path}: HTTP {}", response.status));
        }
        let close =
            response.headers.iter().any(|(name, value)| name == "connection" && value.eq_ignore_ascii_case("close"));
        if !close {
            self.stream = Some(stream);
        }
        String::from_utf8(response.body).map_err(|_| format!("{path}: the answer is not UTF-8"))
    }
}

/// AWS's token, as a header can carry it: printable, with no space.
pub(crate) fn aws_token(text: &str) -> Result<String, String> {
    let token = text.trim();
    match !token.is_empty() && token.len() <= 512 && token.bytes().all(|b| b.is_ascii_graphic()) {
        true => Ok(token.to_string()),
        false => Err("/latest/api/token: the answer is no token".into()),
    }
}

/// AWS's MAC of the first interface, as a part of a path may hold it: six
/// pairs of hex digits, by colons.
pub(crate) fn aws_mac(text: &str) -> Result<String, String> {
    let mac = text.trim();
    let pairs: Vec<&str> = mac.split(':').collect();
    let each = pairs.iter().all(|pair| pair.len() == 2 && pair.bytes().all(|b| b.is_ascii_hexdigit()));
    match pairs.len() == 6 && each {
        true => Ok(mac.to_ascii_lowercase()),
        false => Err("/latest/meta-data/mac: the answer is no MAC".into()),
    }
}

/// The ranges of an answer of one range a line, as AWS writes a list.
pub(crate) fn nets_of_lines(text: &str) -> Vec<Net> {
    text.lines().map(str::trim).filter(|line| !line.is_empty()).filter_map(Net::parse).collect()
}

/// GCP's interfaces: each `ip` with its `subnetmask`.
pub(crate) fn gcp_nets(text: &str) -> Vec<Net> {
    let Ok(Value::Array(interfaces)) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    let net = |interface: &Value| {
        let ip: Ipv4Addr = interface["ip"].as_str()?.parse().ok()?;
        let mask = u32::from(interface["subnetmask"].as_str()?.parse::<Ipv4Addr>().ok()?);
        // A mask whose ones are not all first names no prefix.
        (mask.count_ones() == mask.leading_ones()).then_some(())?;
        Net::new(IpAddr::V4(ip), mask.leading_ones() as u8)
    };
    interfaces.iter().filter_map(net).collect()
}

/// Azure's interfaces: each subnet of each family, `address` and `prefix`
/// (a string in its answer; a number is read too).
pub(crate) fn azure_nets(text: &str) -> Vec<Net> {
    let Ok(doc) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    let Some(interfaces) = doc["interface"].as_array() else { return Vec::new() };
    let mut found = Vec::new();
    for family in interfaces.iter().flat_map(|interface| [&interface["ipv4"], &interface["ipv6"]]) {
        for subnet in family["subnet"].as_array().map(Vec::as_slice).unwrap_or_default() {
            let prefix = match &subnet["prefix"] {
                Value::String(text) => text.clone(),
                Value::Number(number) => number.to_string(),
                _ => continue,
            };
            let Some(address) = subnet["address"].as_str() else { continue };
            found.extend(Net::parse(&format!("{address}/{prefix}")));
        }
    }
    found
}

/// OCI's VNICs: each `subnetCidrBlock`.
pub(crate) fn oci_nets(text: &str) -> Vec<Net> {
    let Ok(Value::Array(vnics)) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    vnics.iter().filter_map(|vnic| Net::parse(vnic["subnetCidrBlock"].as_str()?)).collect()
}

#[cfg(test)]
#[path = "routes_auto_cloud_tests.rs"]
mod tests;
