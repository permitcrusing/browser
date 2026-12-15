#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod adblocker;
mod address;
mod autofill;
#[cfg(target_os = "linux")]
mod content_sandbox;
#[cfg(windows)]
mod cookies_vault;
mod downloads;
mod favorites;
mod ime;
mod network_journal;
mod network_smoke;
mod os_proxy;
#[cfg(windows)]
mod passwords;
mod performance;
mod profile;
mod retention;
mod session;
mod vault;
#[cfg(windows)]
mod windows_proxy;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    io,
    rc::{Rc, Weak},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use address::web_address;
use dpi::PhysicalSize;
use servo::{
    Code, DeviceIntPoint, DeviceIntRect, DevicePoint, EmbedderControl, EmbedderControlId,
    EventLoopWaker, InputEvent, Key, KeyState, KeyboardEvent, LoadStatus, Location, Modifiers,
    MouseButton, MouseButtonAction, MouseButtonEvent, MouseLeftViewportEvent, MouseMoveEvent,
    NamedKey, ServoBuilder, SoftwareRenderingContext, WebView, WebViewBuilder, WebViewDelegate,
    WebViewId, WheelDelta, WheelEvent, WheelMode,
};
use slint::{
    Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode, VecModel,
};

use slint::winit_030::{EventResult as WinitEventResult, WinitWindowAccessor, winit};

