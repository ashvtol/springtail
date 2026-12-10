//! Manual check of downloads (not run in CI):
//! `cargo run -p springtail-ui --example fetch_check -- <url> [etag]` fetches a URL;
//! `... -- --catalogue <key> <dir>` adds a catalogue list, downloads and parses it.
use springtail_rules::library::Library;
use springtail_rules::sync::{self, DirCopies, Fetched, Fetcher, Validators};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let fetcher = springtail_ui::net::HttpFetcher::default();
    if args.first().map(String::as_str) == Some("--catalogue") {
        let (key, dir) = (&args[1], &args[2]);
        let mut lib = Library::default();
        let id = sync::add_from_catalogue(&mut lib, key).expect("known key");
        lib.set_blocklist_enabled(id, true);
        let now = springtail_rules::model::Timestamp(1);
        sync::refresh_due(&mut lib, &fetcher, &DirCopies(dir.into()), now);
        let b = lib.blocklist(id).expect("entry");
        println!(
            "{}: {:?} entries, {} invalid, format {:?}, error {:?}",
            b.name, b.entries, b.invalid_count, b.format, b.error
        );
        for l in b.invalid.iter().take(3) {
            println!("  line {}: {}", l.line, l.text);
        }
        return;
    }
    let v = Validators {
        etag: args.get(1).cloned(),
        last_modified: None,
    };
    match fetcher.fetch(&args[0], &v) {
        Ok(Fetched::NotModified) => println!("304 not modified"),
        Ok(Fetched::Body {
            text,
            etag,
            last_modified,
        }) => println!(
            "{} bytes, etag {etag:?}, last-modified {last_modified:?}",
            text.len()
        ),
        Err(e) => println!("error: {e}"),
    }
}
