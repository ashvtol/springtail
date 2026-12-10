//! Builds the port → service and service → category maps (moved from Sniffnet's build.rs).
#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::HashSet;
use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;

use sniffnet_packet_parser::Protocol;

include!("./src/service_query.rs");

const SERVICES: &str = "./data/services.txt";
const CATEGORIES: &str = "./data/categories.txt";

fn data_lines(path: &str) -> impl Iterator<Item = String> {
    BufReader::new(File::open(path).unwrap())
        .lines()
        .map(Result::unwrap)
        .filter(|l| !l.trim().is_empty() && !l.trim().starts_with('#'))
}

fn main() {
    println!("cargo:rerun-if-changed={SERVICES}");
    println!("cargo:rerun-if-changed={CATEGORIES}");
    let out = env::var("OUT_DIR").unwrap();

    let mut services = phf_codegen::Map::new();
    let mut names = HashSet::new();
    let mut n = 0;
    for line in data_lines(SERVICES) {
        let mut parts = line.split('\t');
        let name = parts.next().unwrap().trim().to_owned();
        assert!(
            !name.is_empty() && name.is_ascii() && !name.contains(' '),
            "bad service name {name}"
        );
        let mut q = parts.next().unwrap().split('/');
        let port: u16 = q.next().unwrap().parse().unwrap();
        let proto = match q.next().unwrap() {
            "tcp" => Protocol::Tcp,
            "udp" => Protocol::Udp,
            p => panic!("bad protocol {p}"),
        };
        services.entry(ServiceQuery(port, proto), format!("\"{name}\""));
        names.insert(name);
        n += 1;
    }
    // IANA's registry (scripts/update-services.py) has about 11,500 TCP/UDP entries.
    assert!(n > 10_000, "services.txt looks truncated: {n} entries");
    let mut f = BufWriter::new(File::create(Path::new(&out).join("services.rs")).unwrap());
    writeln!(f, "#[allow(clippy::unreadable_literal)]\nstatic SERVICES: phf::Map<ServiceQuery, &'static str> = {};", services.build()).unwrap();

    let mut cats = phf_codegen::Map::new();
    let mut n = 0;
    for line in data_lines(CATEGORIES) {
        let mut parts = line.split('\t');
        let name = parts.next().unwrap().trim().to_owned();
        let cat = parts.next().unwrap().trim();
        let variant = match cat {
            "web" => "Web",
            "email" => "Email",
            "chat" => "Chat",
            "media" => "Media",
            "files" => "Files",
            "storage" => "Storage",
            "database" => "Database",
            "remote" => "Remote",
            "management" => "Management",
            "discovery" => "Discovery",
            "network" => "Network",
            "vpn" => "Vpn",
            "identity" => "Identity",
            "printing" => "Printing",
            "gaming" => "Gaming",
            "industrial" => "Industrial",
            "development" => "Development",
            "middleware" => "Middleware",
            "security" => "Security",
            "licensing" => "Licensing",
            "other" => "Other",
            c => panic!("bad category {c}"),
        };
        // categories.txt is Sniffnet's list; names IANA doesn't use are skipped, and IANA
        // names it doesn't list fall back to ServiceCategory::Other at lookup time.
        if names.remove(&name) {
            cats.entry(name, format!("ServiceCategory::{variant}"));
            n += 1;
        }
    }
    assert!(n > 5_000, "too few categorised services: {n}");
    let mut f =
        BufWriter::new(File::create(Path::new(&out).join("service_categories.rs")).unwrap());
    writeln!(f, "#[allow(clippy::unreadable_literal)]\nstatic SERVICE_CATEGORIES: phf::Map<&'static str, ServiceCategory> = {};", cats.build()).unwrap();
}