slint::slint! {
    import { Button, CheckBox, ComboBox, LineEdit, Palette, ScrollView } from "std-widgets.slint";
    component RouteMark inherits Rectangle {
        in property <color> ink;
        Image {
            width: parent.width;
            height: parent.height;
            source: @image-url("assets/route-glyph.png");
            source-clip-x: 580;
            source-clip-y: 343;
            source-clip-width: 613;
            source-clip-height: 216;
            image-fit: contain;
            colorize: root.ink;
        }
    }

    global ChromeIcons {
        out property <string> search: "M 12.5 12.5 L 17 17 M 14 8.5 A 5.5 5.5 0 1 1 3 8.5 A 5.5 5.5 0 1 1 14 8.5";
        out property <string> back: "M 16 10 H 4 M 9 5 L 4 10 L 9 15";
        out property <string> forward: "M 4 10 H 16 M 11 5 L 16 10 L 11 15";
        out property <string> reload: "M 16 7 A 6.5 6.5 0 1 0 16 13 M 16 3 V 7 H 12";
        out property <string> add: "M 10 4 V 16 M 4 10 H 16";
        out property <string> close: "M 5.5 5.5 L 14.5 14.5 M 14.5 5.5 L 5.5 14.5";
        out property <string> menu: "M 4 10 H 4.3 M 9.85 10 H 10.15 M 15.7 10 H 16";
        out property <string> star: "M 10 2.5 L 12.3 7.2 L 17.5 8 L 13.7 11.6 L 14.5 16.8 L 10 14.4 L 5.5 16.8 L 6.3 11.6 L 2.5 8 L 7.7 7.2 Z";
        out property <string> chevron: "M 6 8 L 10 12 L 14 8";
        out property <string> settings: "M 3 5.5 H 17 M 3 10 H 17 M 3 14.5 H 17 M 7 3.5 V 7.5 M 13 8 V 12 M 8.5 12.5 V 16.5";
        out property <string> privacy: "M 10 2.5 L 16 5 V 9.5 C 16 13 13 16 10 17.5 C 7 16 4 13 4 9.5 V 5 Z M 7.5 10 L 9.3 11.8 L 12.8 8.3";
        out property <string> download: "M 10 3 V 12 M 6.5 8.5 L 10 12 L 13.5 8.5 M 4 13 V 16.5 H 16 V 13";
        out property <string> network: "M 3 15.5 H 17 M 4 12 L 7 8 L 10 11 L 15.5 5";
        out property <string> trash: "M 4 6 H 16 M 8 6 V 3.5 H 12 V 6 M 5.5 6 L 6.5 16 H 13.5 L 14.5 6 M 8.5 9 V 13 M 11.5 9 V 13";
    }

    component ChromeIcon inherits Path {
        in property <color> ink;
        viewbox-width: 20;
        viewbox-height: 20;
        fill: transparent;
        stroke: root.ink;
        stroke-line-cap: round;
        stroke-line-join: round;
        stroke-width: 1.65px;
    }

    component SearchMark inherits ChromeIcon {
        commands: ChromeIcons.search;
    }

    component ChromeButton inherits Rectangle {
        in property <string> label;
        in property <string> icon;
        in property <bool> trailing-icon;
        in property <bool> enabled: true;
        in property <bool> selected;
        in property <bool> left-label;
        in property <color> ink;
        in property <color> fill;
        callback clicked();
        height: 30px;
        horizontal-stretch: 0;
        private property <length> icon-slot: root.icon == "" ? 0px : 24px;
        min-width: root.label == "" ? 34px : caption.preferred-width + 16px + root.icon-slot;
        border-radius: 6px;
        background: (root.selected || (touch.has-hover && root.enabled)) ? root.fill : transparent;
        border-width: keyboard.has-focus ? 1px : 0px;
        border-color: root.ink;
        accessible-role: button;
        accessible-label: root.label;
        accessible-enabled: root.enabled;
        accessible-action-default => { if root.enabled { root.clicked(); } }
        if root.icon != "": ChromeIcon {
            width: 18px;
            height: 18px;
            x: root.label == "" ? (parent.width - self.width) / 2 : (root.trailing-icon ? parent.width - 26px : 8px);
            y: (parent.height - self.height) / 2;
            ink: root.enabled ? root.ink : root.ink.with-alpha(0.45);
            commands: root.icon;
        }
        caption := Text {
            visible: root.label != "";
            text: root.label;
            color: root.ink;
            opacity: root.enabled ? 1 : 0.45;
            x: root.left-label ? 12px + root.icon-slot : (root.trailing-icon ? 0px : root.icon-slot);
            width: max(0px, parent.width - self.x - (root.trailing-icon ? root.icon-slot : 0px));
            horizontal-alignment: root.left-label ? left : center;
            vertical-alignment: center;
            overflow: elide;
        }
        keyboard := FocusScope {
            enabled: root.enabled;
            touch := TouchArea {
                enabled: root.enabled;
                clicked => { root.clicked(); }
            }
            key-pressed(event) => {
                if event.text == " " || event.text == Key.Return {
                    if !event.repeat { root.clicked(); }
                    return accept;
                }
                reject
            }
        }
    }

    export component FavoritesWindow inherits Window {
        title: "ROUTE · Favorites";
        preferred-width: 580px;
        preferred-height: 430px;
        min-width: 370px;
        min-height: 260px;
        in property <bool> dark;
        in property <[string]> favorites;
        in property <string> message;
        callback add-link(string) -> bool;
        callback open-link(int);
        callback remove-link(int);
        private property <color> ink: root.dark ? #f1f1f2 : #242426;
        private property <color> quiet: root.dark ? #d1d1d3 : #525357;
        private property <color> fill: root.dark ? #414143 : #e8e8ea;
        background: root.dark ? #1e1e1f : #f8f8f9;
        public function submit-link() {
            if root.add-link(link.text) { link.text = ""; }
        }
        VerticalLayout {
            padding: 24px;
            spacing: 12px;
            Text { text: "Favorites"; color: root.ink; font-size: 24px; font-weight: 600; }
            HorizontalLayout {
                spacing: 8px;
                link := LineEdit {
                    placeholder-text: "Website address";
                    horizontal-stretch: 1;
                    accepted => { root.submit-link(); }
                }
                ChromeButton {
                    label: "Add link";
                    icon: ChromeIcons.add;
                    ink: root.ink;
                    fill: root.fill;
                    selected: true;
                    clicked => { root.submit-link(); }
                }
            }
            if root.message != "": Text { text: root.message; color: root.quiet; wrap: word-wrap; }
            if root.favorites.length == 0: Text {
                text: "Save a page with the star beside the address bar, or add a link above.";
                color: root.quiet;
                wrap: word-wrap;
                vertical-stretch: 1;
            }
            if root.favorites.length > 0: ScrollView {
                vertical-stretch: 1;
                horizontal-scrollbar-policy: always-off;
                VerticalLayout {
                    spacing: 6px;
                    for favorite[index] in root.favorites: HorizontalLayout {
                        spacing: 8px;
                        ChromeButton {
                            label: favorite;
                            min-width: 0px;
                            left-label: true;
                            ink: root.ink;
                            fill: root.fill;
                            horizontal-stretch: 1;
                            clicked => { root.open-link(index); }
                        }
                        ChromeButton {
                            label: "Remove";
                            icon: ChromeIcons.trash;
                            ink: root.ink;
                            fill: root.fill;
                            clicked => { root.remove-link(index); }
                        }
                    }
                }
            }
        }
    }

    export component Preview inherits Window {
        in-out property <int> appearance;
        in property <bool> system-dark;
        in property <string> connection-mode: "Direct";
        private property <string> profile-status:
            (root.private-window ? "Private" : (root.current-profile == "default" ? "Personal" : root.current-profile))
            + " · " + root.connection-mode;
        private property <color> omnibox: root.dark ? #424345 : #e8e8ea;
        private property <bool> chrome-menu-open;
        out property <bool> profile-menu-open;
        out property <length> profile-button-center-x: page-area.x + profile-picker.x + profile-picker.width / 2;
        out property <length> profile-button-center-y: page-area.y + profile-picker.y + profile-picker.height / 2;
        out property <bool> dark: root.appearance == 2 || (root.appearance == 0 && root.system-dark);
        private property <color> chrome: root.dark ? #252526 : #f4f4f5;
        private property <color> tabs-fill: root.dark ? #232324 : #e7e7e9;
        private property <color> start-fill: root.dark ? #1e1e1f : #f8f8f9;
        private property <color> mark-ink: root.dark ? #f5f5f6 : #414244;
        private property <length> tab-width: 176px;
        private property <color> field: root.dark ? #1e1e1f : #fafafb;
        private property <color> selected: root.dark ? #414143 : #f4f4f5;
        private property <color> ink: root.dark ? #f1f1f2 : #242426;
        private property <color> quiet: root.dark ? #d1d1d3 : #525357;
        private property <color> line: root.dark ? #48484a : #d7d7da;
        callback choose-appearance(int);
        function update-widget-theme() {
            Palette.color-scheme = root.dark ? ColorScheme.dark : ColorScheme.light;
        }
        changed dark => { root.update-widget-theme(); root.update-favorites-theme(); }
        background: root.chrome;
        default-font-size: 13px;
        title: root.loading ? "ROUTE Browser — Loading…" : (root.private-window ? "ROUTE Browser — Private" : "ROUTE Browser");
        preferred-width: 860px;
        preferred-height: 560px;
        min-width: 440px;
        min-height: root.inspector-open ? 355px : 240px;
        out property <length> page-width: page-area.width;
        out property <length> page-height: page-area.height;
        out property <length> page-top: page-area.y;
        out property <length> page-left: page-area.x;
        callback request-pump();
        callback pump();
        changed page-width => { root.request-pump(); }
        changed page-height => { root.request-pump(); }
        in property <image> frame;
        in property <bool> new-tab-page: true;
        changed new-tab-page => {
            if !root.new-tab-page {
                root.profile-menu-open = false;
                address-field.focus();
            }
        }
        in-out property <bool> inspector-open;
        in-out property <bool> privacy-open;
        in-out property <bool> downloads-open;
        in-out property <string> download-address;
        in property <[string]> download-rows;
        in property <string> download-message;
        callback start-download(string);
        callback cancel-downloads();
        in property <string> current-profile;
        in property <bool> private-window;
        callback open-private();
        in property <bool> persistent-profile;
        in property <bool> restore-tabs;
        in property <bool> passwords-available;
        in-out property <bool> passwords-open;
        in-out property <string> login-name;
        in-out property <string> login-secret;
        in property <string> login-message;
        in property <bool> login-checking;
        callback login-action(int);
        callback finish-login-action();
        changed privacy-open => {
            if !root.privacy-open { root.login-secret = ""; }
        }
        in property <bool> contact-autofill-available;
        in-out property <bool> contact-settings-open;
        in-out property <string> contact-name;
        in-out property <string> contact-email;
        in-out property <string> contact-telephone;
        in-out property <string> contact-street;
        in-out property <string> contact-city;
        in-out property <string> contact-postal-code;
        public function reset-contact-editor() {
            root.contact-name = "";
            root.contact-email = "";
            root.contact-telephone = "";
            root.contact-street = "";
            root.contact-city = "";
            root.contact-postal-code = "";
        }
        in-out property <string> contact-message;
        callback save-contact();
        callback fill-contact();
        callback clear-contact();
        in property <bool> clearing-cookies;
        in property <bool> clear-cookies-on-exit;
        in property <bool> restrict-network-cookies;
        callback set-restrict-network-cookies(bool);
        callback set-clear-cookies-on-exit(bool);
        in-out property <bool> block-ads: true;
        in-out property <string> privacy-message;
        in property <[string]> permission-rows;
        in-out property <bool> permissions-open;
        callback set-restore-tabs(bool);
        callback clear-cookies();
        callback clear-site-cookies();
        callback clear-site-storage();
        callback refresh-site-data();
        callback remove-site-data(string);
        in-out property <bool> site-data-open;
        in property <[string]> site-data-rows;
        in property <[bool]> site-purge-on-exit;
        callback toggle-site-retention(string);
        callback clear-http-cache();
        in property <[string]> request-rows;
        in property <bool> inspector-has-entries;
        in-out property <int> inspector-filter;
        in-out property <string> inspector-search;
        in-out property <bool> inspector-slowest-first;
        in-out property <bool> inspector-paused;
        changed inspector-paused => { root.refresh-inspector(); }
        changed inspector-slowest-first => { root.refresh-inspector(); }
        changed inspector-search => { root.refresh-inspector(); }
        changed inspector-filter => { root.refresh-inspector(); }
        callback refresh-inspector();
        callback clear-inspector();
        changed inspector-open => { root.refresh-inspector(); }
        in property <bool> loading: true;
        in property <[string]> tab-labels;
        in property <int> browser-page;
        in property <int> search-engine;
        callback set-search-engine(int);
        callback open-browser-page(int);
        callback add-favorite();
        callback open-favorites();
        callback update-favorites-theme();
        in property <int> active-tab;
        out property <bool> page-focused: page-focus-scope.has-focus;
        out property <length> new-tab-center-x: new-tab-button.x + new-tab-button.width / 2;
        out property <length> new-tab-center-y: new-tab-button.y + new-tab-button.height / 2;
        callback new-tab();
        callback close-tab();
        callback select-tab(int);
        callback cycle-tab(int);
        callback numbered-tab(string);
        callback open-profile(string);
        public function focus-start() {
            if root.new-tab-page {
                start-address.focus();
                start-address.select-all();
            } else {
                root.focus-address();
            }
        }
        public function focus-address() {
            address-field.focus();
            address-field.select-all();
        }
        in-out property <string> address;
        in-out property <string> navigation-error;
        in property <bool> can-go-back;
        in property <bool> can-go-forward;
        callback navigate(string);
        callback go-back();
        callback go-forward();
        callback reload();
        callback page-move(float, float);
        callback page-button(float, float, bool);
        callback page-leave();
        callback page-wheel(float, float, float, float);
        callback page-focus(bool);
        callback page-key(KeyEvent, bool);

        init => { root.update-widget-theme(); }
        changed active-tab => {
            let item-x = root.active-tab * 144px;
            let scroll-x = -strip.viewport-x;
            if item-x < scroll-x {
                strip.viewport-x = -item-x;
            } else if item-x + 140px > scroll-x + strip.visible-width {
                strip.viewport-x = min(0px, strip.visible-width - item-x - 140px);
            }
        }

        FocusScope {
            focus-on-click: false;
            focus-on-tab-navigation: false;
            function navigation-shortcut(event: KeyEvent, trigger: bool) -> EventResult {
                if event.modifiers.control && !event.modifiers.alt && !event.modifiers.meta
                    && (event.text == Key.Tab || event.text == Key.Backtab) {
                    if trigger {
                        root.cycle-tab(event.modifiers.shift || event.text == Key.Backtab ? -1 : 1);
                    }
                    return accept;
                }
                if event.modifiers.control && event.modifiers.shift && !event.modifiers.alt
                    && !event.modifiers.meta && (event.text == "n" || event.text == "N") {
                    if trigger { root.open-private(); }
                    return accept;
                }
                if event.text == Key.Escape && root.profile-menu-open {
                    if trigger {
                        root.profile-menu-open = false;
                        root.focus-start();
                    }
                    return accept;
                }
                if event.modifiers.shift || event.modifiers.meta {
                    return reject;
                }
                if event.modifiers.control && !event.modifiers.alt {
                    if event.text == "1" || event.text == "2" || event.text == "3"
                        || event.text == "4" || event.text == "5" || event.text == "6"
                        || event.text == "7" || event.text == "8" || event.text == "9" {
                        if trigger { root.numbered-tab(event.text); }
                        return accept;
                    }
                    if event.text == "l" {
                        if trigger {
                            root.focus-address();
                        }
                        return accept;
                    }
                    if event.text == "t" {
                        if trigger { root.new-tab(); }
                        return accept;
                    }
                    if event.text == "w" {
                        if trigger { root.close-tab(); }
                        return accept;
                    }
                    if event.text == "r" {
                        if trigger { root.reload(); }
                        return accept;
                    }
                }
                if event.modifiers.alt && !event.modifiers.control {
                    if event.text == Key.LeftArrow {
                        if trigger { root.go-back(); }
                        return accept;
                    }
                    if event.text == Key.RightArrow {
                        if trigger { root.go-forward(); }
                        return accept;
                    }
                }
                if !event.modifiers.control && !event.modifiers.alt && event.text == Key.F5 {
                    if trigger { root.reload(); }
                    return accept;
                }
                reject
            }
            capture-key-pressed(event) => { self.navigation-shortcut(event, !event.repeat) }
            capture-key-released(event) => { self.navigation-shortcut(event, false) }

            VerticalLayout {
                Rectangle {
                    height: 42px;
                    background: root.tabs-fill;
                    HorizontalLayout {
                        padding-left: 12px;
                        padding-right: 12px;
                        spacing: 5px;
                        Rectangle {
                            width: 82px;
                            RouteMark {
                                x: (parent.width - self.width) / 2;
                                y: (parent.height - self.height) / 2;
                                width: 42px;
                                height: 16px;
                                ink: root.mark-ink;
                            }
                        }
                        strip := ScrollView {
                            height: 42px;
                            min-width: 80px;
                            preferred-width: max(root.tab-width, root.tab-labels.length * root.tab-width);
                            max-width: max(root.tab-width, root.tab-labels.length * root.tab-width);
                            horizontal-stretch: 0;
                            vertical-stretch: 0;
                            vertical-scrollbar-policy: always-off;
                            viewport-width: max(self.visible-width, root.tab-labels.length * root.tab-width);
                            viewport-height: self.visible-height;
                            for label[index] in root.tab-labels: Rectangle {
                                x: index * root.tab-width;
                                y: 6px;
                                width: root.tab-width - 4px;
                                height: 36px;
                                background: index == root.active-tab ? root.selected : transparent;
                                border-radius: 9px;
                                ChromeButton {
                                    width: parent.width - (index == root.active-tab ? 28px : 0px);
                                    label: label;
                                    left-label: true;
                                    ink: index == root.active-tab ? root.ink : root.quiet;
                                    fill: root.selected;
                                    clicked => { root.select-tab(index); }
                                }
                                if index == root.active-tab: ChromeButton {
                                    x: parent.width - 28px;
                                    width: 28px;
                                    icon: ChromeIcons.close;
                                    accessible-label: "Close active tab";
                                    ink: root.ink;
                                    fill: root.selected;
                                    clicked => { root.close-tab(); }
                                }
                            }
                        }
                        new-tab-button := ChromeButton {
                            icon: ChromeIcons.add;
                            accessible-label: "New tab";
                            ink: root.ink;
                            fill: root.selected;
                            clicked => { root.new-tab(); }
                        }
                        Rectangle { horizontal-stretch: 1; }
                        ChromeButton {
                            icon: ChromeIcons.menu;
                            accessible-label: "Browser menu";
                            ink: root.ink;
                            fill: root.selected;
                            selected: root.chrome-menu-open;
                            clicked => { root.chrome-menu-open = !root.chrome-menu-open; }
                        }
                    }
                }
                HorizontalLayout {
                    padding-left: 8px;
                    padding-right: 8px;
                    padding-bottom: 7px;
                    spacing: 4px;
                    ChromeButton {
                        icon: ChromeIcons.back;
                        accessible-label: "Back";
                        ink: root.ink;
                        fill: root.selected;
                        enabled: root.can-go-back;
                        clicked => { root.go-back(); }
                    }
                    ChromeButton {
                        icon: ChromeIcons.forward;
                        accessible-label: "Forward";
                        ink: root.ink;
                        fill: root.selected;
                        enabled: root.can-go-forward;
                        clicked => { root.go-forward(); }
                    }
                    ChromeButton {
                        icon: ChromeIcons.reload;
                        accessible-label: "Reload";
                        ink: root.ink;
                        fill: root.selected;
                        clicked => { root.reload(); }
                    }
                    Rectangle {
                        height: 32px;
                        horizontal-stretch: 1;
                        border-radius: self.height / 2;
                        background: root.omnibox;
                        SearchMark {
                            x: 10px;
                            y: (parent.height - 18px) / 2;
                            width: 18px;
                            height: 18px;
                            ink: root.quiet;
                        }
                        border-width: address-field.has-focus ? 1px : 0px;
                        border-color: root.quiet;
                        Text {
                            x: 34px;
                            height: parent.height;
                            text: "Search or enter an address";
                            visible: root.address == "";
                            color: root.quiet;
                            vertical-alignment: center;
                        }
                        address-field := TextInput {
                            x: 34px;
                            width: parent.width - 46px;
                            height: parent.height;
                            text <=> root.address;
                            color: root.ink;
                            selection-background-color: root.ink;
                            selection-foreground-color: root.field;
                            vertical-alignment: center;
                            single-line: true;
                            accessible-label: "Address";
                            accepted => { root.navigate(self.text); }
                        }
                    }
                    ChromeButton {
                        icon: ChromeIcons.star;
                        accessible-label: "Save current page to favorites";
                        enabled: root.browser-page == 0 && !root.new-tab-page && !root.private-window;
                        ink: root.ink;
                        fill: root.selected;
                        clicked => { root.add-favorite(); }
                    }
                }
                if root.chrome-menu-open: HorizontalLayout {
                    padding: 8px;
                    spacing: 6px;
                    Rectangle { horizontal-stretch: 1; }
                    ChromeButton {
                        label: "Settings";
                        icon: ChromeIcons.settings;
                        ink: root.ink;
                        fill: root.selected;
                        clicked => { root.chrome-menu-open = false; root.open-browser-page(1); }
                    }
                    ChromeButton {
                        label: "Favorites";
                        icon: ChromeIcons.star;
                        enabled: !root.private-window;
                        ink: root.ink;
                        fill: root.selected;
                        clicked => { root.chrome-menu-open = false; root.open-favorites(); }
                    }
                    ChromeButton {
                        label: "Privacy";
                        icon: ChromeIcons.privacy;
                        ink: root.ink;
                        fill: root.selected;
                        clicked => {
                            root.chrome-menu-open = false;
                            root.privacy-open = !root.privacy-open;
                            if root.privacy-open { root.inspector-open = false; root.downloads-open = false; }
                        }
                    }
                    ChromeButton {
                        label: "Downloads";
                        icon: ChromeIcons.download;
                        ink: root.ink;
                        fill: root.selected;
                        clicked => {
                            root.chrome-menu-open = false;
                            root.downloads-open = !root.downloads-open;
                            if root.downloads-open { root.privacy-open = false; root.inspector-open = false; }
                        }
                    }
                }
                if root.navigation-error != "": Text {
                    text: root.navigation-error;
                }
                if root.downloads-open: VerticalLayout {
                    height: 148px;
                    padding: 8px;
                    spacing: 4px;
                    HorizontalLayout {
                        spacing: 8px;
                        LineEdit {
                            text <=> root.download-address;
                            horizontal-stretch: 1;
                            placeholder-text: "File URL";
                            enabled: root.persistent-profile;
                            accepted => { root.start-download(self.text); }
                        }
                        Button {
                            text: "Download";
                            enabled: root.persistent-profile;
                            clicked => { root.start-download(root.download-address); }
                        }
                        Button {
                            text: "Cancel all";
                            enabled: root.persistent-profile;
                            clicked => { root.cancel-downloads(); }
                        }
                    }
                    Text {
                        text: root.download-message;
                        overflow: elide;
                    }
                    ScrollView {
                        horizontal-scrollbar-policy: always-off;
                        viewport-height: root.download-rows.length * 22px;
                        for row[index] in root.download-rows: Text {
                            y: index * 22px;
                            width: parent.width;
                            height: 22px;
                            text: row;
                            overflow: elide;
                        }
                    }
                }
                if root.privacy-open: VerticalLayout {
                    padding: 8px;
                    spacing: 6px;
                    Text {
                        text: "Privacy Center · " + root.current-profile;
                        font-weight: 600;
                    }
                    CheckBox {
                        text: "Restore tabs on next launch";
                        enabled: root.persistent-profile;
                        checked: root.restore-tabs;
                        toggled => { root.set-restore-tabs(self.checked); }
                    }
                    CheckBox {
                        text: "Clear cookies when this profile closes";
                        enabled: root.persistent-profile;
                        checked: root.clear-cookies-on-exit;
                        toggled => { root.set-clear-cookies-on-exit(self.checked); }
                    }
                    CheckBox {
                        text: "Restrict third-party network cookies";
                        enabled: root.persistent-profile;
                        checked: root.restrict-network-cookies;
                        toggled => { root.set-restrict-network-cookies(self.checked); }
                    }
                    CheckBox {
                        text: "Block ads and trackers";
                        checked <=> root.block-ads;
                    }
                    HorizontalLayout {
                        spacing: 8px;
                        profile-name := LineEdit {
                            placeholder-text: "Profile name";
                            horizontal-stretch: 1;
                            accepted => { root.open-profile(self.text); }
                        }
                        Button {
                            text: "Open profile";
                            clicked => { root.open-profile(profile-name.text); }
                        }
                        Button {
                            text: "Private window";
                            clicked => { root.open-private(); }
                        }
                    }
                    HorizontalLayout {
                        spacing: 8px;
                        Button {
                            text: "Clear cookies";
                            enabled: !root.clearing-cookies;
                            clicked => { root.clear-cookies(); }
                        }
                        Button {
                            text: "Clear HTTP cache";
                            clicked => { root.clear-http-cache(); }
                        }
                    }
                    Button {
                        text: "Clear cookies for this site";
                        clicked => { root.clear-site-cookies(); }
                    }
                    HorizontalLayout {
                        spacing: 6px;
                        Button {
                            text: "Clear current site storage";
                            clicked => { root.clear-site-storage(); }
                        }
                        Button {
                            text: root.site-data-open ? "Hide stored sites" : "Show stored sites";
                            clicked => {
                                root.site-data-open = !root.site-data-open;
                                if root.site-data-open { root.refresh-site-data(); }
                            }
                        }
                    }
                    if root.site-data-open: ScrollView {
                        height: 110px;
                        horizontal-scrollbar-policy: always-off;
                        viewport-height: max(self.visible-height, root.site-data-rows.length * 31px);
                        if root.site-data-rows.length == 0: Text {
                            text: "No cookies or web storage found.";
                            height: 28px;
                            vertical-alignment: center;
                        }
                        for site[index] in root.site-data-rows: HorizontalLayout {
                            y: index * 31px;
                            height: 30px;
                            width: parent.width;
                            spacing: 6px;
                            Text {
                                text: site;
                                vertical-alignment: center;
                                horizontal-stretch: 1;
                                overflow: elide;
                            }
                            Button {
                                text: root.site-purge-on-exit[index] ? "Keep on exit" : "Clear on exit";
                                enabled: root.persistent-profile;
                                clicked => { root.toggle-site-retention(site); }
                            }
                            Button {
                                text: "Clear site data";
                                clicked => { root.remove-site-data(site); }
                            }
                        }
                    }
                    Button {
                        text: root.permissions-open ? "Hide permission activity" : "Permission activity";
                        clicked => { root.permissions-open = !root.permissions-open; }
                    }
                    if root.permissions-open: VerticalLayout {
                        spacing: 4px;
                        Text {
                            text: "Permission requests reported for this tab";
                            color: root.quiet;
                            overflow: elide;
                        }
                        if root.permission-rows.length == 0: Text {
                            text: "No permission requests recorded.";
                            color: root.quiet;
                        }
                        if root.permission-rows.length > 0: ScrollView {
                            height: 66px;
                            horizontal-scrollbar-policy: always-off;
                            viewport-height: max(self.visible-height, root.permission-rows.length * 22px);
                            for row[index] in root.permission-rows: Text {
                                y: index * 22px;
                                width: parent.width;
                                height: 22px;
                                text: row;
                                overflow: elide;
                            }
                        }
                    }
                    if root.passwords-available: Button {
                        text: "Passwords for this site";
                        clicked => {
                            root.passwords-open = !root.passwords-open;
                            if !root.passwords-open { root.login-secret = ""; }
                        }
                    }
                    if root.passwords-available && root.passwords-open: VerticalLayout {
                        spacing: 5px;
                        HorizontalLayout {
                            spacing: 6px;
                            LineEdit { text <=> root.login-name; placeholder-text: "Username"; }
                            LineEdit {
                                text <=> root.login-secret;
                                placeholder-text: "Password";
                                input-type: password;
                            }
                        }
                        HorizontalLayout {
                            spacing: 6px;
                            Button {
                                text: "Save or replace";
                                enabled: !root.login-checking;
                                clicked => { root.login-action(0); }
                            }
                            Button {
                                text: "Fill focused password";
                                enabled: !root.login-checking;
                                clicked => { root.login-action(1); }
                            }
                            Button {
                                text: "Delete";
                                enabled: !root.login-checking;
                                clicked => { root.login-action(2); }
                            }
                        }
                        if root.login-message != "": Text {
                            text: root.login-message;
                            overflow: elide;
                        }
                    }
                    if root.contact-autofill-available: Button {
                        text: "Contact autofill";
                        clicked => { root.contact-settings-open = !root.contact-settings-open; }
                    }
                    if root.contact-autofill-available && root.contact-settings-open: VerticalLayout {
                        spacing: 5px;
                        HorizontalLayout {
                            spacing: 6px;
                            LineEdit { text <=> root.contact-name; placeholder-text: "Full name"; }
                            LineEdit { text <=> root.contact-email; placeholder-text: "Email address"; }
                        }
                        HorizontalLayout {
                            spacing: 6px;
                            LineEdit { text <=> root.contact-telephone; placeholder-text: "Telephone"; }
                            LineEdit { text <=> root.contact-street; placeholder-text: "Street address"; }
                        }
                        HorizontalLayout {
                            spacing: 6px;
                            LineEdit { text <=> root.contact-city; placeholder-text: "City"; }
                            LineEdit { text <=> root.contact-postal-code; placeholder-text: "Postal code"; }
                        }
                        HorizontalLayout {
                            spacing: 6px;
                            Button {
                                text: "Save contact";
                                clicked => { root.save-contact(); }
                            }
                            Button {
                                text: "Fill focused form";
                                clicked => { root.fill-contact(); }
                            }
                            Button {
                                text: "Delete";
                                clicked => { root.clear-contact(); }
                            }
                        }
                        if root.contact-message != "": Text {
                            text: root.contact-message;
                            overflow: elide;
                        }
                    }
                    Text {
                        text: root.privacy-message != "" ? root.privacy-message : "Clearing cookies may sign you out.";
                        overflow: elide;
                    }
                }
                if root.inspector-open: VerticalLayout {
                    height: 140px;
                    padding: 8px;
                    spacing: 4px;
                    HorizontalLayout {
                        spacing: 8px;
                        Text {
                            text: "Network Inspector";
                            font-weight: 600;
                            vertical-alignment: center;
                            horizontal-stretch: 1;
                        }
                        ComboBox {
                            model: ["All requests", "HTTP errors", "No response", "Redirects", "Blocked"];
                            current-index <=> root.inspector-filter;
                        }
                        Button {
                            text: "Clear";
                            enabled: root.inspector-has-entries;
                            clicked => { root.clear-inspector(); }
                        }
                    }
                    HorizontalLayout {
                        spacing: 8px;
                        LineEdit {
                            text <=> root.inspector-search;
                            placeholder-text: "Filter by host or origin";
                            horizontal-stretch: 1;
                        }
                        CheckBox {
                            text: "Slowest first";
                            checked <=> root.inspector-slowest-first;
                        }
                        Button {
                            text: root.inspector-paused ? "Resume" : "Pause";
                            clicked => { root.inspector-paused = !root.inspector-paused; }
                        }
                    }
                    if root.request-rows.length == 0: Text {
                        text: root.inspector-has-entries ? "No requests match this filter." : root.inspector-paused ? "Recording paused." : "Requests appear as this tab loads.";
                        vertical-stretch: 1;
                    }
                    if root.request-rows.length > 0: ScrollView {
                        horizontal-scrollbar-policy: always-off;
                        viewport-height: root.request-rows.length * 22px;
                        for request[index] in root.request-rows: Text {
                            y: index * 22px;
                            width: parent.width;
                            height: 22px;
                            text: request;
                            overflow: elide;
                        }
                    }
                }
                page-area := Rectangle {
                    vertical-stretch: 1;
                    clip: true;
                    Rectangle {
                        width: parent.width;
                        height: 2px;
                        background: root.quiet;
                        visible: root.loading;
                        z: 1;
                    }
                    page-focus-scope := FocusScope {
                        focus-on-click: false;
                        focus-on-tab-navigation: false;
                        changed has-focus => { root.page-focus(self.has-focus); }
                        key-pressed(event) => {
                            root.page-key(event, true);
                            accept
                        }
                        key-released(event) => {
                            root.page-key(event, false);
                            accept
                        }
                        TouchArea {
                            width: parent.width;
                            height: parent.height;
                            enabled: self.width > 0px && self.height > 0px;
                            property <bool> left-down;
                            property <float> page-x: self.mouse-x / max(self.width, 1px);
                            property <float> page-y: self.mouse-y / max(self.height, 1px);

                            changed has-hover => {
                                if !self.has-hover { root.page-leave(); }
                            }
                            pointer-event(event) => {
                                if event.kind == PointerEventKind.move {
                                    root.page-move(self.page-x, self.page-y);
                                }
                                if event.button == PointerEventButton.left {
                                    if event.kind == PointerEventKind.down {
                                        page-focus-scope.focus();
                                        self.left-down = true;
                                        root.page-button(self.page-x, self.page-y, true);
                                    }
                                    if event.kind == PointerEventKind.up && self.left-down {
                                        self.left-down = false;
                                        root.page-button(self.page-x, self.page-y, false);
                                    }
                                }
                                if event.kind == PointerEventKind.cancel && self.left-down {
                                    self.left-down = false;
                                    root.page-button(-1, -1, false);
                                }
                            }
                            scroll-event(event) => {
                                root.page-wheel(self.page-x, self.page-y,
                                    event.delta-x / max(self.width, 1px), event.delta-y / max(self.height, 1px));
                                accept
                            }
                            Image {
                                width: parent.width;
                                height: parent.height;
                                source: root.frame;
                                image-fit: fill;
                            }
                        }
                    }
                    if root.browser-page > 0: Rectangle {
                        width: parent.width;
                        height: parent.height;
                        background: root.start-fill;
                        z: 3;
                        TouchArea { }
                        ScrollView {
                            width: min(parent.width, 720px);
                            height: parent.height;
                            x: (parent.width - self.width) / 2;
                            horizontal-scrollbar-policy: always-off;
                            VerticalLayout {
                                padding: 28px;
                                spacing: 12px;
                                Text {
                                    text: "Settings";
                                    color: root.ink;
                                    font-size: 24px;
                                    font-weight: 600;
                                }
                                HorizontalLayout {
                                    spacing: 12px;
                                    Text { text: "Appearance"; color: root.ink; vertical-alignment: center; horizontal-stretch: 1; }
                                    ComboBox {
                                        model: ["System", "Light", "Dark"];
                                        current-index: root.appearance;
                                        selected(_) => { root.choose-appearance(self.current-index); }
                                    }
                                }
                                HorizontalLayout {
                                    spacing: 8px;
                                    ChromeButton {
                                        label: "Privacy Center";
                                        icon: ChromeIcons.privacy;
                                        ink: root.ink;
                                        fill: root.selected;
                                        selected: true;
                                        clicked => { root.privacy-open = !root.privacy-open; root.inspector-open = false; root.downloads-open = false; }
                                    }
                                    ChromeButton {
                                        label: "Downloads";
                                        icon: ChromeIcons.download;
                                        ink: root.ink;
                                        fill: root.selected;
                                        selected: true;
                                        clicked => { root.downloads-open = !root.downloads-open; root.inspector-open = false; root.privacy-open = false; }
                                    }
                                }
                                HorizontalLayout {
                                    spacing: 12px;
                                    Text { text: "Address bar search"; color: root.ink; vertical-alignment: center; horizontal-stretch: 1; }
                                    ComboBox {
                                        model: ["DuckDuckGo", "Google", "Bing"];
                                        current-index: root.search-engine;
                                        selected(_) => { root.set-search-engine(self.current-index); }
                                    }
                                }
                                CheckBox {
                                    text: "Restore tabs on startup";
                                    enabled: root.persistent-profile;
                                    checked: root.restore-tabs;
                                    toggled => { root.set-restore-tabs(self.checked); }
                                }
                            }
                        }
                    }
                    Rectangle {
                        visible: root.new-tab-page && root.browser-page == 0;
                        width: parent.width;
                        height: parent.height;
                        background: root.start-fill;
                        RouteMark {
                            x: (parent.width - self.width) / 2;
                            y: start-box.y - self.height - 25px;
                            width: 82px;
                            height: 30px;
                            ink: root.mark-ink;
                        }
                        start-box := Rectangle {
                            x: (parent.width - self.width) / 2;
                            y: (parent.height - self.height) / 2 - 5px;
                            width: min(546px, parent.width - 48px);
                            height: 48px;
                            border-radius: self.height / 2;
                            background: root.omnibox;
                            border-width: start-address.has-focus ? 1px : 0px;
                            border-color: root.quiet;
                            SearchMark {
                                x: 17px;
                                y: (parent.height - 20px) / 2;
                                width: 20px;
                                height: 20px;
                                ink: root.quiet;
                            }
                            Text {
                                x: 48px;
                                height: parent.height;
                                text: "Search or enter an address";
                                visible: root.address == "";
                                color: root.quiet;
                                vertical-alignment: center;
                                font-size: 15px;
                            }
                            start-address := TextInput {
                                x: 48px;
                                width: parent.width - 64px;
                                height: parent.height;
                                enabled: root.new-tab-page;
                                text <=> root.address;
                                color: root.ink;
                                selection-background-color: root.ink;
                                selection-foreground-color: root.field;
                                vertical-alignment: center;
                                single-line: true;
                                font-size: 15px;
                                accessible-label: "Search or enter an address";
                                accepted => { root.navigate(self.text); }
                            }
                        }
                        TouchArea {
                            width: parent.width;
                            height: parent.height;
                            enabled: root.profile-menu-open;
                            z: 1;
                            clicked => { root.profile-menu-open = false; }
                        }
                        profile-picker := ChromeButton {
                            x: (parent.width - self.width) / 2;
                            y: start-box.y + start-box.height + 26px;
                            width: min(250px, max(172px, self.min-width));
                            height: 38px;
                            z: 2;
                            label: root.profile-status;
                            icon: ChromeIcons.chevron;
                            trailing-icon: true;
                            accessible-label: "Profile and connection settings";
                            ink: root.ink;
                            fill: root.omnibox;
                            selected: true;
                            border-radius: self.height / 2;
                            clicked => {
                                root.profile-menu-open = !root.profile-menu-open;
                                if root.profile-menu-open { profile-jump.focus(); }
                            }
                        }
                        profile-menu := Rectangle {
                            visible: root.profile-menu-open;
                            z: 3;
                            x: (parent.width - self.width) / 2;
                            y: min(profile-picker.y + profile-picker.height + 8px, parent.height - self.height - 8px);
                            width: min(320px, parent.width - 32px);
                            height: 106px;
                            border-width: 1px;
                            border-color: root.line;
                            border-radius: 12px;
                            background: root.dark ? #2b2c2e : #ffffff;
                            TouchArea { }
                            VerticalLayout {
                                padding: 9px;
                                spacing: 6px;
                                Text {
                                    text: root.profile-status;
                                    color: root.quiet;
                                    vertical-alignment: center;
                                }
                                HorizontalLayout {
                                    spacing: 5px;
                                    profile-jump := LineEdit {
                                        placeholder-text: "Profile name";
                                        horizontal-stretch: 1;
                                        accepted => {
                                            root.profile-menu-open = false;
                                            root.open-profile(self.text);
                                        }
                                    }
                                    ChromeButton {
                                        label: "Open";
                                        ink: root.ink;
                                        fill: root.selected;
                                        clicked => {
                                            root.profile-menu-open = false;
                                            root.open-profile(profile-jump.text);
                                        }
                                    }
                                }
                                ChromeButton {
                                    label: "Privacy Center";
                                    icon: ChromeIcons.privacy;
                                    left-label: true;
                                    ink: root.ink;
                                    fill: root.selected;
                                    clicked => {
                                        root.profile-menu-open = false;
                                        root.privacy-open = true;
                                        root.inspector-open = false;
                                        root.downloads-open = false;
                                    }
                                }
                            }
                        }
                    }
                }
                Rectangle { height: 1px; background: root.line; }
                HorizontalLayout {
                    padding-left: 12px;
                    padding-right: 8px;
                    height: 34px;
                    Text {
                        text: root.profile-status;
                        color: root.quiet;
                        vertical-alignment: center;
                        horizontal-stretch: 1;
                        overflow: elide;
                    }
                    ChromeButton {
                        label: "Network Inspector";
                        icon: ChromeIcons.network;
                        ink: root.ink;
                        fill: root.selected;
                        selected: root.inspector-open;
                        clicked => {
                            root.inspector-open = !root.inspector-open;
                            if root.inspector-open { root.privacy-open = false; root.downloads-open = false; }
                        }
                    }
                }
            }
        }
    }
}

