//! Windows notifications without the Windows App SDK. The program registers a name for its
//! notifications and a COM class that Windows calls when one is clicked, also after a restart.

use std::ffi::c_void;
use std::fs;
use std::io;

use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{
    NotificationSetting, ToastNotification, ToastNotificationManager, ToastNotifier,
};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, CoRegisterClassObject, IClassFactory, IClassFactory_Impl,
    REGCLS_MULTIPLEUSE,
};
use windows::Win32::UI::Notifications::{
    INotificationActivationCallback, INotificationActivationCallback_Impl,
    NOTIFICATION_USER_INPUT_DATA,
};
use windows::core::{BOOL, GUID, HSTRING, IUnknown, Interface, PCWSTR, Ref, Result, implement};

use super::registry;
use crate::identity::Identity;

const ICON: &[u8] = include_bytes!("../../assets/AppIcon.png");

#[implement(INotificationActivationCallback)]
struct Activator(fn(String));

impl INotificationActivationCallback_Impl for Activator_Impl {
    fn Activate(
        &self,
        _app: &PCWSTR,
        arguments: &PCWSTR,
        _inputs: *const NOTIFICATION_USER_INPUT_DATA,
        _count: u32,
    ) -> Result<()> {
        if !arguments.is_null() {
            // SAFETY: Windows passes a NUL-terminated string.
            let url = unsafe { arguments.to_string() }.unwrap_or_default();
            if !url.is_empty() {
                (self.0)(url);
            }
        }
        Ok(())
    }
}

#[implement(IClassFactory)]
struct Factory(fn(String));

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        _outer: Ref<IUnknown>,
        interface: *const GUID,
        object: *mut *mut c_void,
    ) -> Result<()> {
        let activator: INotificationActivationCallback = Activator(self.0).into();
        // SAFETY: COM passes a valid interface id and a place for the pointer.
        unsafe { activator.query(interface, object).ok() }
    }

    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

pub struct Toasts {
    notifier: ToastNotifier,
    _factory: IClassFactory,
}

pub struct Toast<'a> {
    pub title: &'a str,
    pub text: &'a str,
    /// Opened by a click on the notification or its button.
    pub url: Option<&'a str>,
}

impl Toasts {
    /// Call on the UI thread after COM was initialised there; clicks arrive on that thread.
    pub fn register(identity: &Identity, on_click: fn(String)) -> io::Result<Self> {
        let id = identity.toast_app_id();
        let class = GUID::from_u128(identity.activator());
        let class_text = format!("{{{class:?}}}");
        let icon = identity.data.join("AppIcon.png");
        if fs::read(&icon).ok().as_deref() != Some(ICON) {
            fs::create_dir_all(&identity.data)?;
            fs::write(&icon, ICON)?;
        }
        let app = format!(r"Software\Classes\AppUserModelId\{id}");
        registry::set_user_text(&app, "DisplayName", "GitHub Release Watcher")?;
        registry::set_user_text(&app, "IconUri", &icon.to_string_lossy())?;
        registry::set_user_text(&app, "CustomActivator", &class_text)?;
        registry::set_user_text(
            &format!(r"Software\Classes\CLSID\{class_text}\LocalServer32"),
            "",
            &identity.command("")?,
        )?;

        let factory: IClassFactory = Factory(on_click).into();
        // SAFETY: the factory outlives the registration, which lasts until the process ends.
        unsafe {
            CoRegisterClassObject(&class, &factory, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE)?;
        }
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(id))?;
        Ok(Self {
            notifier,
            _factory: factory,
        })
    }

    /// False when the user turned this program's notifications off. Windows has no answer before
    /// the first notification, which must then be tried.
    pub fn enabled(&self) -> bool {
        self.notifier
            .Setting()
            .map_or(true, |setting| setting == NotificationSetting::Enabled)
    }

    pub fn show(&self, toast: &Toast) -> io::Result<()> {
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(xml(toast)))?;
        self.notifier
            .Show(&ToastNotification::CreateToastNotification(&document)?)?;
        Ok(())
    }
}

fn xml(toast: &Toast) -> String {
    let (title, text) = (escape(toast.title), escape(toast.text));
    let (launch, actions) = match toast.url.map(escape) {
        Some(url) => (
            format!(" launch=\"{url}\""),
            format!(
                "<actions><action content=\"Release 보기\" activationType=\"foreground\" arguments=\"{url}\"/></actions>"
            ),
        ),
        None => (String::new(), String::new()),
    };
    format!(
        "<toast{launch}><visual><binding template=\"ToastGeneric\"><text>{title}</text><text>{text}</text></binding></visual>{actions}</toast>"
    )
}

/// Version tags come from other people, so nothing in them may end up as markup.
fn escape(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .fold(String::new(), |mut escaped, c| {
            match c {
                '&' => escaped.push_str("&amp;"),
                '<' => escaped.push_str("&lt;"),
                '>' => escaped.push_str("&gt;"),
                '"' => escaped.push_str("&quot;"),
                _ => escaped.push(c),
            }
            escaped
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_versions_cannot_change_the_markup() {
        let text = xml(&Toast {
            title: "a & <b>",
            text: "v1 → \"v2\"\u{1}",
            url: Some("https://github.com/o/r?a=1&b=2"),
        });
        assert!(text.contains("<text>a &amp; &lt;b&gt;</text><text>v1 → &quot;v2&quot;</text>"));
        assert_eq!(
            text.matches("https://github.com/o/r?a=1&amp;b=2").count(),
            2
        );
        XmlDocument::new()
            .unwrap()
            .LoadXml(&HSTRING::from(text))
            .unwrap();
        assert!(
            !xml(&Toast {
                title: "a",
                text: "b",
                url: None
            })
            .contains("launch")
        );
    }
}
