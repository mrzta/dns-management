//! opsdesk-ns-mcp                   (uses the key saved by the OpsDesk NS app)
//! opsdesk-ns-mcp --account NAME    (when the app has several accounts saved)
//! opsdesk-ns-mcp --key-file PATH   (or set CLOUDFLARE_API_TOKEN, plus CLOUDFLARE_EMAIL for a Global API Key)
//! opsdesk-ns-mcp --sample          (pretend account)
use dnscore::{Client, mcp::{Server, choose}};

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
        let title = HSTRING::from("OpsDesk NS");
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

    /// The accounts the app keeps in Windows Credential Locker, with their keys.
    pub fn saved() -> Vec<(dnscore::mcp::SavedAccount, String)> {
        let read = || -> windows::core::Result<Vec<_>> {
            let list = windows::Security::Credentials::PasswordVault::new()?.FindAllByResource(&HSTRING::from("DnsManagement.Cloudflare"))?;
            (0..list.Size()?).map(|i| {
                let saved = list.GetAt(i)?;
                saved.RetrievePassword()?;
                Ok((dnscore::mcp::SavedAccount::parse(&saved.UserName()?.to_string()), saved.Password()?.to_string()))
            }).collect()
        };
        read().unwrap_or_default() // Windows reports "nothing saved" as an error too
    }
}

#[cfg(not(windows))]
mod desktop {
    pub fn approve(_: &str) -> bool {
        false
    }
    pub fn saved() -> Vec<(dnscore::mcp::SavedAccount, String)> {
        Vec::new()
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let email = || std::env::var("CLOUDFLARE_EMAIL").ok();
    let (key, email, id, name) = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--sample"] => return serve(&Client::sample(&std::env::temp_dir().join(format!("opsdesk-ns-mcp-{}", std::process::id()))), None),
        ["--key-file", file] => (std::fs::read_to_string(file).map_err(|_| "Couldn't read the key file.")?, email(), String::new(), None),
        ["--account", name] => from_app(Some(name))?,
        [] => match std::env::var("CLOUDFLARE_API_TOKEN") {
            Ok(key) => (key, email(), String::new(), None),
            Err(_) => from_app(None)?,
        },
        _ => return Err("Usage: opsdesk-ns-mcp [--account NAME | --key-file PATH | --sample]".into()),
    };
    // Shares each account's history folder with the desktop app, so changes can be undone there too.
    let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA isn't set.")?;
    let mut folder = std::path::PathBuf::from(local).join("DnsManagement");
    if !id.is_empty() {
        folder = folder.join("accounts").join(id);
    }
    serve(&Client::connect(key.trim_start_matches('\u{feff}'), email.as_deref(), &folder).map_err(|e| e.message)?, name)
}

fn from_app(name: Option<&str>) -> Result<(String, Option<String>, String, Option<String>), String> {
    let (accounts, mut keys): (Vec<_>, Vec<_>) = desktop::saved().into_iter().unzip();
    let chosen = choose(&accounts, name)?;
    let account = accounts[chosen].clone();
    Ok((keys.swap_remove(chosen), account.email, account.id, Some(account.name)))
}

fn serve(client: &Client, account: Option<String>) -> Result<(), String> {
    Server { client, approve: &desktop::approve, account }.serve(std::io::stdin().lock(), std::io::stdout().lock()).map_err(|e| e.to_string())
}

fn main() {
    if let Err(message) = run() {
        eprintln!("{message}");
        std::process::exit(1);
    }
}