fn sync_inspector_capture(epoch: &AtomicUsize, enabled: bool) {
    // Capture transitions run on the UI thread. Odd epochs accept entries.
    let previous = epoch.load(Ordering::Relaxed);
    if (previous % 2 == 1) != enabled {
        epoch.store(previous.wrapping_add(1), Ordering::Release);
    }
}

#[derive(Clone)]
struct ServoWake {
    window: slint::Weak<Preview>,
    queued: Arc<AtomicBool>,
}

impl EventLoopWaker for ServoWake {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }

    fn wake(&self) {
        if self.queued.swap(true, Ordering::AcqRel) {
            return;
        }
        let queued = self.queued.clone();
        if self
            .window
            .upgrade_in_event_loop(move |window| {
                queued.store(false, Ordering::Release);
                window.invoke_pump();
            })
            .is_err()
        {
            self.queued.store(false, Ordering::Release);
        }
    }
}

#[derive(Default)]
struct Tabs {
    views: Vec<WebView>,
    internal: HashMap<WebViewId, i32>,
    active: usize,
}

impl Tabs {
    fn active(&self) -> Option<WebView> {
        self.views.get(self.active).cloned()
    }
}

type SharedTabs = Rc<RefCell<Tabs>>;

fn update_tab_strip(preview: &Preview, tabs: &Tabs) {
    let labels: Vec<SharedString> = tabs
        .views
        .iter()
        .map(|view| {
            match tabs.internal.get(&view.id()) {
                Some(1) => return "Settings".into(),
                _ => {}
            }
            let url = view.url();
            url.as_ref().and_then(url::Url::host_str).map_or_else(
                || "New tab".into(),
                |host| host.chars().take(17).collect::<String>().into(),
            )
        })
        .collect();
    if !preview.get_tab_labels().iter().eq(labels.iter().cloned()) {
        preview.set_tab_labels(ModelRc::new(VecModel::from(labels)));
    }
    preview.set_active_tab(tabs.active as i32);
}

fn is_loading(status: LoadStatus) -> bool {
    matches!(status, LoadStatus::Started | LoadStatus::HeadParsed)
}

fn update_address(preview: &Preview, url: Option<&url::Url>) {
    preview.set_new_tab_page(url.is_none_or(|url| url.as_str() == START_PAGE));
    let address = url
        .filter(|url| web_address(url.as_str()).is_some())
        .map_or("", url::Url::as_str);
    preview.set_address(address.into());
    preview.set_login_name("".into());
    preview.set_login_secret("".into());
    preview.set_navigation_error("".into());
}

fn build_tab(
    servo: &servo::Servo,
    ready: Rc<FrameReady>,
    url: Option<url::Url>,
) -> Result<WebView, Box<dyn std::error::Error>> {
    let context = Rc::new(
        SoftwareRenderingContext::new(PhysicalSize::new(1, 1))
            .map_err(|error| io::Error::other(format!("{error:?}")))?,
    );
    let view = WebViewBuilder::new(servo, context)
        .url(url.unwrap_or(url::Url::parse(START_PAGE)?))
        .delegate(ready)
        .build();
    Ok(view)
}

fn show_active(
    preview: &Preview,
    tabs: &SharedTabs,
    ready: &FrameReady,
    previous: Option<WebView>,
) {
    let Some(next) = tabs.borrow().active() else {
        return;
    };
    ready.active.set(Some(next.id()));
    preview.set_browser_page(tabs.borrow().internal.get(&next.id()).copied().unwrap_or(0));
    if let Some(previous) = previous.filter(|view| view.id() != next.id()) {
        previous.set_focused(false);
        previous.hide();
    }
    preview.set_frame(Image::default());
    next.show();
    next.set_focused(preview.get_page_focused());
    update_address(preview, next.url().as_ref());
    preview.set_loading(is_loading(next.load_status()));
    preview.set_can_go_back(next.can_go_back());
    preview.set_can_go_forward(next.can_go_forward());
    update_tab_strip(preview, &tabs.borrow());
    ready.dirty.set(true);
    preview.invoke_request_pump();
    ready.refresh_inspector(preview);
    ready.refresh_permissions(preview);
    ready.update_ime(preview);
}

struct FrameReady {
    active: Cell<Option<WebViewId>>,
    tabs: Weak<RefCell<Tabs>>,
    journal: RefCell<network_journal::NetworkJournal>,
    journal_dirty: Cell<bool>,
    permissions: RefCell<HashMap<WebViewId, Vec<&'static str>>>,
    adblock: adblocker::AdBlocker,
    ime_controls: RefCell<HashMap<WebViewId, (EmbedderControlId, DeviceIntRect)>>,
    tabs_smoke: bool,
    dirty: Cell<bool>,
    navigation_smoke: bool,
    smoke_reload: Cell<u8>,
    smoke_saw_loading: Cell<bool>,
    pointer_smoke: bool,
    keyboard_smoke: bool,
    resize_smoke: bool,
    preview: slint::Weak<Preview>,
}

impl FrameReady {
    fn refresh_permissions(&self, preview: &Preview) {
        let permissions = self.permissions.borrow();
        let rows: Vec<SharedString> = self
            .active
            .get()
            .and_then(|id| permissions.get(&id))
            .into_iter()
            .flatten()
            .map(|name| format!("{name} · Blocked").into())
            .collect();
        preview.set_permission_rows(ModelRc::new(VecModel::from(rows)));
    }

    fn update_ime(&self, preview: &Preview) {
        if !preview.get_page_focused() {
            return;
        }
        let target = self
            .active
            .get()
            .and_then(|tab| self.ime_controls.borrow().get(&tab).map(|(_, rect)| *rect));
        preview.window().with_winit_window(|window| {
            window.set_ime_allowed(target.is_some());
            if let Some(rect) = target {
                let scale = self
                    .tabs
                    .upgrade()
                    .and_then(|tabs| tabs.borrow().active())
                    .map_or(1., |view| view.hidpi_scale_factor().0)
                    .max(0.01);
                window.set_ime_cursor_area(
                    winit::dpi::LogicalPosition::new(
                        preview.get_page_left() + rect.min.x as f32 / scale,
                        preview.get_page_top() + rect.min.y as f32 / scale,
                    ),
                    winit::dpi::LogicalSize::new(
                        rect.width() as f32 / scale,
                        rect.height() as f32 / scale,
                    ),
                );
            }
        });
    }
    fn refresh_inspector(&self, preview: &Preview) {
        self.journal_dirty.set(false);
        if !preview.get_inspector_open() {
            return;
        }
        let journal = self.journal.borrow();
        let outcome = network_journal::Outcome::from_filter(preview.get_inspector_filter());
        let search = preview.get_inspector_search().trim().to_ascii_lowercase();
        preview.set_inspector_has_entries(
            self.active
                .get()
                .is_some_and(|tab| journal.has_entries(tab)),
        );
        let entries: Vec<SharedString> = self
            .active
            .get()
            .into_iter()
            .flat_map(|tab| {
                journal.entries(tab, outcome, &search, preview.get_inspector_slowest_first())
            })
            .map(SharedString::from)
            .collect();
        preview.set_request_rows(ModelRc::new(VecModel::from(entries)));
    }
}

