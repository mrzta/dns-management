//! The secret that the person's keyring keeps for this app. Asked for through the desktop's Secret portal,
//! which gives each snap its own secret and never another one's.
use gtk::glib;

#[cfg(target_os = "linux")]
pub async fn secret() -> Result<Vec<u8>, glib::Error> {
    use gtk::gio::{self, prelude::*};
    use std::cell::RefCell;
    use std::io::Read;
    use std::os::fd::OwnedFd;
    use std::rc::Rc;

    let failed = |why: &str| glib::Error::new(gio::IOErrorEnum::Failed, why);
    let bus = gio::bus_get_future(gio::BusType::Session).await?;
    let (mut from, to) = std::io::pipe().map_err(|e| failed(&e.to_string()))?;

    // The answer can come before the call returns, so listen first.
    let token = format!("opsdesk_ns_{}", std::process::id());
    let name = bus.unique_name().unwrap_or_default().trim_start_matches(':').replace('.', "_");
    let path = format!("/org/freedesktop/portal/desktop/request/{name}/{token}");
    let (answer, answered) = async_channel::bounded(1);
    let subscription = bus.subscribe_to_signal(Some("org.freedesktop.portal.Desktop"), Some("org.freedesktop.portal.Request"), Some("Response"), Some(&path), None, gio::DBusSignalFlags::NONE, move |signal| {
        let _ = answer.try_send(signal.parameters.child_value(0).get::<u32>().unwrap_or(2));
    });
    let subscription = Rc::new(RefCell::new(Some(subscription)));

    let options = glib::VariantDict::new(None);
    options.insert("handle_token", &token);
    let files = gio::UnixFDList::from_array([OwnedFd::from(to)]);
    let arguments = glib::Variant::tuple_from_iter([glib::variant::Handle(0).to_variant(), options.end()]);
    let (_, _) = bus.call_with_unix_fd_list_future(
        Some("org.freedesktop.portal.Desktop"), "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Secret", "RetrieveSecret",
        Some(&arguments), None, gio::DBusCallFlags::NONE, i32::MAX, Some(&files), // right after logging in, the desktop can take a while
    ).await?;
    drop(files); // the portal has the only end to write to now
    // The person may first have to unlock the keyring, so this has no time limit. They can go on without it.
    let code = answered.recv().await.unwrap_or(2);
    subscription.take();
    if code != 0 {
        return Err(failed("The keyring didn't give this app its secret."));
    }
    let secret = gio::spawn_blocking(move || {
        let mut secret = Vec::new();
        from.read_to_end(&mut secret).map(|_| secret)
    }).await.map_err(|_| failed("The keyring's answer was lost."))?.map_err(|e| failed(&e.to_string()))?;
    if secret.len() < 32 { Err(failed("The keyring's secret is too short.")) } else { Ok(secret) }
}

/// Only so that the code can be checked on Windows.
#[cfg(not(target_os = "linux"))]
pub async fn secret() -> Result<Vec<u8>, glib::Error> {
    Ok(vec![0; 64])
}
