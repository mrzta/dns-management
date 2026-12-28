//! dns-management-mcp                   (uses the key saved by the DNS Management app)
//! dns-management-mcp --key-file PATH   (or set CLOUDFLARE_API_TOKEN, plus CLOUDFLARE_EMAIL for a Global API Key)
//! dns-management-mcp --sample          (pretend account)
use dnscore::{Client, mcp::Server};

#[cfg(windows)]
mod desktop {
    use windows::Win32::Foundation::{HWND, LPARAM, S_OK, WPARAM};
    use windows::Win32::UI::Controls::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{HRESULT, HSTRING, PCWSTR};

    const ALLOW: i32 = 100;
    const REFUSE: i32 = 101;
    const WAIT_MS: usize = 2000;

    /// Allow stays off for two seconds, so typing or clicking when the window appears can't approve it.
    unsafe extern "system" fn on_event(window: HWND, event: TASKDIALOG_NOTIFICATIONS, wparam: WPARAM, _: LPARAM, _: isize) -> HRESULT {
        let enable = |on: isize| unsafe { SendMessageW(window, TDM_ENABLE_BUTTON.0 as u32, Some(WPARAM(ALLOW as usize)), Some(LPARAM(on))) };
        if event == TDN_CREATED {
            enable(0);
            // SAFETY: Windows passes its own valid window.
            let _ = unsafe { SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        } else if event == TDN_TIMER && wparam.0 >= WAIT_MS {
            enable(1);
        }
        S_OK
    }

    pub fn approve(question: &str) -> bool {
        let title = HSTRING::from("DNS Management");
        let heading = HSTRING::from("An AI assistant is asking for permission");
        let text = HSTRING::from(question);
        // No "&", so neither button has a letter that could be typed by accident.
        let (allow, refuse) = (HSTRING::from("Allow this once"), HSTRING::from("Don't allow"));
        let buttons = [
            TASKDIALOG_BUTTON { nButtonID: ALLOW, pszButtonText: PCWSTR(allow.as_ptr()) },
            TASKDIALOG_BUTTON { nButtonID: REFUSE, pszButtonText: PCWSTR(refuse.as_ptr()) },
        ];
        let config = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
            dwFlags: TDF_CALLBACK_TIMER | TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT,
            pszWindowTitle: PCWSTR(title.as_ptr()),
            pszMainInstruction: PCWSTR(heading.as_ptr()),
            pszContent: PCWSTR(text.as_ptr()),
            cButtons: buttons.len() as u32,
            pButtons: buttons.as_ptr(),
            nDefaultButton: REFUSE,
            pfCallback: Some(on_event),
            ..Default::default()
        };
        let mut pressed = 0;
        // SAFETY: everything `config` points to lives until the call returns.
        let shown = unsafe { TaskDialogIndirect(&config, Some(&mut pressed), None, None) };
        shown.is_ok() && pressed == ALLOW
    }

    /// The key the app keeps in Windows Credential Locker, with the email for Global API Keys.
    pub fn saved_key() -> Option<(String, Option<String>)> {
        let vault = windows::Security::Credentials::PasswordVault::new().ok()?;
        let saved = vault.FindAllByResource(&HSTRING::from("DnsManagement.Cloudflare")).ok()?.GetAt(0).ok()?;
        saved.RetrievePassword().ok()?;
        let email = saved.UserName().ok()?.to_string();
        Some((saved.Password().ok()?.to_string(), (email != "token").then_some(email)))
    }
}

#[cfg(not(windows))]
mod desktop {
    pub fn approve(_: &str) -> bool {
        false
    }
    pub fn saved_key() -> Option<(String, Option<String>)> {
        None
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let email = || std::env::var("CLOUDFLARE_EMAIL").ok();
    let (key, email) = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--sample"] => return serve(&Client::sample(&std::env::temp_dir().join(format!("dns-management-mcp-{}", std::process::id())))),
        ["--key-file", file] => (std::fs::read_to_string(file).map_err(|_| "Couldn't read the key file.")?, email()),
        [] => match std::env::var("CLOUDFLARE_API_TOKEN") {
            Ok(key) => (key, email()),
            Err(_) => desktop::saved_key().ok_or("No key found. Connect in the DNS Management app first, or use --key-file PATH.")?,
        },
        _ => return Err("Usage: dns-management-mcp [--key-file PATH | --sample]".into()),
    };
    // Shares its history folder with the desktop app, so changes can be undone there too.
    let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA isn't set.")?;
    let folder = std::path::PathBuf::from(local).join("DnsManagement");
    serve(&Client::connect(key.trim_start_matches('\u{feff}'), email.as_deref(), &folder).map_err(|e| e.message)?)
}

fn serve(client: &Client) -> Result<(), String> {
    Server { client, approve: &desktop::approve }.serve(std::io::stdin().lock(), std::io::stdout().lock()).map_err(|e| e.to_string())
}

fn main() {
    if let Err(message) = run() {
        eprintln!("{message}");
        std::process::exit(1);
    }
}
