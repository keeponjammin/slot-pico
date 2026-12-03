//! Getting the runtime ports need over Wi-Fi, shown on an open floppy, and the labels
//! written for ports that came without one.

use super::*;

impl App {
    /// A port was played without the runtime ports need on the card: get it
    /// from the release, over Wi-Fi. Its floppy opens meanwhile, and shows a
    /// drive writing it; once the runtime is in, it closes and goes in. B
    /// closes it sooner, and the runtime keeps coming: A opens it again.
    pub(super) fn get_ports_runtime(&mut self) {
        let now = self.now();
        if self.fork.ports_fetch.is_some() {
            self.hud.toast(Toast::PortsFetching, now);
            self.open_ports_fetch();
            return;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        if !self.wifi_up() {
            eprintln!("slot: ports: no runtime and no Wi-Fi to get it with");
            self.hud.toast(Toast::PortsNeedWifi, now);
            return;
        }
        eprintln!("slot: ports: getting the runtime");
        self.fork.ports_fetch = Some(crate::ports::Fetch::start(root));
        self.fork.ports_fetch_view = slot_ui::FloppyFetchView::default();
        self.hud.toast(Toast::PortsFetching, now);
        self.open_ports_fetch();
    }

    /// Opens the selected floppy on the drive writing the runtime.
    fn open_ports_fetch(&mut self) {
        if self.core_picker.is_some() || !self.on_shelf() {
            return;
        }
        let Some(stem) = self.selected_stem().map(str::to_string) else {
            return;
        };
        let now = self.now();
        let mut picker = CorePicker::bare(now);
        if self.core_faces_ready() {
            picker.start(now);
        }
        self.core_picker = Some(picker);
        self.shelf_mut().release_hold();
        self.play_held = None;
        self.fork.ports_fetch_for = Some(stem);
    }

    /// Whether the open floppy `picker` shows is the one getting the runtime.
    pub(super) fn shows_ports_fetch(&self, picker: &CorePicker) -> bool {
        !picker.has_chips()
            && self.fork.ports_fetch_for.is_some()
            && self.fork.ports_fetch_for.as_deref() == self.selected_stem()
    }

    /// Keeps saying ports are being got ready while they are, and says how
    /// it went once it has.
    pub(super) fn poll_ports_fetch(&mut self) {
        let now = self.now();
        let Some(fetch) = &mut self.fork.ports_fetch else {
            return;
        };
        let (written, verified) = fetch.progress();
        self.fork.ports_fetch_view = slot_ui::FloppyFetchView { written, verified };
        let Some(done) = fetch.finished() else {
            if !self.hud.toast_visible(now) {
                self.hud.toast(Toast::PortsFetching, now);
            }
            return;
        };
        self.fork.ports_fetch = None;
        // The floppy that opened for it, if it is still open: it closes now.
        let open = self
            .core_picker
            .filter(|p| !p.closing() && self.shows_ports_fetch(p))
            .is_some();
        if open {
            if let Some(picker) = &mut self.core_picker {
                picker.press(Press::Back, now);
            }
        }
        // What came in may still not be enough for the port it was got for,
        // as a release with an older runtime than this slot asks for: say so,
        // rather than get it again and again.
        let enough = match (&self.root, &self.fork.ports_fetch_for) {
            (Some(root), Some(stem)) => self
                .shelf()
                .find(stem)
                .is_none_or(|(cart, _)| crate::ports::ready_for(root, &cart.rom)),
            _ => true,
        };
        let done = match done {
            Ok(_) if !enough => Err("the release's runtime is older than this slot needs".into()),
            done => done,
        };
        match done {
            Ok(_) if open => {
                self.fork.ports_fetch_view = slot_ui::FloppyFetchView {
                    written: 1.0,
                    verified: 1.0,
                };
                self.fork.play_when_closed = self.fork.ports_fetch_for.take();
            }
            Ok(_) => {
                self.fork.ports_fetch_for = None;
                self.hud.toast(Toast::PortsReady, now);
            }
            Err(e) => {
                eprintln!("slot: ports: could not get the runtime: {e}");
                self.fork.ports_fetch_for = None;
                self.hud.toast(Toast::PortsFetchFailed, now);
            }
        }
    }

    /// Puts the labels written for ports on their floppies once they are.
    pub(super) fn poll_port_labels(&mut self) {
        let Some(written) = self.fork.port_labels.as_mut().and_then(|l| l.finished()) else {
            return;
        };
        self.fork.port_labels = None;
        for (stem, label) in written {
            for (_, shelf) in self.shelves.iter_mut() {
                for i in 0..shelf.carts.len() {
                    if shelf.carts[i].platform == Platform::Ports && shelf.carts[i].stem == stem {
                        shelf.carts[i].label = Some(label.clone());
                        self.orphaned.extend(shelf.take_face(i));
                    }
                }
            }
            self.core_stale = true;
        }
    }

    /// Whether the PortMaster cart is in the slot. PortMaster finds and
    /// installs ports over the network, and looks for it only as it starts:
    /// the radio stays held while it has the device.
    pub(super) fn portmaster_seated(&self) -> bool {
        self.seated_cart()
            .is_some_and(|c| c.platform == Platform::Ports && crate::ports::is_portmaster(&c.rom))
    }
}