impl WebViewDelegate for FrameReady {
    fn request_permission(&self, view: WebView, request: servo::PermissionRequest) {
        use embedder_traits::PermissionFeature::*;

        let label = match request.feature() {
            Geolocation => "Location",
            Notifications => "Notifications",
            Push => "Push messages",
            Midi => "MIDI devices",
            Camera => "Camera",
            Microphone => "Microphone",
            Speaker => "Speaker selection",
            DeviceInfo => "Media device information",
            BackgroundSync => "Background sync",
            Bluetooth => "Bluetooth",
            PersistentStorage => "Persistent storage",
            ScreenWakeLock(_) => "Screen wake lock",
            Gamepad => "Gamepad",
        };
        request.deny();
        let id = view.id();
        {
            let mut permissions = self.permissions.borrow_mut();
            let entries = permissions.entry(id).or_default();
            if !entries.contains(&label) {
                entries.push(label);
            }
        }
        if self.active.get() == Some(id) {
            if let Some(preview) = self.preview.upgrade() {
                self.refresh_permissions(&preview);
            }
        }
    }

    fn show_embedder_control(&self, view: WebView, control: EmbedderControl) {
        if let EmbedderControl::InputMethod(control) = control {
            self.ime_controls
                .borrow_mut()
                .insert(view.id(), (control.id(), control.position()));
            if let Some(preview) = self.preview.upgrade() {
                self.update_ime(&preview);
            }
        }
    }

    fn hide_embedder_control(&self, view: WebView, id: EmbedderControlId) {
        let removed = {
            let mut controls = self.ime_controls.borrow_mut();
            if controls
                .get(&view.id())
                .is_some_and(|(current, _)| *current == id)
            {
                controls.remove(&view.id());
                true
            } else {
                false
            }
        };
        if removed {
            if let Some(preview) = self.preview.upgrade() {
                self.update_ime(&preview);
            }
        }
    }
    fn notify_url_changed(&self, view: WebView, url: url::Url) {
        net::route_policy::update_top_level_origin(view.id(), Some(&url));
        self.permissions.borrow_mut().remove(&view.id());
        if let (Some(preview), Some(tabs)) = (self.preview.upgrade(), self.tabs.upgrade()) {
            if self.active.get() == Some(view.id()) {
                update_address(&preview, Some(&url));
                self.refresh_permissions(&preview);
            }
            update_tab_strip(&preview, &tabs.borrow());
        }
    }

    fn notify_history_changed(&self, webview: WebView, _: Vec<url::Url>, _: usize) {
        if self.active.get() != Some(webview.id()) {
            return;
        }
        if let Some(preview) = self.preview.upgrade() {
            preview.set_can_go_back(webview.can_go_back());
            preview.set_can_go_forward(webview.can_go_forward());
        }
    }

    fn notify_load_status_changed(&self, view: WebView, status: LoadStatus) {
        if self.active.get() != Some(view.id()) {
            return;
        }
        let loading = is_loading(status);
        if let Some(preview) = self.preview.upgrade() {
            preview.set_loading(loading);
        }
        if self.navigation_smoke {
            if loading {
                self.smoke_saw_loading.set(true);
            }
            self.dirty.set(true);
        }
    }

    fn load_web_resource(&self, view: WebView, load: servo::WebResourceLoad) {
        let request = load.request();
        let blocked = self
            .preview
            .upgrade()
            .is_some_and(|preview| preview.get_block_ads())
            && self.adblock.blocks(
                request,
                request
                    .referrer_url
                    .as_ref()
                    .map(servo::ServoUrl::as_url)
                    .or(view.url().as_ref()),
            );
        if blocked
            && self.active.get() == Some(view.id())
            && self.preview.upgrade().is_some_and(|preview| {
                preview.get_inspector_open() && !preview.get_inspector_paused()
            })
        {
            self.journal.borrow_mut().record_blocked(
                view.id(),
                request.method.as_str(),
                request.url.as_url(),
            );
            self.journal_dirty.set(true);
        }
        if blocked {
            let response = embedder_traits::WebResourceResponse::new(request.url.as_url().clone());
            load.intercept(response).cancel();
            return;
        }
        if self.navigation_smoke
            && request.is_for_main_frame
            && (request.url.as_str() == SMOKE_ADDRESS
                || self.tabs_smoke && request.url.as_str() == SECOND_TAB_ADDRESS)
        {
            let url = url::Url::parse(request.url.as_str()).expect("constant test URL");
            let second_tab = url.as_str() == SECOND_TAB_ADDRESS;
            let mut headers = http::HeaderMap::new();
            headers.insert(
                http::header::CONTENT_TYPE,
                http::HeaderValue::from_static("text/html"),
            );
            let response = embedder_traits::WebResourceResponse::new(url).headers(headers);
            let mut intercepted = load.intercept(response);
            if self.resize_smoke {
                intercepted.send_body_data(RESIZE_PAGE.as_bytes().to_vec());
                intercepted.finish();
                return;
            }
            if self.keyboard_smoke {
                intercepted.send_body_data(KEYBOARD_PAGE.as_bytes().to_vec());
                intercepted.finish();
                return;
            }
            if self.pointer_smoke {
                intercepted.send_body_data(POINTER_PAGE.as_bytes().to_vec());
                intercepted.finish();
                return;
            }
            let color = match (second_tab, self.smoke_reload.get()) {
                (true, _) | (false, 1) => "orange",
                (false, 2) => "purple",
                _ => "green",
            };
            let html =
                format!("<!doctype html><body style='background:{color}'>Navigation test</body>");
            intercepted.send_body_data(html.into_bytes());
            intercepted.finish();
        }
    }
    fn notify_new_frame_ready(&self, view: WebView) {
        if self.active.get() == Some(view.id()) {
            self.dirty.set(true);
        }
    }
}

#[derive(Debug)]
enum SmokeStep {
    Start,
    Destination,
    Back,
    Forward,
    Reload,
    FunctionReload,
    Network,
    ClearCookies,
    Download,
    NewTab,
    SecondTab,
    SecondTabRecorded,
    FirstTab,
    CloseTab,
    RemainingTab,
    Click,
    Scroll,
    Type,
    Backspace,
    Composition,
    Wide,
    WideClick,
    Narrow,
    Complete,
}

const MAX_SURFACE_EDGE: f32 = 4096.0;
const MAX_SURFACE_PIXELS: f32 = 4_194_304.0;
const RESIZE_PAGE: &str = r#"<!doctype html>
<style>
html { background: green }
@media (min-width: 880px) {
    html { background: orange }
    html.clicked { background: purple }
}
button { position: fixed; right: 24px; bottom: 24px; width: 80px; height: 40px }
</style>
<button onclick="document.documentElement.classList.add('clicked')">Resize test</button>"#;

fn viewport(width: f32, height: f32, dpi: f32) -> Option<(PhysicalSize<u32>, f32)> {
    if width <= 0. || height <= 0. {
        return None;
    }
    // Bound the CPU readback and the copy into Slint on large or high-DPI windows.
    let scale = dpi
        .min(MAX_SURFACE_EDGE / width.max(height))
        .min((MAX_SURFACE_PIXELS / (width * height)).sqrt());
    let physical = |dimension: f32| (dimension * scale).round().max(1.) as u32;
    Some((PhysicalSize::new(physical(width), physical(height)), scale))
}
const KEYBOARD_PAGE: &str = r#"<!doctype html>
<style>
body { margin: 0 }
input { box-sizing: border-box; width: 100%; height: 100vh; background: green; border: 0 }
</style>
<input oninput="this.style.background = this.value === 'a\u044f' ? 'purple' : this.value === 'a' ? 'orange' : this.value === 'a\u65e5' ? 'teal' : 'green'">"#;

fn servo_key(text: &str) -> Option<Key> {
    use slint::platform::Key as SlintKey;
    let key = [
        (SlintKey::Backspace, NamedKey::Backspace),
        (SlintKey::Delete, NamedKey::Delete),
        (SlintKey::Return, NamedKey::Enter),
        (SlintKey::Tab, NamedKey::Tab),
        (SlintKey::Backtab, NamedKey::Tab),
        (SlintKey::Escape, NamedKey::Escape),
        (SlintKey::LeftArrow, NamedKey::ArrowLeft),
        (SlintKey::RightArrow, NamedKey::ArrowRight),
        (SlintKey::UpArrow, NamedKey::ArrowUp),
        (SlintKey::DownArrow, NamedKey::ArrowDown),
        (SlintKey::Home, NamedKey::Home),
        (SlintKey::End, NamedKey::End),
        (SlintKey::PageUp, NamedKey::PageUp),
        (SlintKey::PageDown, NamedKey::PageDown),
        (SlintKey::Control, NamedKey::Control),
        (SlintKey::ControlR, NamedKey::Control),
        (SlintKey::Shift, NamedKey::Shift),
        (SlintKey::ShiftR, NamedKey::Shift),
        (SlintKey::Alt, NamedKey::Alt),
        (SlintKey::AltGr, NamedKey::AltGraph),
        (SlintKey::Meta, NamedKey::Meta),
        (SlintKey::MetaR, NamedKey::Meta),
    ]
    .into_iter()
    .find_map(|(slint_key, servo_key)| {
        let mut chars = text.chars();
        (chars.next() == Some(char::from(slint_key)) && chars.next().is_none())
            .then_some(Key::Named(servo_key))
    });
    key.or_else(|| {
        (!text.is_empty()
            && text
                .chars()
                .all(|c| !c.is_control() && !('\u{e000}'..='\u{f8ff}').contains(&c)))
        .then(|| Key::Character(text.into()))
    })
}

fn all_site_data() -> servo::StorageType {
    servo::StorageType::Cookies | servo::StorageType::Local | servo::StorageType::Session
}

fn refresh_site_data(window: &Preview, servo: &servo::Servo, retention: &retention::Retention) {
    let sites: std::collections::BTreeSet<_> = servo
        .site_data_manager()
        .site_data(all_site_data())
        .into_iter()
        .map(|site| site.name())
        .chain(retention.sites().map(str::to_owned))
        .collect();
    let flags: Vec<_> = sites.iter().map(|site| retention.contains(site)).collect();
    let labels: Vec<SharedString> = sites.into_iter().map(Into::into).collect();
    window.set_site_purge_on_exit(ModelRc::new(VecModel::from(flags)));
    window.set_site_data_rows(ModelRc::new(VecModel::from(labels)));
}

fn purge_retained_sites(servo: &servo::Servo, retention: &retention::Retention) {
    let sites: Vec<_> = retention.sites().collect();
    if !sites.is_empty() {
        servo
            .site_data_manager()
            .clear_site_data(&sites, all_site_data());
    }
}

fn clear_active_site(
    window: &Preview,
    tabs: &SharedTabs,
    servo: &servo::Servo,
    storage: servo::StorageType,
    retention: &retention::Retention,
) {
    let url = tabs.borrow().active().and_then(|view| view.url());
    let Some(url) = url.filter(|url| matches!(url.scheme(), "http" | "https")) else {
        window.set_privacy_message("Open an HTTP(S) site first.".into());
        return;
    };
    let Some(host) = url.host() else { return };
    let host = match host {
        url::Host::Domain(host) => host.trim_end_matches('.').to_owned(),
        url::Host::Ipv4(ip) => ip.to_string(),
        url::Host::Ipv6(ip) => ip.to_string(),
    };
    let manager = servo.site_data_manager();
    let sites: Vec<_> = manager
        .site_data(storage)
        .into_iter()
        .map(|site| site.name())
        .filter(|site| {
            host == *site
                || host
                    .strip_suffix(site)
                    .is_some_and(|prefix| prefix.ends_with('.'))
        })
        .collect();
    if sites.is_empty() {
        window.set_privacy_message("There are no matching records for this site.".into());
        return;
    }
    let names: Vec<_> = sites.iter().map(String::as_str).collect();
    manager.clear_site_data(&names, storage);
    window.set_privacy_message("Selected data for this site was cleared.".into());
    if window.get_site_data_open() {
        refresh_site_data(window, servo, retention);
    }
}

fn connect_site_data(
    preview: &Preview,
    tabs: &SharedTabs,
    servo: &servo::Servo,
    retention: &Rc<RefCell<retention::Retention>>,
    profile: Option<&std::path::Path>,
) {
    if let Some(directory) = profile.map(std::path::Path::to_owned) {
        let rules = retention.clone();
        let engine = servo.clone();
        let window = preview.as_weak();
        preview.on_toggle_site_retention(move |site| {
            let Some(window) = window.upgrade() else {
                return;
            };
            let mut rules = rules.borrow_mut();
            match rules.toggle(&directory, site.as_str()) {
                Ok(()) => {
                    let message = if rules.contains(site.as_str()) {
                        "Cookies and web storage will clear when this profile closes."
                    } else {
                        "This site will follow the profile's default retention."
                    };
                    window.set_privacy_message(message.into());
                    refresh_site_data(&window, &engine, &rules);
                }
                Err(error) => window.set_privacy_message(error.to_string().into()),
            }
        });
    }
    let engine = servo.clone();
    let active = tabs.clone();
    let window = preview.as_weak();
    let rules = retention.clone();
    preview.on_clear_site_cookies(move || {
        if let Some(window) = window.upgrade() {
            clear_active_site(
                &window,
                &active,
                &engine,
                servo::StorageType::Cookies,
                &rules.borrow(),
            );
        }
    });
    let engine = servo.clone();
    let active = tabs.clone();
    let window = preview.as_weak();
    let rules = retention.clone();
    preview.on_clear_site_storage(move || {
        if let Some(window) = window.upgrade() {
            clear_active_site(
                &window,
                &active,
                &engine,
                servo::StorageType::Local | servo::StorageType::Session,
                &rules.borrow(),
            );
        }
    });
    let engine = servo.clone();
    let window = preview.as_weak();
    let rules = retention.clone();
    preview.on_refresh_site_data(move || {
        if let Some(window) = window.upgrade() {
            refresh_site_data(&window, &engine, &rules.borrow());
        }
    });
    let engine = servo.clone();
    let window = preview.as_weak();
    let rules = retention.clone();
    preview.on_remove_site_data(move |site| {
        if let Some(window) = window.upgrade() {
            engine
                .site_data_manager()
                .clear_site_data(&[site.as_str()], all_site_data());
            refresh_site_data(&window, &engine, &rules.borrow());
            window.set_privacy_message(
                "Cookies and web storage cleared for the selected site.".into(),
            );
        }
    });
}

