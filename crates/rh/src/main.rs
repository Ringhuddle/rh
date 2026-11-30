//! The `rh` binary: runs [`rh_cli::run`] with this process's arguments,
//! environment and standard streams, and exits with its code.

use std::io::IsTerminal;

#[tokio::main]
async fn main() {
    let stdin = std::io::stdin();
    let stdin_is_terminal = stdin.is_terminal();
    let mut stdin = stdin.lock();
    let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
    let mut io = rh_cli::Io {
        env: rh_cli::config::process_env(),
        stdin: &mut stdin,
        stdin_is_terminal,
        out: &mut out,
        err: &mut err,
    };
    let code = rh_cli::run(std::env::args_os(), &mut io).await;
    std::process::exit(code);
}
