//! `springtail` command line tool.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match springtail_cli::run(&args) {
        Ok(line) => println!("{line}"),
        Err(springtail_cli::UsageError(msg)) => {
            eprintln!("springtail: {msg}\n\n{}", springtail_cli::USAGE);
            std::process::exit(2);
        }
    }
}