#[cfg(windows)]
fn connect_passwords(preview: &Preview, tabs: &SharedTabs, profile: &std::path::Path) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    enum Action {
        Save(passwords::Credential),
        Fill,
        Delete,
    }
    let pending = Rc::new(RefCell::new(None::<(WebViewId, String, Action)>));
    let (sender, receiver) = std::sync::mpsc::channel();
    preview.set_passwords_available(true);
    let begin = preview.as_weak();
    let begin_tabs = tabs.clone();
    let begin_pending = pending.clone();
    preview.on_login_action(move |choice| {
        let Some(window) = begin.upgrade() else {
            return;
        };
        if begin_pending.borrow().is_some() {
            return;
        }
        let view = begin_tabs.borrow().active();
        let Some((view, url)) = view
            .and_then(|view| view.url().map(|url| (view, url)))
            .filter(|(_, url)| url.scheme() == "https")
        else {
            window.set_login_message("Open the HTTPS login page first.".into());
            return;
        };
        let Some(hwnd) = window
            .window()
            .with_winit_window(|native| {
                let RawWindowHandle::Win32(handle) = native.window_handle().ok()?.as_raw() else {
                    return None;
                };
                Some(handle.hwnd.get())
            })
            .flatten()
        else {
            window.set_login_message("Windows verification is unavailable.".into());
            return;
        };
        let action = match choice {
            0 => {
                let password = window.get_login_secret().to_string();
                window.set_login_secret("".into());
                match passwords::Credential::new(window.get_login_name().to_string(), password) {
                    Ok(credential) => Action::Save(credential),
                    Err(error) => {
                        window.set_login_message(error.to_string().into());
                        return;
                    }
                }
            }
            1 => Action::Fill,
            2 => Action::Delete,
            _ => return,
        };
        *begin_pending.borrow_mut() = Some((view.id(), url.origin().ascii_serialization(), action));
        window.set_login_checking(true);
        window.set_login_message("Waiting for Windows confirmation…".into());
        let reply = window.as_weak();
        let worker_sender = sender.clone();
        let worker = std::thread::Builder::new()
            .name("route-windows-verification".into())
            .spawn(move || {
                let result = passwords::verify(hwnd);
                if worker_sender.send(result).is_ok() {
                    let _ =
                        reply.upgrade_in_event_loop(|window| window.invoke_finish_login_action());
                }
            });
        if worker.is_err() {
            begin_pending.borrow_mut().take();
            window.set_login_checking(false);
            window.set_login_message("Could not start Windows verification.".into());
        }
    });
    let directory = profile.to_owned();
    let finish_tabs = tabs.clone();
    let finish = preview.as_weak();
    preview.on_finish_login_action(move || {
        let Some(window) = finish.upgrade() else {
            return;
        };
        window.set_login_checking(false);
        let Some((id, origin, action)) = pending.borrow_mut().take() else {
            return;
        };
        let Ok(Some(verification)) = receiver.try_recv() else {
            window.set_login_message("Windows did not verify your identity.".into());
            return;
        };
        let view = finish_tabs.borrow().active().filter(|view| {
            view.id() == id
                && view
                    .url()
                    .is_some_and(|url| url.origin().ascii_serialization() == origin)
        });
        let Some(view) = view else {
            window
                .set_login_message("The active site changed. Try again on the login page.".into());
            return;
        };
        let result = match action {
            Action::Save(credential) => credential
                .save(&directory, &origin, &verification)
                .map(|()| "Login saved in Route Vault."),
            Action::Delete => passwords::Credential::remove(&directory, &origin, &verification)
                .map(|()| "Saved login removed."),
            Action::Fill => match passwords::Credential::load(&directory, &origin, &verification) {
                Ok(credential) => {
                    let reply = window.as_weak();
                    view.evaluate_javascript(credential.fill_script(&origin), move |result| {
                        if let Some(window) = reply.upgrade() {
                            let message =
                                if matches!(result, Ok(embedder_traits::JSValue::Boolean(true))) {
                                    "Login filled. Review the form before submitting."
                                } else {
                                    "Focus an empty login password field on this HTTPS page."
                                };
                            window.set_login_message(message.into());
                        }
                    });
                    return;
                }
                Err(error) => Err(error),
            },
        };
        window.set_login_message(match result {
            Ok(message) => message.into(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                "No saved login for this site.".into()
            }
            Err(error) => error.to_string().into(),
        });
    });
}

fn connect_contact_autofill(preview: &Preview, tabs: &SharedTabs, profile: &std::path::Path) {
    preview.set_contact_autofill_available(true);
    let save_path = profile.to_owned();
    let save_window = preview.as_weak();
    preview.on_save_contact(move || {
        let Some(window) = save_window.upgrade() else {
            return;
        };
        let contact = autofill::Contact {
            name: window.get_contact_name().trim().into(),
            email: window.get_contact_email().trim().into(),
            telephone: window.get_contact_telephone().trim().into(),
            street: window.get_contact_street().trim().into(),
            city: window.get_contact_city().trim().into(),
            postal_code: window.get_contact_postal_code().trim().into(),
        };
        match contact.save(&save_path) {
            Ok(()) => {
                window.invoke_reset_contact_editor();
                window.set_contact_message("Contact saved in Route Vault.".into());
            }
            Err(error) => window.set_contact_message(error.to_string().into()),
        }
    });
    let clear_path = profile.to_owned();
    let clear_window = preview.as_weak();
    preview.on_clear_contact(move || {
        if let Some(window) = clear_window.upgrade() {
            let message = match autofill::Contact::clear(&clear_path) {
                Ok(()) => "Saved contact deleted.".into(),
                Err(error) => error.to_string(),
            };
            window.invoke_reset_contact_editor();
            window.set_contact_message(message.into());
        }
    });
    let fill_path = profile.to_owned();
    let fill_tabs = tabs.clone();
    let fill_window = preview.as_weak();
    preview.on_fill_contact(move || {
        let Some(window) = fill_window.upgrade() else {
            return;
        };
        let Some(view) = fill_tabs.borrow().active() else {
            return;
        };
        let Some(url) = view.url().filter(|url| url.scheme() == "https") else {
            window.set_contact_message("Open an HTTPS page first.".into());
            return;
        };
        let contact = match autofill::Contact::load(&fill_path) {
            Ok(contact) => contact,
            Err(error) => {
                window.set_contact_message(if error.kind() == io::ErrorKind::NotFound {
                    "Save contact information first.".into()
                } else {
                    error.to_string().into()
                });
                return;
            }
        };
        let reply = window.as_weak();
        view.evaluate_javascript(
            contact.script(&url.origin().ascii_serialization()),
            move |result| {
                if let Some(window) = reply.upgrade() {
                    let message = if matches!(result, Ok(embedder_traits::JSValue::Boolean(true))) {
                        "Contact filled. Review the page before submitting."
                    } else {
                        "Focus an empty contact field in an HTTPS form on this site."
                    };
                    window.set_contact_message(message.into());
                }
            },
        );
    });
}

fn connect_page_keyboard(preview: &Preview, tabs: &SharedTabs, ready: &Rc<FrameReady>) {
    let ime_ready = ready.clone();
    let ime_window = preview.as_weak();
    let ime_tabs = tabs.clone();
    let mut last_ime_view = None;
    let mut composition = ime::Composition::default();
    preview.window().on_winit_window_event(move |_, event| {
        if matches!(event, winit::event::WindowEvent::ScaleFactorChanged { .. }) {
            if let Some(window) = ime_window.upgrade() {
                window.invoke_request_pump();
            }
        }
        if let winit::event::WindowEvent::ThemeChanged(theme) = event {
            if let Some(window) = ime_window.upgrade() {
                window.set_system_dark(*theme == winit::window::Theme::Dark);
            }
        }
        let winit::event::WindowEvent::Ime(event) = event else {
            return WinitEventResult::Propagate;
        };
        let Some(window) = ime_window.upgrade() else {
            return WinitEventResult::Propagate;
        };
        let view = ime_tabs.borrow().active();
        let Some(view) = view.filter(|view| {
            window.get_page_focused() && ime_ready.ime_controls.borrow().contains_key(&view.id())
        }) else {
            last_ime_view = None;
            return WinitEventResult::Propagate;
        };
        if last_ime_view != Some(view.id()) {
            composition = ime::Composition::default();
            last_ime_view = Some(view.id());
        }
        composition.send(&view, event);
        WinitEventResult::PreventDefault
    });
    let focus_ready = ready.clone();
    let focus_window = preview.as_weak();
    let focus_tabs = tabs.clone();
    preview.on_page_focus(move |focused| {
        if let Some(view) = focus_tabs.borrow().active() {
            view.set_focused(focused);
            if let Some(window) = focus_window.upgrade() {
                focus_ready.update_ime(&window);
            }
        }
    });
    let keyboard_tabs = tabs.clone();
    preview.on_page_key(move |event, pressed| {
        let Some(keyboard_view) = keyboard_tabs.borrow().active() else {
            return;
        };
        let Some(key) = servo_key(event.text.as_str()) else {
            return;
        };
        let mut modifiers = Modifiers::empty();
        modifiers.set(Modifiers::CONTROL, event.modifiers.control);
        modifiers.set(Modifiers::SHIFT, event.modifiers.shift);
        modifiers.set(Modifiers::ALT, event.modifiers.alt);
        modifiers.set(Modifiers::META, event.modifiers.meta);
        let state = if pressed {
            KeyState::Down
        } else {
            KeyState::Up
        };
        keyboard_view.notify_input_event(InputEvent::Keyboard(KeyboardEvent::new_without_event(
            state,
            key,
            Code::Unidentified,
            Location::Standard,
            modifiers,
            event.repeat,
            false,
        )));
    });
}

fn smoke_click(preview: &Preview, position: slint::LogicalPosition) {
    use slint::platform::{PointerEventButton, WindowEvent};
    preview
        .window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    preview
        .window()
        .dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
    preview
        .window()
        .dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
}

fn smoke_key(preview: &Preview, text: slint::SharedString) {
    use slint::platform::WindowEvent;
    preview
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    preview
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text });
}

fn smoke_chord(preview: &Preview, modifier: slint::platform::Key, text: slint::SharedString) {
    use slint::platform::WindowEvent;
    let modifier: slint::SharedString = modifier.into();
    preview.window().dispatch_event(WindowEvent::KeyPressed {
        text: modifier.clone(),
    });
    smoke_key(preview, text);
    preview
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text: modifier });
}

const POINTER_PAGE: &str = r#"<!doctype html>
<style>
body { margin: 0 }
button { display: block; width: 100%; height: 100vh; background: green; border: 0 }
section { height: 200vh; background: orange }
</style>
<button onclick="this.style.background = 'purple'">Pointer test</button><section></section>"#;

fn page_point(size: PhysicalSize<u32>, x: f32, y: f32) -> DevicePoint {
    DevicePoint::new(x * size.width as f32, y * size.height as f32)
}

fn connect_page_pointer(preview: &Preview, tabs: &SharedTabs) {
    let move_tabs = tabs.clone();
    preview.on_page_move(move |x, y| {
        let Some(move_view) = move_tabs.borrow().active() else {
            return;
        };
        move_view.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(
            page_point(move_view.rendering_context().size(), x, y).into(),
        )));
    });
    let button_tabs = tabs.clone();
    preview.on_page_button(move |x, y, down| {
        let Some(button_view) = button_tabs.borrow().active() else {
            return;
        };
        let action = if down {
            MouseButtonAction::Down
        } else {
            MouseButtonAction::Up
        };
        button_view.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
            action,
            MouseButton::Primary,
            page_point(button_view.rendering_context().size(), x, y).into(),
        )));
    });
    let leave_tabs = tabs.clone();
    preview.on_page_leave(move || {
        let Some(leave_view) = leave_tabs.borrow().active() else {
            return;
        };
        leave_view.notify_input_event(InputEvent::MouseLeftViewport(MouseLeftViewportEvent {
            focus_moving_to_another_iframe: false,
        }));
    });
    let wheel_tabs = tabs.clone();
    preview.on_page_wheel(move |x, y, dx, dy| {
        let Some(wheel_view) = wheel_tabs.borrow().active() else {
            return;
        };
        let size = wheel_view.rendering_context().size();
        wheel_view.notify_input_event(InputEvent::Wheel(WheelEvent::new(
            WheelDelta {
                x: f64::from(dx) * f64::from(size.width),
                y: f64::from(dy) * f64::from(size.height),
                z: 0.0,
                mode: WheelMode::DeltaPixel,
            },
            page_point(size, x, y).into(),
        )));
    });
}

const SECOND_TAB_ADDRESS: &str = "https://other.invalid/smoke";
const SMOKE_ADDRESS: &str = "https://route.invalid/smoke";
const START_PAGE: &str = "data:text/html,<body%20style='background:navy;color:white'><h1>Servo%20rendered%20this%20page</h1></body>";

