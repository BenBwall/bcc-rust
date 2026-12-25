#![expect(
    missing_docs,
    reason = "We don't have a doc string here because it's obvious what our main module does."
)]
use std::{
    io::Write as _,
    process::ExitCode,
};

fn main() -> ExitCode {
    // `--memory-report`'s line, when asked for, is the last thing written
    // to standard error: after every job, step and error message.
    match bcc_rust::run() {
        // A report that cannot be written fails a run that succeeded.
        | Ok(0) =>
            if bcc_rust::print_memory_report() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            },
        // `ExitCode` holds only a byte; an interpreted program's status is
        // an `int`. `exit` hands it to the OS whole, so a POSIX parent sees
        // its low byte and Windows all 32 bits, as for a native build. A
        // driver personality that reported its own error exits with the
        // status it chose.
        | Ok(status) | Err(bcc_rust::MainError::Reported(status)) => {
            _ = bcc_rust::print_memory_report();
            std::process::exit(status)
        },
        // An argument error ends the command line before any job, with no
        // memory report.
        | Err(bcc_rust::MainError::ParseArgumentsError(error)) => error.exit(),
        | Err(error) => {
            drop(writeln!(std::io::stderr().lock(), "{error}"));
            _ = bcc_rust::print_memory_report();
            ExitCode::FAILURE
        },
    }
}
