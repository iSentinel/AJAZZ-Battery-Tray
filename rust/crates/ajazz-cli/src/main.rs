//! `ajazz`: battery reader and reply decoder for AJAZZ APEX / AULA devices.
//! Run `ajazz --help` for usage. All logic is in the library (`lib.rs`).

use ajazz_hid::system::SystemHid;
use ajazz_hid::{HidBackend, HidError};

/// Open the real HID system; called only by `list` and `battery`.
fn open_hid() -> Result<Box<dyn HidBackend>, HidError> {
    Ok(Box::new(SystemHid::new()?))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stdin = std::io::stdin().lock();
    let (mut out, mut err) = (std::io::stdout(), std::io::stderr());
    let system = ajazz_cli::System {
        hid: &open_hid,
        sleep: &std::thread::sleep,
        now: &ajazz_service::clock::local_now,
    };
    let code = ajazz_cli::run(&args, stdin, &mut out, &mut err, &system);
    std::process::exit(code);
}