fn main() {
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    #[cfg(target_os = "linux")]
    match first.as_deref().and_then(std::ffi::OsStr::to_str) {
        Some("--sandboxed-content") => {
            eprintln!("ROUTE Browser: {}", content_sandbox::launch_parent(args));
            std::process::exit(1);
        }
        Some("--sandboxed-servo-child") if args.next().is_none() => {
            content_sandbox::run_child();
            return;
        }
        _ => {}
    }
    if first.as_deref() == Some(std::ffi::OsStr::new("--content-process")) {
        let (Some(token), None) = (
            args.next().and_then(|token| token.into_string().ok()),
            args.next(),
        ) else {
            std::process::exit(2);
        };
        #[cfg(target_os = "linux")]
        if content_sandbox::enabled() {
            eprintln!("ROUTE Browser: {}", content_sandbox::launch_child(&token));
            std::process::exit(1);
        }
        servo::run_content_process(token);
        return;
    }
    if let Err(error) = run() {
        eprintln!("ROUTE Browser: {error}");
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let directory = std::path::PathBuf::from(local).join("ROUTE Browser");
            let _ = std::fs::create_dir_all(&directory);
            let _ = std::fs::write(directory.join("last-error.txt"), error.to_string());
        }
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some("--install-wfp-proxy") {
        let mut args = std::env::args().skip(2);
        let url = args
            .next()
            .and_then(|value| web_address(&value))
            .filter(|url| {
                url.scheme() == "http"
                    && url.path() == "/"
                    && url.query().is_none()
                    && url.fragment().is_none()
                    && url.port() != Some(0)
            })
            .ok_or_else(|| {
                io::Error::other("--install-wfp-proxy requires an HTTP IPv4 proxy URL")
            })?;
        if args.next().is_some() {
            return Err(io::Error::other("Unexpected WFP installation argument").into());
        }
        windows_proxy::install(&url)?;
        windows_proxy::verify(&url)?;
        return Ok(());
    }

    let startup = Instant::now();
    let performance_path = std::env::var_os("ROUTE_PERF_LOG").map(std::path::PathBuf::from);
    let performance = performance_path
        .as_ref()
        .map(|_| Rc::new(RefCell::new(performance::Report::default())));
    let pump_performance = performance.clone();
    let mut args = std::env::args().skip(1);
    let first = args.next();
    let multiprocess = first.as_deref() == Some("--multiprocess");
    let argument = if multiprocess { args.next() } else { first };
    let mut opts = servo::Opts::default();
    opts.multiprocess = multiprocess;
    let mut prefs = servo::Preferences::default();
    let mut network_smoke = None;
    let profile_name = match argument.as_deref() {
        None => Some("default".into()),
        Some("--profile") => Some(
            args.next()
                .ok_or_else(|| io::Error::other("--profile requires a name"))?,
        ),
        Some("--smoke-network" | "--smoke-network-failure") => {
            let address = args
                .next()
                .ok_or_else(|| io::Error::other("Network smoke requires a loopback URL"))?;
            network_smoke = Some(network_smoke::NetworkSmoke::startup(
                &address,
                argument.as_deref() == Some("--smoke-network-failure"),
                &mut opts,
                &mut prefs,
            )?);
            std::env::var("ROUTE_SMOKE_PROFILE").ok()
        }
        _ => None,
    };
    let benchmark_page = if argument.as_deref() == Some("--benchmark-page") {
        let input = args
            .next()
            .ok_or_else(|| io::Error::other("--benchmark-page requires an HTTP(S) URL"))?;
        Some(web_address(&input).ok_or_else(|| io::Error::other("Invalid benchmark URL"))?)
    } else {
        None
    };
    let page_benchmark = benchmark_page.is_some();
    if args.next().is_some() {
        return Err(io::Error::other("Unexpected extra argument").into());
    }
    let permission_smoke =
        network_smoke.is_some() && std::env::var("ROUTE_SMOKE_PERMISSION").as_deref() == Ok("1");
    if permission_smoke {
        prefs.dom_geolocation_enabled = true;
        prefs.dom_geolocation_test_position_enabled = true;
        prefs.dom_permissions_enabled = true;
    }
    let private_window = argument.as_deref() == Some("--private")
        || network_smoke.is_some() && std::env::var("ROUTE_SMOKE_PRIVATE").as_deref() == Ok("1");
    if private_window && profile_name.is_some() {
        return Err(io::Error::other("A private window cannot use a persistent profile").into());
    }
    opts.temporary_storage = private_window || page_benchmark;
    let profile = profile_name
        .as_deref()
        .map(profile::Profile::open)
        .transpose()?;
    #[cfg(windows)]
    if profile.is_none() {
        os_proxy::reject_unmarked_protected_image()?;
    }
    let clear_cookies_on_exit = Rc::new(Cell::new(
        profile
            .as_ref()
            .map(profile::Profile::clear_cookies_on_exit)
            .transpose()?
            .unwrap_or(false),
    ));
    if let Some(profile) = &profile {
        if clear_cookies_on_exit.get() {
            profile.remove_persisted_cookies()?;
        }
        opts.config_dir = Some(profile.directory().to_owned());
        let proxy = profile.http_proxy()?;
        let proxy = os_proxy::effective_proxy(profile.directory(), proxy)?;
        if let Some(proxy) = proxy {
            net::route_policy::set_require_proxy_connector(true);
            prefs.network_http_no_proxy.clear();
            prefs.network_http_proxy_uri = proxy.to_string();
            prefs.network_https_proxy_uri = proxy.to_string();
        }
    }
    let pointer_smoke = argument.as_deref() == Some("--smoke-pointer");
    let keyboard_smoke = argument.as_deref() == Some("--smoke-keyboard");
    let resize_smoke = argument.as_deref() == Some("--smoke-resize");
    let tabs_smoke = argument.as_deref() == Some("--smoke-tabs");
    let navigation_smoke = pointer_smoke
        || keyboard_smoke
        || resize_smoke
        || tabs_smoke
        || argument.as_deref() == Some("--smoke-navigation");
    let smoke = match argument.as_deref() {
        Some(
            "--smoke"
            | "--smoke-navigation"
            | "--smoke-pointer"
            | "--smoke-keyboard"
            | "--smoke-resize"
            | "--smoke-tabs"
            | "--smoke-network"
            | "--smoke-network-failure",
        ) => true,
        None | Some("--profile" | "--private" | "--benchmark-page") => false,
        Some(_) => return Err(io::Error::other("Unrecognized argument").into()),
    };
    let appearance_smoke = network_smoke
        .as_ref()
        .and_then(|_| std::env::var("ROUTE_SMOKE_APPEARANCE").ok());
    let received_frame = Rc::new(Cell::new(None));
    let frame_seen = received_frame.clone();
    let deadline = Instant::now() + Duration::from_secs(30);
    let preview = Preview::new()?;
    let shell_ready = startup.elapsed();
    preview.set_private_window(private_window);
    if !prefs.network_http_proxy_uri.is_empty() || !prefs.network_https_proxy_uri.is_empty() {
        preview.set_connection_mode("HTTP(S) proxy configured".into());
    }
    let profile_directory = profile
        .as_ref()
        .map(|profile| profile.directory().to_owned());
    let appearance_path = profile_directory
        .as_ref()
        .map(|directory| directory.join("appearance"));
    if let Some(saved) = appearance_path
        .as_ref()
        .and_then(|path| std::fs::read_to_string(path).ok())
    {
        preview.set_appearance(match saved.as_str() {
            "light" => 1,
            "dark" => 2,
            _ => 0,
        });
    }
    let appearance_window = preview.as_weak();
    preview.on_choose_appearance(move |choice| {
        if let Some(window) = appearance_window.upgrade() {
            let saved = match choice {
                1 => "light",
                2 => "dark",
                _ => "system",
            };
            window.set_appearance(choice);
            if let Some(path) = &appearance_path {
                if let Err(error) = std::fs::write(path, saved) {
                    eprintln!("Could not save appearance: {error}");
                }
            }
        }
    });
    let saved_session = profile_directory
        .as_deref()
        .map(session::Session::load)
        .transpose();
    let saved_session = match saved_session {
        Ok(saved) => saved.flatten(),
        Err(error) => {
            preview.set_privacy_message(format!("Saved tabs could not be read: {error}").into());
            None
        }
    };
    let restore_tabs = Rc::new(Cell::new(saved_session.is_some()));
    preview.set_current_profile(
        profile_name
            .as_deref()
            .unwrap_or("Temporary profile")
            .into(),
    );
    preview.set_persistent_profile(profile_directory.is_some());
    preview.set_restore_tabs(restore_tabs.get());
    let event_driven_smoke =
        smoke && std::env::var("ROUTE_SMOKE_EVENT_DRIVEN").as_deref() == Ok("1");
    let wake = ServoWake {
        window: preview.as_weak(),
        queued: Arc::new(AtomicBool::new(false)),
    };
    let ui_wake = wake.clone();
    preview.on_request_pump(move || ui_wake.wake());
    let tabs = SharedTabs::default();
    #[cfg(windows)]
    if profile_directory.is_some() {
        cookies_vault::install()?;
    }
    let capture_epoch = Arc::new(AtomicUsize::new(0));
    let capture_enabled = capture_epoch.clone();
    let fetch_epoch = capture_epoch.clone();
    let (fetch_sender, completed_fetches) = std::sync::mpsc::sync_channel(256);
    let fetch_wake = wake.clone();
    assert!(
        net::route_observer::install(
            move || capture_enabled.load(Ordering::Acquire) % 2 == 1,
            move |fetch| {
                let epoch = fetch_epoch.load(Ordering::Acquire);
                if epoch % 2 == 1 && fetch_sender.try_send((epoch, fetch)).is_ok() {
                    fetch_wake.wake();
                }
            },
        ),
        "fetch observer must be installed before starting Servo"
    );
    let restrict_network_cookies = profile_directory
        .as_ref()
        .map(|directory| directory.join("restrict-network-cookies").try_exists())
        .transpose()?
        .unwrap_or(false);
    net::route_policy::set_restrict_network_cookies(restrict_network_cookies);
    preview.set_restrict_network_cookies(restrict_network_cookies);
    let engine_start = Instant::now();
    let servo = ServoBuilder::default()
        .opts(opts)
        .preferences(prefs)
        .event_loop_waker(Box::new(wake.clone()))
        .build();
    let engine_ready = engine_start.elapsed();
    let adblock = match adblocker::AdBlocker::load(profile_directory.as_deref()) {
        Ok(adblock) => adblock,
        Err(error) => {
            preview.set_privacy_message(
                format!("Additional filters could not be loaded: {error}").into(),
            );
            adblocker::AdBlocker::with_rules(String::new())
        }
    };
    let retention = Rc::new(RefCell::new(
        profile_directory
            .as_deref()
            .map(retention::Retention::load)
            .transpose()?
            .unwrap_or_default(),
    ));
    purge_retained_sites(&servo, &retention.borrow());
    let ready = Rc::new(FrameReady {
        adblock,
        active: Cell::new(None),
        tabs: Rc::downgrade(&tabs),
        journal: RefCell::default(),
        journal_dirty: Cell::new(false),
        permissions: RefCell::default(),
        ime_controls: RefCell::default(),
        tabs_smoke,
        dirty: Cell::new(false),
        navigation_smoke: navigation_smoke || network_smoke.is_some(),
        smoke_reload: Cell::new(0),
        smoke_saw_loading: Cell::new(false),
        pointer_smoke,
        keyboard_smoke,
        resize_smoke,
        preview: preview.as_weak(),
    });
    let session = saved_session.unwrap_or_default();
    let mut initial_tabs = session.tabs;
    if let Some(url) = benchmark_page {
        initial_tabs = vec![Some(url)];
    }
    if initial_tabs.is_empty() {
        initial_tabs.push(None);
    }
    let views = initial_tabs
        .into_iter()
        .map(|url| build_tab(&servo, ready.clone(), url))
        .collect::<Result<Vec<_>, _>>()?;
    *tabs.borrow_mut() = Tabs {
        active: session.active.min(views.len() - 1),
        views,
        internal: HashMap::new(),
    };
    show_active(&preview, &tabs, &ready, None);
    connect_page_pointer(&preview, &tabs);
    connect_page_keyboard(&preview, &tabs, &ready);

    let privacy_window = preview.as_weak();
    let restore_setting = restore_tabs.clone();
    let restore_directory = profile_directory.clone();
    preview.on_set_restore_tabs(move |enabled| {
        let (Some(window), Some(directory)) =
            (privacy_window.upgrade(), restore_directory.as_deref())
        else {
            return;
        };
        if !enabled {
            if let Err(error) = session::Session::clear(directory) {
                window.set_restore_tabs(restore_setting.get());
                window.set_privacy_message(
                    format!("Saved tabs could not be cleared: {error}").into(),
                );
                return;
            }
        }
        restore_setting.set(enabled);
        window.set_restore_tabs(enabled);
        window.set_privacy_message("".into());
    });

    let open_profile_window = preview.as_weak();
    preview.on_open_profile(move |name| {
        let Some(window) = open_profile_window.upgrade() else {
            return;
        };
        let name = name.trim();
        if !profile::valid_name(name) {
            window.set_privacy_message("Use 1–32 lowercase letters, digits or hyphens.".into());
            return;
        }
        if window.get_current_profile() == name {
            window.set_privacy_message("This profile is already open here.".into());
            return;
        }
        let launched = std::env::current_exe().and_then(|exe| {
            std::process::Command::new(exe)
                .arg("--profile")
                .arg(name)
                .spawn()
        });
        let message = match launched {
            Ok(_) => "Profile launch requested.".into(),
            Err(error) => format!("Could not launch profile: {error}").into(),
        };
        window.set_privacy_message(message);
    });

    let private_window = preview.as_weak();
    preview.on_open_private(move || {
        let launched = std::env::current_exe()
            .and_then(|exe| std::process::Command::new(exe).arg("--private").spawn());
        if let Some(window) = private_window.upgrade() {
            if let Err(error) = launched {
                window
                    .set_privacy_message(format!("Could not open private window: {error}").into());
            }
        }
    });

    let downloads = Rc::new(RefCell::new(downloads::Downloads::default()));
    let download_rows = Rc::new(VecModel::<SharedString>::default());
    preview.set_download_rows(ModelRc::from(download_rows.clone()));
    let download_directory = profile_directory
        .as_ref()
        .map(|directory| directory.join("downloads"));
    if let Some(directory) = &download_directory {
        downloads::clean_partial(directory);
    }
    preview.set_download_message(match &download_directory {
        Some(directory) => format!("Save to {}", directory.display()).into(),
        None => "Open a persistent profile to save files.".into(),
    });
    let smoke_download_directory = download_directory.clone();
    let download_window = preview.as_weak();
    let cancel_downloads = downloads.clone();
    preview.on_cancel_downloads(move || cancel_downloads.borrow_mut().cancel_all());
    let download_tabs = Rc::new(RefCell::new(HashMap::new()));
    let start_download_tabs = download_tabs.clone();
    let originating_tabs = tabs.clone();
    let start_downloads = downloads.clone();
    let start_rows = download_rows.clone();
    let download_wake = wake.clone();
    preview.on_start_download(move |value| {
        let (Some(window), Some(directory)) =
            (download_window.upgrade(), download_directory.as_ref())
        else {
            return;
        };
        let Some(url) = web_address(value.as_str()) else {
            window.set_download_message("Enter an HTTP(S) file address.".into());
            return;
        };
        let wake = download_wake.clone();
        match start_downloads
            .borrow_mut()
            .start(url, directory.clone(), move || wake.wake())
        {
            Ok((id, name)) => {
                if let Some(view) = originating_tabs.borrow().active() {
                    start_download_tabs.borrow_mut().insert(id, view.id());
                }
                if start_rows.row_count() == 100 {
                    start_rows.remove(0);
                }
                start_rows.push(format!("#{id} Downloading {name}").into());
                window.set_download_message("Download started.".into());
            }
            Err(error) => window.set_download_message(error.to_string().into()),
        }
    });

    preview.set_clear_cookies_on_exit(clear_cookies_on_exit.get());
    let cookie_profile = profile_directory.clone();
    let cookie_setting = clear_cookies_on_exit.clone();
    let cookie_settings_window = preview.as_weak();
    preview.on_set_clear_cookies_on_exit(move |enabled| {
        let (Some(directory), Some(window)) = (&cookie_profile, cookie_settings_window.upgrade())
        else {
            return;
        };
        match profile::set_clear_cookies_on_exit(directory, enabled) {
            Ok(()) => {
                cookie_setting.set(enabled);
                window.set_clear_cookies_on_exit(enabled);
            }
            Err(error) => {
                window
                    .set_privacy_message(format!("Could not save cookie setting: {error}").into());
                window.set_clear_cookies_on_exit(cookie_setting.get());
            }
        }
    });
    let network_cookie_profile = profile_directory.clone();
    let network_cookie_window = preview.as_weak();
    preview.on_set_restrict_network_cookies(move |enabled| {
        let (Some(directory), Some(window)) =
            (&network_cookie_profile, network_cookie_window.upgrade())
        else {
            return;
        };
        match profile::set_marker(directory, "restrict-network-cookies", enabled) {
            Ok(()) => {
                net::route_policy::set_restrict_network_cookies(enabled);
                window.set_restrict_network_cookies(enabled);
            }
            Err(error) => {
                window
                    .set_privacy_message(format!("Could not save cookie setting: {error}").into());
                window.set_restrict_network_cookies(!enabled);
            }
        }
    });
    let shutdown_cookies = servo.clone();
    if cfg!(windows) {
        if let Some(directory) = profile_directory.as_deref() {
            connect_contact_autofill(&preview, &tabs, directory);
            #[cfg(windows)]
            connect_passwords(&preview, &tabs, directory);
        }
    }
    connect_site_data(
        &preview,
        &tabs,
        &servo,
        &retention,
        profile_directory.as_deref(),
    );
    let cookies_servo = servo.clone();
    let cookies_window = preview.as_weak();
    preview.on_clear_cookies(move || {
        let Some(window) = cookies_window.upgrade() else {
            return;
        };
        window.set_clearing_cookies(true);
        window.set_privacy_message("Clearing cookies…".into());
        let done_window = cookies_window.clone();
        cookies_servo
            .site_data_manager()
            .clear_cookies(Some(Box::new(move || {
                if let Some(window) = done_window.upgrade() {
                    window.set_clearing_cookies(false);
                    window.set_privacy_message("Profile cookies cleared.".into());
                }
            })));
    });
    if network_smoke.as_ref().is_some_and(|test| test.save_session) {
        preview.invoke_set_restore_tabs(true);
    }

    let cache_servo = servo.clone();
    let cache_window = preview.as_weak();
    preview.on_clear_http_cache(move || {
        cache_servo.network_manager().clear_cache();
        if let Some(window) = cache_window.upgrade() {
            window.set_privacy_message("HTTP cache clear requested.".into());
        }
    });

    let inspector_capture = capture_epoch.clone();
    let inspector = ready.clone();
    let inspector_window = preview.as_weak();
    preview.on_refresh_inspector(move || {
        if let Some(window) = inspector_window.upgrade() {
            sync_inspector_capture(
                &inspector_capture,
                window.get_inspector_open() && !window.get_inspector_paused(),
            );
            inspector.refresh_inspector(&window);
        }
    });
    let clear_inspector = ready.clone();
    let clear_window = preview.as_weak();
    preview.on_clear_inspector(move || {
        if let Some(tab) = clear_inspector.active.get() {
            clear_inspector.journal.borrow_mut().clear(tab);
        }
        if let Some(window) = clear_window.upgrade() {
            clear_inspector.refresh_inspector(&window);
        }
    });

    let new_tab_servo = servo.clone();
    let new_tab_tabs = tabs.clone();
    let new_tab_ready = ready.clone();
    let new_tab_window = preview.as_weak();
    let add_tab_window = preview.as_weak();
    preview.on_new_tab(move || {
        if let Some(window) = add_tab_window.upgrade() {
            window.invoke_open_browser_page(0);
        }
    });
    preview.on_open_browser_page(move |page| {
        let Some(window) = new_tab_window.upgrade() else {
            return;
        };
        if !matches!(page, 0..=1) {
            return;
        }
        let existing = {
            let tabs = new_tab_tabs.borrow();
            tabs.views
                .iter()
                .position(|view| tabs.internal.get(&view.id()) == Some(&page))
        };
        if let Some(index) = existing {
            window.invoke_select_tab(index as i32);
            return;
        }
        let view = match build_tab(&new_tab_servo, new_tab_ready.clone(), None) {
            Ok(view) => view,
            Err(error) => {
                window.set_navigation_error(format!("Could not open tab: {error}").into());
                return;
            }
        };
        let previous = {
            let mut tabs = new_tab_tabs.borrow_mut();
            let previous = tabs.active();
            if page != 0 {
                tabs.internal.insert(view.id(), page);
            }
            tabs.views.push(view);
            tabs.active = tabs.views.len() - 1;
            previous
        };
        show_active(&window, &new_tab_tabs, &new_tab_ready, previous);
        if page == 0 {
            window.invoke_focus_start();
        }
    });

    favorites::connect(&preview, &tabs, profile_directory.clone())?;

    let select_tabs = tabs.clone();
    let select_ready = ready.clone();
    let select_window = preview.as_weak();
    preview.on_select_tab(move |index| {
        let Some(window) = select_window.upgrade() else {
            return;
        };
        let previous = {
            let mut tabs = select_tabs.borrow_mut();
            let index = index as usize;
            if index >= tabs.views.len() || index == tabs.active {
                return;
            }
            let previous = tabs.active();
            tabs.active = index;
            previous
        };
        show_active(&window, &select_tabs, &select_ready, previous);
    });

    let cycle_tabs = tabs.clone();
    let cycle_window = preview.as_weak();
    preview.on_cycle_tab(move |direction| {
        let selection = {
            let tabs = cycle_tabs.borrow();
            let count = tabs.views.len() as i32;
            (count > 0).then(|| (tabs.active as i32 + direction).rem_euclid(count))
        };
        if let (Some(window), Some(index)) = (cycle_window.upgrade(), selection) {
            window.invoke_select_tab(index);
        }
    });
    let numbered_tabs = tabs.clone();
    let numbered_window = preview.as_weak();
    preview.on_numbered_tab(move |number| {
        let Some(window) = numbered_window.upgrade() else {
            return;
        };
        let Ok(number) = number.parse::<i32>() else {
            return;
        };
        let count = numbered_tabs.borrow().views.len() as i32;
        let index = if number == 9 { count - 1 } else { number - 1 };
        window.invoke_select_tab(index);
    });

    let close_tabs = tabs.clone();
    let close_ready = ready.clone();
    let close_window = preview.as_weak();
    preview.on_close_tab(move || {
        let Some(window) = close_window.upgrade() else {
            return;
        };
        let removed = {
            let mut tabs = close_tabs.borrow_mut();
            if tabs.views.len() <= 1 {
                tabs.views.clear();
                let _ = slint::quit_event_loop();
                return;
            }
            let index = tabs.active;
            let removed = tabs.views.remove(index);
            tabs.internal.remove(&removed.id());
            tabs.active = index.min(tabs.views.len() - 1);
            removed
        };
        net::route_policy::update_top_level_origin(removed.id(), None);
        close_ready.journal.borrow_mut().clear(removed.id());
        close_ready.permissions.borrow_mut().remove(&removed.id());
        close_ready.ime_controls.borrow_mut().remove(&removed.id());
        show_active(&window, &close_tabs, &close_ready, Some(removed));
    });

    let search_setting = profile_directory
        .as_ref()
        .map(|directory| directory.join("route-search-engine"));
    let saved_search_engine = search_setting
        .as_ref()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|value| {
            address::SEARCH_ENGINES
                .iter()
                .position(|(name, _, _)| *name == value.trim())
        })
        .unwrap_or_default();
    preview.set_search_engine(saved_search_engine as i32);
    let search_window = preview.as_weak();
    preview.on_set_search_engine(move |index| {
        let Some(window) = search_window.upgrade() else {
            return;
        };
        let Some((name, _, _)) = address::SEARCH_ENGINES.get(index as usize) else {
            return;
        };
        if let Some(path) = &search_setting {
            if let Err(error) = vault::replace_record(path, name.as_bytes()) {
                window
                    .set_navigation_error(format!("Could not save search engine: {error}").into());
                return;
            }
        }
        window.set_search_engine(index);
        window.set_navigation_error("".into());
    });

    let navigation_tabs = tabs.clone();
    let navigation_window = preview.as_weak();
    preview.on_navigate(move |address| {
        let Some(window) = navigation_window.upgrade() else {
            return;
        };
        let Some(url) =
            address::address_or_search(address.as_str(), window.get_search_engine() as usize)
        else {
            window.set_navigation_error("Enter an HTTP(S) address or a search query.".into());
            return;
        };
        window.set_navigation_error("".into());
        let view = {
            let mut tabs = navigation_tabs.borrow_mut();
            let view = tabs.active();
            if let Some(view) = &view {
                if tabs.internal.remove(&view.id()).is_some() {
                    window.set_browser_page(0);
                    update_tab_strip(&window, &tabs);
                }
            }
            view
        };
        if let Some(view) = view {
            view.load(url);
        }
    });

    let back_tabs = tabs.clone();
    preview.on_go_back(move || {
        if let Some(view) = back_tabs.borrow().active().filter(WebView::can_go_back) {
            view.go_back(1);
        }
    });
    let forward_tabs = tabs.clone();
    preview.on_go_forward(move || {
        if let Some(view) = forward_tabs
            .borrow()
            .active()
            .filter(WebView::can_go_forward)
        {
            view.go_forward(1);
        }
    });
    let reload_tabs = tabs.clone();
    preview.on_reload(move || {
        if let Some(view) = reload_tabs.borrow().active() {
            view.reload();
        }
    });

    let smoke_close_download =
        network_smoke.is_some() && std::env::var("ROUTE_SMOKE_DOWNLOAD").as_deref() == Ok("close");
    let smoke_cancel_download =
        network_smoke.is_some() && std::env::var("ROUTE_SMOKE_DOWNLOAD").as_deref() == Ok("cancel");
    let expected_download_status = network_smoke
        .as_ref()
        .and_then(|_| std::env::var("ROUTE_SMOKE_DOWNLOAD_STATUS").ok());
    let smoke_download =
        network_smoke.is_some() && std::env::var("ROUTE_SMOKE_DOWNLOAD").as_deref() == Ok("1");
    let report_startup = smoke && std::env::var("ROUTE_BENCH_STARTUP").as_deref() == Ok("1");
    let mut first_frame_reported = false;
    let clear_site_smoke = network_smoke
        .as_ref()
        .and_then(|_| std::env::var("ROUTE_SMOKE_CLEAR_SITE").ok());
    let mut smoke_step = SmokeStep::Start;
    let mut observed_frame = None;
    let mut benchmark_first_frame: Option<Duration> = None;
    let mut benchmark_load: Option<Duration> = None;
    let benchmark_complete = Rc::new(Cell::new(false));
    let benchmark_result = benchmark_complete.clone();

    let timer = Timer::default();
    let session_tabs = tabs.clone();
    let closing_downloads = downloads.clone();
    let window = preview.as_weak();
    let pump = RefCell::new(move || {
        let Some(preview) = window.upgrade() else {
            return;
        };
        if smoke && Instant::now() >= deadline {
            eprintln!(
                "Inspector rows: {:?}",
                preview.get_request_rows().iter().collect::<Vec<_>>()
            );
            eprintln!(
                "Smoke test timed out waiting for {smoke_step:?}; last frame {observed_frame:?}"
            );
            let _ = slint::quit_event_loop();
            return;
        }

        sync_inspector_capture(
            &capture_epoch,
            preview.get_inspector_open() && !preview.get_inspector_paused(),
        );
        if (smoke_cancel_download || smoke_close_download)
            && matches!(smoke_step, SmokeStep::Download)
            && smoke_download_directory
                .as_ref()
                .and_then(|path| std::fs::read_dir(path).ok())
                .is_some_and(|files| {
                    files.flatten().any(|entry| {
                        entry.path().extension().is_some_and(|ext| ext == "part")
                            && entry.metadata().is_ok_and(|metadata| metadata.len() > 0)
                    })
                })
        {
            if smoke_close_download {
                frame_seen.set(Some(()));
                let _ = slint::quit_event_loop();
                return;
            }
            preview.invoke_cancel_downloads();
        }
        for update in downloads.borrow_mut().updates() {
            if let Some(id) = download_tabs.borrow_mut().remove(&update.id) {
                if !preview.get_inspector_paused()
                    && tabs.borrow().views.iter().any(|view| view.id() == id)
                {
                    ready.journal.borrow_mut().record_download(id, &update);
                    ready.refresh_inspector(&preview);
                }
            }
            let canceled = matches!(update.result, downloads::ResultState::Canceled);
            let id = update.id;
            let prefix = format!("#{id} ");
            let (label, saved) = match update.result {
                downloads::ResultState::Saved(path) => {
                    (format!("{prefix}Saved {}", path.display()), true)
                }
                downloads::ResultState::Canceled => (format!("{prefix}Canceled"), false),
                downloads::ResultState::Failed(error) => (format!("{prefix}{error}"), false),
            };
            if let Some(index) = download_rows
                .iter()
                .position(|row| row.as_str().starts_with(&prefix))
            {
                download_rows.set_row_data(index, label.clone().into());
            }
            preview.set_download_message(label.into());
            if matches!(smoke_step, SmokeStep::Download) {
                if let Some(status) = &expected_download_status {
                    preview.set_inspector_open(true);
                    ready.refresh_inspector(&preview);
                    let record = format!(" · Download · HTTP {status} · ");
                    let row = preview
                        .get_request_rows()
                        .row_data(0)
                        .expect("download inspector row");
                    let elapsed = row
                        .as_str()
                        .split_once(&record)
                        .and_then(|(_, rest)| rest.split_once(" ms · "))
                        .and_then(|(elapsed, _)| elapsed.parse::<u128>().ok());
                    assert!(
                        elapsed.is_some(),
                        "download inspector did not record status and elapsed time"
                    );
                    assert!(
                        !row.contains("private="),
                        "download query appeared in inspector"
                    );
                }
                let expected = if smoke_cancel_download {
                    canceled
                } else {
                    saved
                        != network_smoke
                            .as_ref()
                            .is_some_and(|test| test.expect_failure)
                };
                if expected {
                    frame_seen.set(Some(()));
                }
                let _ = slint::quit_event_loop();
                return;
            }
        }
        let Some(webview) = tabs.borrow().active() else {
            return;
        };
        let context = webview.rendering_context();
        let viewport = viewport(
            preview.get_page_width(),
            preview.get_page_height(),
            preview.window().scale_factor(),
        );
        if let Some((size, scale)) = viewport {
            let mut hidpi = webview.hidpi_scale_factor();
            if hidpi.0 != scale {
                hidpi.0 = scale;
                webview.set_hidpi_scale_factor(hidpi);
            }
            if context.size() != size {
                webview.resize(size);
            }
        }

        let started = pump_performance.as_ref().map(|_| Instant::now());
        servo.spin_event_loop();
        if let (Some(report), Some(started)) = (&pump_performance, started) {
            report.borrow_mut().engine.observe(started.elapsed());
        }
        let current_epoch = capture_epoch.load(Ordering::Relaxed);
        for (epoch, fetch) in completed_fetches.try_iter().take(256) {
            if epoch == current_epoch
                && preview.get_inspector_open()
                && !preview.get_inspector_paused()
                && ready.active.get() == Some(fetch.tab)
            {
                ready.journal.borrow_mut().record_fetch(fetch);
                ready.journal_dirty.set(true);
                if smoke {
                    ready.dirty.set(true);
                }
            }
        }
        if ready.journal_dirty.get() {
            ready.refresh_inspector(&preview);
        }
        if page_benchmark && webview.load_status() == LoadStatus::Complete {
            benchmark_load.get_or_insert_with(|| startup.elapsed());
        }
        if page_benchmark {
            let elapsed = startup.elapsed();
            let complete = benchmark_first_frame.is_some()
                && benchmark_load.is_some_and(|load| elapsed >= load + Duration::from_secs(3));
            if complete || Instant::now() >= deadline {
                eprintln!(
                    "ROUTE_PAGE_BENCH shell_ms={} engine_ms={} first_frame_ms={} load_complete_ms={} completed={}",
                    shell_ready.as_millis(),
                    engine_ready.as_millis(),
                    benchmark_first_frame.map_or(-1, |time| time.as_millis() as i128),
                    benchmark_load.map_or(-1, |time| time.as_millis() as i128),
                    u8::from(complete),
                );
                benchmark_complete.set(complete);
                let _ = slint::quit_event_loop();
                return;
            }
        }
        let Some((size, _)) = viewport else { return };
        if matches!(smoke_step, SmokeStep::ClearCookies) && !preview.get_clearing_cookies() {
            let test = network_smoke.as_ref().expect("cookie clearing test");
            ready.smoke_saw_loading.set(false);
            preview.set_inspector_open(true);
            preview.invoke_navigate(test.input.as_str().into());
            smoke_step = SmokeStep::Network;
        }
        if !ready.dirty.replace(false) {
            return;
        }
        // The native chrome paints these pages. Let Servo process events above,
        // but skip painting its hidden placeholder document.
        if !smoke && (preview.get_new_tab_page() || preview.get_browser_page() != 0) {
            return;
        }
        let started = pump_performance.as_ref().map(|_| Instant::now());
        webview.paint();
        if let (Some(report), Some(started)) = (&pump_performance, started) {
            report.borrow_mut().paint.observe(started.elapsed());
        }
        let bounds = DeviceIntRect::new(
            DeviceIntPoint::origin(),
            DeviceIntPoint::new(size.width as i32, size.height as i32),
        );
        let started = pump_performance.as_ref().map(|_| Instant::now());
        let frame = context.read_to_image(bounds);
        if let (Some(report), Some(started)) = (&pump_performance, started) {
            report.borrow_mut().readback.observe(started.elapsed());
        }
        if let Some(frame) = frame {
            if page_benchmark {
                benchmark_first_frame.get_or_insert_with(|| startup.elapsed());
            }
            if report_startup && !first_frame_reported {
                first_frame_reported = true;
                eprintln!(
                    "ROUTE_STARTUP shell_ms={} engine_ms={} first_frame_ms={}",
                    shell_ready.as_millis(),
                    engine_ready.as_millis(),
                    startup.elapsed().as_millis()
                );
            }
            let started = pump_performance.as_ref().map(|_| Instant::now());
            let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                frame.as_raw(),
                frame.width(),
                frame.height(),
            );
            if let (Some(report), Some(started)) = (&pump_performance, started) {
                report.borrow_mut().copy.observe(started.elapsed());
            }
            if !smoke {
                preview.set_frame(Image::from_rgba8(buffer));
                return;
            }
            let pixel = frame
                .get_pixel_checked(
                    size.width.saturating_sub(12),
                    size.height.saturating_sub(12),
                )
                .map(|p| p.0);
            preview.set_frame(Image::from_rgba8(buffer));

            let back = preview.get_can_go_back();
            let forward = preview.get_can_go_forward();
            let address = preview.get_address();
            let start_page =
                pixel == Some([0, 0, 128, 255]) && address.is_empty() && preview.get_new_tab_page();
            observed_frame = Some((pixel, preview.get_page_width(), preview.get_page_height()));
            let destination = pixel == Some([0, 128, 0, 255]) && address == SMOKE_ADDRESS;
            smoke_step = match smoke_step {
                SmokeStep::Start
                    if start_page
                        && (smoke_download || smoke_cancel_download || smoke_close_download) =>
                {
                    let test = network_smoke.as_ref().expect("download test");
                    preview.invoke_start_download(test.input.as_str().into());
                    SmokeStep::Download
                }
                SmokeStep::Start
                    if network_smoke
                        .as_ref()
                        .is_some_and(|test| test.restore_session)
                        && pixel == Some([0, 128, 0, 255])
                        && !preview.get_loading() =>
                {
                    let test = network_smoke.as_ref().expect("restore test");
                    if address == test.url.as_str() {
                        SmokeStep::Complete
                    } else {
                        return;
                    }
                }
                SmokeStep::Start
                    if start_page
                        && network_smoke
                            .as_ref()
                            .is_some_and(|test| test.clear_cookies) =>
                {
                    preview.invoke_clear_cookies();
                    SmokeStep::ClearCookies
                }
                SmokeStep::Start
                    if start_page
                        && network_smoke
                            .as_ref()
                            .is_some_and(|test| !test.restore_session) =>
                {
                    let test = network_smoke.as_ref().expect("checked network smoke");
                    ready.smoke_saw_loading.set(false);
                    preview.set_inspector_open(true);
                    preview.invoke_navigate(test.input.as_str().into());
                    SmokeStep::Network
                }
                SmokeStep::Network if ready.smoke_saw_loading.get() && !preview.get_loading() => {
                    let test = network_smoke.as_ref().expect("network smoke step");
                    let redirect_fixture = test.url.path() == "/inspector-redirect";
                    let expected_address = if redirect_fixture {
                        test.url
                            .join("/inspector?private=token")
                            .expect("test redirect target")
                    } else {
                        test.url.clone()
                    };
                    if address != expected_address.as_str() {
                        return;
                    }
                    let record =
                        format!("GET  {}  · Page", test.url.origin().ascii_serialization());
                    if !preview.get_request_rows().iter().any(|row| {
                        let expected = if test.expect_failure {
                            "No HTTP response"
                        } else {
                            "HTTP 200"
                        };
                        row.strip_prefix(&record).is_some_and(|tail| {
                            tail.starts_with(&format!(" · {expected} · ")) && tail.ends_with(" ms")
                        })
                    }) {
                        return;
                    }
                    if redirect_fixture {
                        let origin = test.url.origin().ascii_serialization();
                        let rows = preview.get_request_rows();
                        for result in [
                            "Page · Redirect · HTTP 302",
                            "Resource · Redirect · HTTP 302",
                            "Resource · HTTP 404",
                        ] {
                            let prefix = format!("GET  {origin}  · {result} · ");
                            if !rows.iter().any(|row| {
                                row.strip_prefix(&prefix)
                                    .and_then(|tail| tail.strip_suffix(" ms"))
                                    .is_some_and(|elapsed| elapsed.parse::<u128>().is_ok())
                            }) {
                                return;
                            }
                        }
                        assert!(!rows.iter().any(|row| row.contains("private=token")));
                        for (index, count) in [(1, 1), (2, 0), (3, 2), (4, 0)] {
                            preview.set_inspector_filter(index);
                            preview.invoke_refresh_inspector();
                            assert_eq!(preview.get_request_rows().row_count(), count);
                            assert!(preview.get_inspector_has_entries());
                        }
                        preview.set_inspector_filter(3);
                        preview.set_inspector_search(" HTTP://127.0.0.1 ".into());
                        preview.invoke_refresh_inspector();
                        assert_eq!(preview.get_request_rows().row_count(), 2);
                        preview.set_inspector_search("private=token".into());
                        preview.invoke_refresh_inspector();
                        assert_eq!(preview.get_request_rows().row_count(), 0);
                        assert!(preview.get_inspector_has_entries());
                        preview.set_inspector_search("".into());
                        preview.set_inspector_filter(0);
                        preview.set_inspector_slowest_first(true);
                        preview.invoke_refresh_inspector();
                        let timings: Vec<u128> = preview
                            .get_request_rows()
                            .iter()
                            .filter_map(|row| {
                                row.rsplit_once(" · ")
                                    .and_then(|(_, tail)| tail.strip_suffix(" ms"))
                                    .and_then(|value| value.parse().ok())
                            })
                            .collect();
                        assert!(timings.len() >= 4);
                        assert!(timings.windows(2).all(|pair| pair[0] >= pair[1]));
                        preview.set_inspector_slowest_first(false);
                        preview.invoke_refresh_inspector();
                    }
                    let received_marker = pixel == Some([0, 128, 0, 255]);
                    if received_marker == test.expect_failure {
                        return;
                    }
                    if permission_smoke {
                        assert!(
                            preview
                                .get_permission_rows()
                                .iter()
                                .any(|row| row == "Location · Blocked")
                        );
                    }
                    if let Some(mode) = clear_site_smoke.as_deref() {
                        preview.invoke_refresh_site_data();
                        assert!(
                            preview
                                .get_site_data_rows()
                                .iter()
                                .any(|name| name == "127.0.0.1")
                        );
                        if mode == "exit" {
                            preview.invoke_toggle_site_retention("127.0.0.1".into());
                            assert!(
                                preview
                                    .get_site_purge_on_exit()
                                    .iter()
                                    .any(|enabled| enabled)
                            );
                        } else {
                            preview.invoke_clear_site_cookies();
                            preview.invoke_clear_site_storage();
                        }
                    }
                    SmokeStep::Complete
                }
                SmokeStep::Start if start_page && navigation_smoke => {
                    if tabs_smoke {
                        smoke_click(
                            &preview,
                            slint::LogicalPosition::new(
                                preview.get_profile_button_center_x(),
                                preview.get_profile_button_center_y(),
                            ),
                        );
                        assert!(
                            preview.get_profile_menu_open(),
                            "profile picker did not open"
                        );
                        smoke_key(&preview, slint::platform::Key::Escape.into());
                        assert!(
                            !preview.get_profile_menu_open(),
                            "Escape did not close the profile picker"
                        );
                        preview.set_inspector_open(true);
                    }
                    preview.invoke_focus_start();
                    for key in "route.invalid/smoke".chars() {
                        smoke_key(&preview, key.to_string().into());
                    }
                    smoke_key(&preview, slint::platform::Key::Return.into());
                    SmokeStep::Destination
                }
                SmokeStep::Start if start_page => SmokeStep::Complete,
                SmokeStep::Destination
                    if destination
                        && tabs_smoke
                        && back
                        && preview.get_request_rows().iter().any(|row| {
                            row.starts_with("GET  https://route.invalid  · Page · HTTP 200 · ")
                                && row.ends_with(" ms")
                        }) =>
                {
                    smoke_click(
                        &preview,
                        slint::LogicalPosition::new(
                            preview.get_new_tab_center_x(),
                            preview.get_new_tab_center_y(),
                        ),
                    );
                    SmokeStep::NewTab
                }
                SmokeStep::NewTab
                    if start_page
                        && !back
                        && preview.get_active_tab() == 1
                        && preview.get_request_rows().row_count() == 0 =>
                {
                    preview.set_inspector_paused(true);
                    preview.invoke_refresh_inspector();
                    preview.invoke_navigate(SECOND_TAB_ADDRESS.into());
                    SmokeStep::SecondTab
                }
                SmokeStep::SecondTab
                    if pixel == Some([255, 165, 0, 255])
                        && address == SECOND_TAB_ADDRESS
                        && back
                        && !preview.get_loading() =>
                {
                    assert_eq!(preview.get_request_rows().row_count(), 0);
                    preview.set_inspector_paused(false);
                    preview.invoke_refresh_inspector();
                    preview.invoke_reload();
                    SmokeStep::SecondTabRecorded
                }
                SmokeStep::SecondTabRecorded
                    if pixel == Some([255, 165, 0, 255])
                        && address == SECOND_TAB_ADDRESS
                        && preview
                            .get_request_rows()
                            .iter()
                            .any(|row| row.contains("HTTP 200")) =>
                {
                    smoke_chord(
                        &preview,
                        slint::platform::Key::Control,
                        slint::platform::Key::Tab.into(),
                    );
                    SmokeStep::FirstTab
                }
                SmokeStep::FirstTab if destination && back && preview.get_active_tab() == 0 => {
                    smoke_chord(&preview, slint::platform::Key::Control, "2".into());
                    SmokeStep::CloseTab
                }
                SmokeStep::CloseTab
                    if pixel == Some([255, 165, 0, 255]) && address == SECOND_TAB_ADDRESS =>
                {
                    smoke_chord(&preview, slint::platform::Key::Control, "w".into());
                    SmokeStep::RemainingTab
                }
                SmokeStep::RemainingTab
                    if destination
                        && back
                        && tabs.borrow().views.len() == 1
                        && preview.get_request_rows().iter().any(|row| {
                            row.starts_with("GET  https://route.invalid  · Page · HTTP 200 · ")
                                && row.ends_with(" ms")
                        }) =>
                {
                    preview.invoke_clear_inspector();
                    if preview.get_request_rows().row_count() != 0 {
                        return;
                    }
                    preview.invoke_open_browser_page(1);
                    assert_eq!(preview.get_browser_page(), 1);
                    preview.invoke_open_browser_page(1);
                    assert_eq!(preview.get_browser_page(), 1);
                    assert_eq!(tabs.borrow().views.len(), 2);
                    preview.invoke_select_tab(0);
                    assert_eq!(preview.get_browser_page(), 0);
                    SmokeStep::Complete
                }
                SmokeStep::Destination
                    if resize_smoke
                        && address == SMOKE_ADDRESS
                        && pixel == Some([0, 128, 0, 255]) =>
                {
                    preview
                        .window()
                        .set_size(slint::LogicalSize::new(900., 540.));
                    SmokeStep::Wide
                }
                SmokeStep::Wide
                    if pixel == Some([255, 165, 0, 255]) && preview.get_page_width() >= 880. =>
                {
                    smoke_click(
                        &preview,
                        slint::LogicalPosition::new(
                            preview.get_page_left() + preview.get_page_width() - 64.,
                            preview.get_page_top() + preview.get_page_height() - 44.,
                        ),
                    );
                    SmokeStep::WideClick
                }
                SmokeStep::WideClick if pixel == Some([128, 0, 128, 255]) => {
                    preview
                        .window()
                        .set_size(slint::LogicalSize::new(520., 400.));
                    SmokeStep::Narrow
                }
                SmokeStep::Narrow if destination && preview.get_page_width() < 800. => {
                    SmokeStep::Complete
                }
                SmokeStep::Destination if destination && pointer_smoke => {
                    smoke_click(&preview, slint::LogicalPosition::new(320., 180.));
                    SmokeStep::Click
                }
                SmokeStep::Destination if destination && keyboard_smoke => {
                    smoke_click(&preview, slint::LogicalPosition::new(320., 180.));
                    smoke_key(&preview, "a".into());
                    smoke_key(&preview, "\u{044f}".into());
                    SmokeStep::Type
                }
                SmokeStep::Type if pixel == Some([128, 0, 128, 255]) => {
                    smoke_key(&preview, slint::platform::Key::Backspace.into());
                    SmokeStep::Backspace
                }
                SmokeStep::Backspace if pixel == Some([255, 165, 0, 255]) => {
                    let mut composition = ime::Composition::default();
                    composition.send(
                        &webview,
                        &winit::event::Ime::Preedit("\u{65e5}".into(), None),
                    );
                    composition.send(&webview, &winit::event::Ime::Commit("\u{65e5}".into()));
                    SmokeStep::Composition
                }
                SmokeStep::Composition if pixel == Some([0, 128, 128, 255]) => {
                    use slint::platform::{Key, WindowEvent};
                    let control = Key::Control.into();
                    preview
                        .window()
                        .dispatch_event(WindowEvent::KeyPressed { text: control });
                    smoke_key(&preview, "l".into());
                    preview.window().dispatch_event(WindowEvent::KeyReleased {
                        text: Key::Control.into(),
                    });
                    smoke_key(&preview, "z".into());
                    if preview.get_address() == "z" {
                        SmokeStep::Complete
                    } else {
                        return;
                    }
                }
                SmokeStep::Click if pixel == Some([128, 0, 128, 255]) => {
                    preview.window().dispatch_event(
                        slint::platform::WindowEvent::PointerScrolled {
                            position: slint::LogicalPosition::new(320., 180.),
                            delta_x: 0.,
                            delta_y: -720.,
                        },
                    );
                    SmokeStep::Scroll
                }
                SmokeStep::Scroll if pixel == Some([255, 165, 0, 255]) => SmokeStep::Complete,
                SmokeStep::Destination if destination && back && !forward => {
                    smoke_chord(
                        &preview,
                        slint::platform::Key::Alt,
                        slint::platform::Key::LeftArrow.into(),
                    );
                    SmokeStep::Back
                }
                SmokeStep::Back if start_page && !back && forward => {
                    smoke_chord(
                        &preview,
                        slint::platform::Key::Alt,
                        slint::platform::Key::RightArrow.into(),
                    );
                    SmokeStep::Forward
                }
                SmokeStep::Forward if destination && back && !forward => {
                    ready.smoke_reload.set(1);
                    smoke_chord(&preview, slint::platform::Key::Control, "r".into());
                    SmokeStep::Reload
                }
                SmokeStep::Reload
                    if pixel == Some([255, 165, 0, 255]) && address == SMOKE_ADDRESS =>
                {
                    ready.smoke_reload.set(2);
                    ready.smoke_saw_loading.set(false);
                    smoke_key(&preview, slint::platform::Key::F5.into());
                    SmokeStep::FunctionReload
                }
                SmokeStep::FunctionReload
                    if pixel == Some([128, 0, 128, 255])
                        && address == SMOKE_ADDRESS
                        && ready.smoke_saw_loading.get()
                        && !preview.get_loading() =>
                {
                    SmokeStep::Complete
                }
                _ => return,
            };
            if matches!(smoke_step, SmokeStep::Complete) {
                frame_seen.set(Some(()));
                Timer::single_shot(Duration::from_millis(150), || {
                    let _ = slint::quit_event_loop();
                });
            }
        }
    });
    preview.on_pump(move || (pump.borrow_mut())());
    if smoke && !event_driven_smoke {
        let smoke_window = preview.as_weak();
        timer.start(TimerMode::Repeated, Duration::from_millis(16), move || {
            if let Some(window) = smoke_window.upgrade() {
                window.invoke_pump();
            }
        });
    } else if page_benchmark {
        let benchmark_window = preview.as_weak();
        timer.start(TimerMode::Repeated, Duration::from_millis(100), move || {
            if let Some(window) = benchmark_window.upgrade() {
                window.invoke_request_pump();
            }
        });
    } else if event_driven_smoke {
        let checked = received_frame.clone();
        let watch_window = preview.as_weak();
        Timer::single_shot(Duration::from_secs(30), move || {
            if checked.get().is_none() {
                if let Some(window) = watch_window.upgrade() {
                    window.invoke_pump();
                }
            }
        });
    }
    preview.show()?;
    preview.invoke_focus_start();
    if resize_smoke {
        preview
            .window()
            .set_size(slint::LogicalSize::new(640., 420.));
    }
    wake.wake();
    preview.window().with_winit_window(|window| {
        preview.set_system_dark(window.theme() == Some(winit::window::Theme::Dark));
    });
    if appearance_smoke.as_deref() == Some("restore")
        && (preview.get_appearance() != 2 || !preview.get_dark())
    {
        return Err(io::Error::other("Dark appearance did not survive restart").into());
    }
    if appearance_smoke.as_deref() == Some("save") {
        preview.invoke_choose_appearance(0);
        preview.set_system_dark(true);
        assert!(preview.get_dark());
        preview.set_system_dark(false);
        assert!(!preview.get_dark());
        preview.invoke_choose_appearance(1);
        preview.set_system_dark(true);
        assert!(!preview.get_dark());
        preview.invoke_choose_appearance(2);
        preview.set_system_dark(false);
        assert!(preview.get_dark());
    }
    let result = slint::run_event_loop();
    if let (Some(path), Some(report)) = (performance_path, performance) {
        if let Err(error) = report.borrow().write(&path) {
            eprintln!("Could not save frame timings: {error}");
        }
    }
    closing_downloads.borrow_mut().shutdown();
    purge_retained_sites(&shutdown_cookies, &retention.borrow());
    if clear_cookies_on_exit.get() {
        shutdown_cookies.site_data_manager().clear_cookies(None);
    }
    let hide = preview.hide();
    timer.stop();
    result?;
    hide?;
    if restore_tabs.get() {
        if let Some(directory) = profile_directory.as_deref() {
            let tabs = session_tabs.borrow();
            let web_tabs = tabs
                .views
                .iter()
                .filter(|view| !tabs.internal.contains_key(&view.id()));
            let active_web_tab = tabs
                .views
                .iter()
                .take(tabs.active)
                .filter(|view| !tabs.internal.contains_key(&view.id()))
                .count();
            session::Session::from_open_tabs(web_tabs.map(WebView::url).collect(), active_web_tab)
                .save(directory)?;
        }
    }
    if page_benchmark && !benchmark_result.get() {
        return Err(io::Error::other("Page benchmark did not complete before timeout").into());
    }
    if smoke && received_frame.get().is_none() {
        return Err(io::Error::other("Servo did not deliver the expected HTML frame").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::viewport;
    use dpi::PhysicalSize;

    #[test]
    fn viewport_uses_dpi_and_preserves_aspect_when_capped() {
        assert_eq!(
            viewport(640., 360., 1.5),
            Some((PhysicalSize::new(960, 540), 1.5))
        );
        assert_eq!(
            viewport(8192., 1024., 2.),
            Some((PhysicalSize::new(4096, 512), 0.5))
        );
        assert_eq!(
            viewport(4096., 4096., 2.),
            Some((PhysicalSize::new(2048, 2048), 0.5))
        );
        assert!(viewport(0., 360., 1.).is_none());
    }
}
