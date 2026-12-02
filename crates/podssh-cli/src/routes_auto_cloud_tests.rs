//! The tests of `--routes auto,cloud` (T-1095): the cloud that the DMI
//! files name, and each service's answer read from a fixture, as each
//! cloud's documentation shows it. No test asks a service: its address is
//! the VM's own.

use super::*;

fn words(nets: Vec<Net>) -> Vec<String> {
    nets.iter().map(Net::to_string).collect()
}

/// Each cloud by its own words in the DMI files, and none by a guess: a
/// Hyper-V VM of one's own says what Azure says but its asset tag.
#[test]
fn the_dmi_files_name_the_cloud() {
    let dmi = |sys_vendor: &str, product_name: &str, bios_version: &str, chassis_asset_tag: &str| Dmi {
        sys_vendor: sys_vendor.into(),
        product_name: product_name.into(),
        bios_vendor: String::new(),
        bios_version: bios_version.into(),
        chassis_asset_tag: chassis_asset_tag.into(),
    };
    let table: &[(Dmi, Option<Cloud>)] = &[
        (dmi("Amazon EC2", "m5.large", "1.0", "Amazon EC2"), Some(Cloud::Aws)),
        (dmi("Xen", "HVM domU", "4.11.amazon", ""), Some(Cloud::Aws)),
        (dmi("Google", "Google Compute Engine", "Google", ""), Some(Cloud::Gcp)),
        (dmi("Microsoft Corporation", "Virtual Machine", "Hyper-V UEFI Release v4.1", AZURE_TAG), Some(Cloud::Azure)),
        (dmi("Microsoft Corporation", "Virtual Machine", "Hyper-V UEFI Release v4.1", "0000-0000-0000"), None),
        (dmi("QEMU", "Standard PC (i440FX + PIIX, 1996)", "1.0", "OracleCloud.com"), Some(Cloud::Oci)),
        (dmi("QEMU", "Standard PC (Q35 + ICH9, 2009)", "rel-1.16", ""), None),
        (Dmi::default(), None),
    ];
    for (dmi, want) in table {
        assert_eq!(cloud_of(dmi), *want, "{dmi:?}");
    }
    let bios = Dmi { bios_vendor: "Amazon EC2".into(), ..Dmi::default() };
    assert_eq!(cloud_of(&bios), Some(Cloud::Aws));
}

/// AWS's token and MAC are read only in a form that a header and a path can
/// carry: a token with a space or a line break, or a MAC that is a path, is
/// refused, and the line names no token.
#[test]
fn aws_s_token_and_mac_are_checked_before_use() {
    assert_eq!(aws_token("AQAEAHk9Gx_example-token==\n").as_deref(), Ok("AQAEAHk9Gx_example-token=="));
    let long = "x".repeat(513);
    for wrong in ["", "  \n", "a b", "a\r\nX-Other: y", long.as_str()] {
        let refused = aws_token(wrong).expect_err(wrong);
        assert!(!refused.contains(wrong.trim()) || wrong.trim().is_empty(), "{refused}");
    }
    assert_eq!(aws_mac("0e:12:34:56:78:9A\n").as_deref(), Ok("0e:12:34:56:78:9a"));
    for wrong in ["", "../../etc", "0e:12:34:56:78", "0e:12:34:56:78:9g", "0e:12:34:56:78:9a:bc", "0e-12-34-56-78-9a"] {
        assert!(aws_mac(wrong).is_err(), "{wrong}");
    }
}

/// Each service's answer, in the form of its documentation, gives its
/// networks; a part that is no network, and an answer that is no JSON, give
/// none.
#[test]
fn each_service_s_answer_gives_its_networks() {
    assert_eq!(words(nets_of_lines("172.31.0.0/16\n10.0.0.0/16\n\nnope\n")), ["172.31.0.0/16", "10.0.0.0/16"]);
    let gcp = r#"[{"ip": "10.128.0.5", "subnetmask": "255.255.240.0", "network": "projects/1/networks/default"},
        {"ip": "10.1.2.3", "subnetmask": "255.0.255.0"}, {"ip": "nope", "subnetmask": "255.255.255.0"}, {}]"#;
    assert_eq!(words(gcp_nets(gcp)), ["10.128.0.0/20"]);
    let azure = r#"{"interface": [
        {"ipv4": {"ipAddress": [{"privateIpAddress": "10.1.0.4"}], "subnet": [{"address": "10.1.0.0", "prefix": "24"}]},
         "ipv6": {"ipAddress": [], "subnet": [{"address": "fd00:1::", "prefix": 64}]}},
        {"ipv4": {"subnet": [{"address": "10.2.0.0"}, {"address": "nope", "prefix": "24"}]}}]}"#;
    assert_eq!(words(azure_nets(azure)), ["10.1.0.0/24", "fd00:1::/64"]);
    let oci = r#"[{"vnicId": "ocid1.vnic.oc1..x", "privateIp": "10.0.0.2", "subnetCidrBlock": "10.0.0.0/24"},
        {"subnetCidrBlock": "nope"}, {}]"#;
    assert_eq!(words(oci_nets(oci)), ["10.0.0.0/24"]);
    for wrong in ["", "<html>", "{}", "[]", "null"] {
        assert!(gcp_nets(wrong).is_empty() && azure_nets(wrong).is_empty() && oci_nets(wrong).is_empty(), "{wrong}");
    }
}
