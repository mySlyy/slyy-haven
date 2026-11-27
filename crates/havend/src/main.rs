//! `havend` runs the daemon; the same binary called `haven` (or `havend <cmd>`)
//! is the CLI. One binary keeps the install small.

mod paths;
mod peer;
mod server;

use haven_core::json::Value;
use haven_core::rpc;
use std::io::{BufReader, BufWriter};
use std::os::unix::net::UnixStream;
use std::process::ExitCode;

const USAGE: &str = "usage: haven <status|version|socket>\n       havend [serve]";

fn main() -> ExitCode {
    let mut args = std::env::args();
    let argv0 = args.next().unwrap_or_default();
    let cmd = args.next();
    let is_cli = argv0.rsplit('/').next() == Some("haven");
    match (is_cli, cmd.as_deref()) {
        (false, None) | (_, Some("serve")) => serve(),
        (_, Some("status")) => status(),
        (_, Some("version")) => {
            println!("havend {} ({})", env!("CARGO_PKG_VERSION"), rpc::PROTOCOL);
            ExitCode::SUCCESS
        }
        (_, Some("socket")) => {
            println!("{}", paths::socket_path().display());
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn serve() -> ExitCode {
    let path = paths::socket_path();
    let listener = match server::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("havend: cannot bind {}: {e}", path.display());
            return ExitCode::FAILURE;
        }
    };
    eprintln!(
        "havend {} listening on {}",
        env!("CARGO_PKG_VERSION"),
        path.display()
    );
    match server::serve(listener) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("havend: {e}");
            ExitCode::FAILURE
        }
    }
}

fn status() -> ExitCode {
    let path = paths::socket_path();
    let stream = match UnixStream::connect(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("haven: not running ({}: {e})", path.display());
            return ExitCode::FAILURE;
        }
    };
    let run = || -> std::io::Result<String> {
        let mut r = BufReader::new(stream.try_clone()?);
        let mut w = BufWriter::new(stream);
        let params = Value::obj([
            ("protocol", Value::str(rpc::PROTOCOL)),
            ("app", Value::obj([("name", Value::str("haven-cli"))])),
        ]);
        rpc::write_message(&mut w, &rpc::request(1, "haven/initialize", params))?;
        let mut buf = Vec::new();
        rpc::read_message(&mut r, &mut buf)?
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "no reply"))
    };
    match run() {
        Ok(reply) => {
            println!("{reply}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("haven: {e}");
            ExitCode::FAILURE
        }
    }
}
