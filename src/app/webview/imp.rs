use std::{cell::RefCell, rc::Rc};

use adw::subclass::prelude::*;
use gettextrs::gettext;
use gtk::{
    GestureClick,
    gdk::RGBA,
    glib::{self, clone},
    prelude::*,
};
use tracing::error;
use webkit::{AutoplayPolicy, WebView as WebKitWebView, WebsitePolicies, prelude::*};

use super::ext::SettingsExt;
use crate::utils;

pub struct WebView {
    pub webview: WebKitWebView,
    status_page: adw::StatusPage,
    retry_button: gtk::Button,
    pub last_uri: Rc<RefCell<String>>,
}

impl Default for WebView {
    fn default() -> Self {
        let website_policies = WebsitePolicies::builder()
            .autoplay(AutoplayPolicy::Allow)
            .build();

        let retry_button = gtk::Button::builder()
            .label(gettext("Try Again"))
            .halign(gtk::Align::Center)
            .build();
        retry_button.add_css_class("pill");

        let status_page = adw::StatusPage::builder()
            .icon_name("network-error-symbolic")
            .title(gettext("Unable to connect"))
            .description(gettext("Check your internet connection and try again."))
            .build();
        status_page.set_child(Some(&retry_button));
        status_page.set_hexpand(true);
        status_page.set_vexpand(true);
        status_page.set_visible(false);
        status_page.add_css_class("background");

        Self {
            webview: WebKitWebView::builder()
                .website_policies(&website_policies)
                .build(),
            status_page,
            retry_button,
            last_uri: Rc::new(RefCell::new(String::new())),
        }
    }
}

#[glib::object_subclass]
impl ObjectSubclass for WebView {
    const NAME: &'static str = "WebView";
    type Type = super::WebView;
    type ParentType = gtk::Box;
}

impl ObjectImpl for WebView {
    fn constructed(&self) {
        self.parent_constructed();

        let object = self.obj();

        self.webview.set_vexpand(true);
        self.webview.set_hexpand(true);
        self.webview
            .set_background_color(&RGBA::new(0.0, 0.0, 0.0, 0.0));

        if let Some(settings) = WebViewExt::settings(&self.webview) {
            settings.set_enable_media(true);
            settings.set_enable_media_capabilities(false);
            settings.set_enable_media_stream(false);
            settings.set_enable_webaudio(false);
            settings.set_javascript_can_access_clipboard(true);

            // https://github.com/Stremio/stremio-linux-shell/issues/170
            //
            // Not applied on the NVIDIA proprietary driver: with TextureMapper, the web process
            // leaks one sync_file fd per composited frame until it hits RLIMIT_NOFILE (1024),
            // at which point GPU fence creation fails and the UI freezes.
            if webkit::functions::major_version() == 2
                && webkit::functions::minor_version() == 54
                && !utils::is_nvidia_gl_driver()
            {
                // Use TextureMapper instead of Skia for layer composition
                if let Some(compositor) = settings.find_feature("UseSkiaForComposition") {
                    settings.set_feature_enabled(&compositor, false);
                }

                // Disable damage tracking for compositing to repaint the entire view.
                if let Some(damage_tracking) =
                    settings.find_feature("UseDamagingInformationForCompositing")
                {
                    settings.set_feature_enabled(&damage_tracking, false);
                }
            }
        }

        let gesture = GestureClick::new();
        gesture.set_button(0);
        gesture.connect_pressed(clone!(
            #[weak(rename_to = webview)]
            self.webview,
            move |gesture, _, _, _| {
                let button = gesture.current_button();
                match button {
                    8 => webview.go_back(),
                    9 => webview.go_forward(),
                    _ => {}
                }
            }
        ));
        self.webview.add_controller(gesture);

        let status_page = self.status_page.clone();
        let webview = self.webview.clone();
        let last_uri = self.last_uri.clone();
        self.retry_button.connect_clicked(move |_| {
            let uri = last_uri.borrow().clone();
            if uri.is_empty() {
                return;
            }

            status_page.set_visible(false);
            webview.set_visible(true);
            webview.load_uri(&uri);
        });

        let status_page = self.status_page.clone();
        let webview = self.webview.clone();
        let last_uri = self.last_uri.clone();
        self.webview
            .connect_load_failed(move |_, _, failing_uri, error| {
                error!("Failed to load {failing_uri}: {error}");
                if !failing_uri.is_empty() {
                    *last_uri.borrow_mut() = failing_uri.to_string();
                }

                status_page.set_visible(true);
                webview.set_visible(false);
                true
            });

        object.append(&self.webview);
        object.append(&self.status_page);
    }
}

impl WidgetImpl for WebView {}
impl BoxImpl for WebView {}
