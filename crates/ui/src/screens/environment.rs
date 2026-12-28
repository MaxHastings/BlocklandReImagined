//! The Admin Menu's Environment window and its colour picker, laid out after
//! v21's `EnvironmentGui` and `ColorPickerGui` and built natively (none of
//! v21's GUI files are used). Simple picks a whole look; Advanced sets each
//! value. A change is sent to the host once the rows have been still for a
//! moment (so a slider's every step is not a request), and Apply sends it
//! at once; the host checks the rank and every value, then gives it to every
//! player.
use super::*;
use crate::models::admin::{AdminAction, AdminFeature};
use crate::models::environment::{
    ChoiceKind, ColorField, EnvironmentModel, NumberField, TrackEnvironment, hsv, rgb,
};
use crate::view::EventKind;
use bri_console::Clamp;
use bri_content::atmosphere::Settings;

fn named(mut c: Control, name: &str) -> Control {
    c.name = Some(name.into());
    c
}
fn dialog(title: &str, w: i32, h: i32) -> (Control, Control) {
    let root = ctrl("GuiControl", "GuiDefaultProfile", Rect::new(0, 0, 640, 480));
    let mut win = ctrl(
        "GuiWindowCtrl",
        "BlockWindowProfile",
        Rect::new((640 - w) / 2, (480 - h) / 2, w, h),
    );
    win.text = Some(title.into());
    win.h_sizing = HSizing::Center;
    win.v_sizing = VSizing::Center;
    (root, win)
}
fn scroll(name: &str, r: Rect) -> Control {
    let mut c = named(ctrl("GuiScrollCtrl", "BlockScrollProfile", r), name);
    c.fields.insert("hScrollBar".into(), "alwaysOff".into());
    c.fields.insert("vScrollBar".into(), "dynamic".into());
    c
}
fn push_button(r: Rect, label: &str, name: &str) -> Control {
    named(
        button(
            "BlockButtonProfile",
            r,
            "base/client/ui/button1",
            label,
            name,
        ),
        name,
    )
}
fn slider(r: Rect, name: &str, (lo, hi): (f32, f32)) -> Control {
    let mut c = named(ctrl("GuiSliderCtrl", "GuiDefaultProfile", r), name);
    c.fields.insert("range".into(), format!("{lo} {hi}"));
    c.fields.insert("snap".into(), "0".into());
    c
}
fn popup(r: Rect, name: &str) -> Control {
    let mut c = named(ctrl("GuiPopUpMenuCtrl", "GuiPopUpMenuProfile", r), name);
    c.command = Some(name.into());
    c
}
fn check(r: Rect, label: &str, name: &str) -> Control {
    let mut c = named(ctrl("GuiCheckBoxCtrl", "GuiCheckBoxProfile", r), name);
    c.text = Some(label.into());
    c.command = Some(name.into());
    c
}
/// A colour row's button: the colour over a checkerboard (so a colour's
/// strength shows), the whole of it clickable.
fn color_button(r: Rect, name: &str) -> Control {
    let mut b = button("BlockButtonProfile", r, "base/client/ui/button1", "", name);
    b.name = Some(name.into());
    let inner = Rect::new(4, 4, r.w - 8, r.h - 8);
    b.children.extend(checker(inner));
    b.children.push(named(
        swatch(inner, rgba([0.0; 4])),
        &format!("{name}_Swatch"),
    ));
    b
}
/// A Sky, Ground or Water button: the picked one's picture, the whole of
/// it clickable, its name beneath (two lines at most).
fn choice_button(r: Rect, name: &str, label_width: i32) -> Vec<Control> {
    let mut b = button("BlockButtonProfile", r, "base/client/ui/button1", "", name);
    b.name = Some(name.into());
    b.children.push(named(
        ctrl(
            "GuiBitmapCtrl",
            "GuiDefaultProfile",
            Rect::new(4, 4, r.w - 8, r.h - 8),
        ),
        &format!("{name}_Icon"),
    ));
    let mut label = named(
        text(
            "GuiMLTextProfile",
            Rect::new(r.x, r.y + r.h + 2, label_width, 30),
            "",
        ),
        &format!("{name}_Name"),
    );
    label.class = "GuiMLTextCtrl".into();
    vec![b, label]
}
fn choice_name(kind: ChoiceKind) -> &'static str {
    match kind {
        ChoiceKind::Sky => "EnvSky",
        ChoiceKind::Ground => "EnvGround",
        ChoiceKind::Water => "EnvWater",
    }
}
const CHOICE_KINDS: [ChoiceKind; 3] = ChoiceKind::ALL;

/// Light and dark squares behind a colour with alpha.
fn checker(r: Rect) -> Vec<Control> {
    const CELL: i32 = 6;
    let mut out = vec![swatch(r, rgba([0.95, 0.95, 0.95, 1.0]))];
    let mut y = 0;
    while y < r.h {
        let mut x = if (y / CELL) % 2 == 0 { 0 } else { CELL };
        while x < r.w {
            out.push(swatch(
                Rect::new(r.x + x, r.y + y, CELL.min(r.w - x), CELL.min(r.h - y)),
                rgba([0.7, 0.7, 0.7, 1.0]),
            ));
            x += CELL * 2;
        }
        y += CELL;
    }
    out
}

/// The Advanced tab's rows, in v21's order.
#[derive(Clone, Copy)]
enum Row {
    DayCycle,
    Number(NumberField),
    Color(ColorField),
    VignetteMultiply,
    Track(TrackEnvironment),
}
const ROWS: [Row; 25] = [
    Row::DayCycle,
    Row::Number(NumberField::DayLength),
    Row::Number(NumberField::TimeOfDay),
    Row::Number(NumberField::SunAzimuth),
    Row::Number(NumberField::SunElevation),
    Row::Color(ColorField::DirectLight),
    Row::Color(ColorField::AmbientLight),
    Row::Color(ColorField::ShadowColor),
    Row::Color(ColorField::SunFlare),
    Row::Number(NumberField::FlareSize),
    Row::Number(NumberField::VisibleDistance),
    Row::Number(NumberField::FogDistance),
    Row::Number(NumberField::Overcast),
    Row::Color(ColorField::FogColor),
    Row::Color(ColorField::SkyColor),
    Row::Color(ColorField::Vignette),
    Row::VignetteMultiply,
    Row::Color(ColorField::GroundColor),
    Row::Number(NumberField::WaterHeight),
    Row::Color(ColorField::WaterColor),
    Row::Color(ColorField::UnderwaterColor),
    // The ambience bed volumes v21 had no row for: last, after the look.
    Row::Number(NumberField::AmbienceIndoor),
    Row::Number(NumberField::AmbienceOutdoor),
    // The tracks the host's Environment window picks over the map's own
    // beds, beside their volumes.
    Row::Track(TrackEnvironment::Indoor),
    Row::Track(TrackEnvironment::Outdoor),
];
const ROW_HEIGHT: i32 = 28;
/// The favourites slots' list (Add-On Settings keeps its favourites the
/// same way: a slot list with Load and Store).
const FAVS: &str = "EnvFavs";
const FAV_SLOTS: u8 = 10;
/// How long the rows stay still before a change goes to the host.
const LIVE_DELAY_MS: u64 = 250;
const COLOR_FIELDS: [ColorField; 10] = [
    ColorField::DirectLight,
    ColorField::AmbientLight,
    ColorField::ShadowColor,
    ColorField::SunFlare,
    ColorField::FogColor,
    ColorField::SkyColor,
    ColorField::Vignette,
    ColorField::GroundColor,
    ColorField::WaterColor,
    ColorField::UnderwaterColor,
];
fn number_name(f: NumberField, page: &str) -> String {
    format!("Env{page}_{f:?}")
}
fn color_name(f: ColorField) -> String {
    format!("Env_{f:?}")
}
fn track_name(environment: TrackEnvironment) -> String {
    format!("EnvA_{environment:?}Track")
}
fn track_label(environment: TrackEnvironment) -> &'static str {
    match environment {
        TrackEnvironment::Indoor => "Indoor Ambience Track",
        TrackEnvironment::Outdoor => "Outdoor Ambience Track",
    }
}
/// The slot a track's rows live in: Indoor first, Outdoor after.
fn track_slot(environment: TrackEnvironment) -> usize {
    match environment {
        TrackEnvironment::Indoor => 0,
        TrackEnvironment::Outdoor => 1,
    }
}

pub struct Environment {
    view: View,
    advanced: bool,
    seen: Option<u64>,
    /// The model revision the rows last changed at, and how long ago.
    last_revision: u64,
    idle_ms: u64,
    /// The revision last sent to the host: a change goes once, and a
    /// rejected one is not sent again until the rows change.
    sent_revision: u64,
    /// The track pickers' entries as last filled (the content's tracks
    /// for that environment and the pick shown), so a new list or pick
    /// refills them and the pick maps back to its entry.
    track_filled: [(Vec<String>, Option<String>); 2],
}
impl Environment {
    pub fn new(core: &mut Core) -> Self {
        core.environment.begin();
        let (mut root, mut win) = dialog("Environment", 440, 470);
        win.children.push(push_button(
            Rect::new(12, 30, 100, 24),
            "Simple",
            "EnvTabSimple",
        ));
        win.children.push(push_button(
            Rect::new(114, 30, 100, 24),
            "Advanced",
            "EnvTabAdvanced",
        ));
        // Simple: a look, and the day/night cycle.
        let mut simple = named(
            ctrl(
                "GuiControl",
                "GuiDefaultProfile",
                Rect::new(12, 60, 416, 306),
            ),
            "EnvSimplePage",
        );
        simple
            .children
            .push(text("GuiTextProfile", Rect::new(0, 0, 200, 18), "Look:"));
        let mut looks = scroll("EnvPresetScroll", Rect::new(0, 20, 200, 200));
        let mut list = named(
            ctrl(
                "GuiTextListCtrl",
                "GuiTextListProfile",
                Rect::new(0, 0, 184, 16),
            ),
            "EnvPresets",
        );
        list.fields.insert("columns".into(), "0".into());
        looks.children.push(list);
        simple.children.push(looks);
        simple.children.push(check(
            Rect::new(215, 20, 200, 20),
            "Day and night cycle",
            "EnvDayCycleSimple",
        ));
        for (i, f) in [NumberField::DayLength, NumberField::TimeOfDay]
            .into_iter()
            .enumerate()
        {
            let y = 52 + i as i32 * 50;
            simple.children.push(text(
                "GuiTextProfile",
                Rect::new(215, y, 120, 18),
                f.label(),
            ));
            simple.children.push(named(
                text("GuiTextProfile", Rect::new(335, y, 70, 18), ""),
                &format!("{}_Value", number_name(f, "S")),
            ));
            simple.children.push(slider(
                Rect::new(215, y + 20, 190, 20),
                &number_name(f, "S"),
                f.range(),
            ));
        }
        // Sky, Ground and Water: pictures to pick from, as v21's Simple
        // tab has. Ground and Water cover a flat map's plate.
        for (i, kind) in CHOICE_KINDS.into_iter().enumerate() {
            let x = 215 + i as i32 * 67;
            simple.children.push(text(
                "GuiTextProfile",
                Rect::new(x, 150, 64, 18),
                &format!("{}:", kind.label()),
            ));
            simple.children.extend(choice_button(
                Rect::new(x, 170, 60, 60),
                choice_name(kind),
                64,
            ));
        }
        let mut hint = text(
            "GuiMLTextProfile",
            Rect::new(0, 262, 416, 44),
            "Pick a look, sky, ground or water: everyone in the server sees it as \
             you change it. Advanced sets each value; Reset gives the map its own back.",
        );
        hint.class = "GuiMLTextCtrl".into();
        simple.children.push(hint);
        win.children.push(simple);
        // Advanced: every value.
        let mut advanced = scroll("EnvAdvancedPage", Rect::new(12, 60, 416, 306));
        let mut rows = named(
            ctrl(
                "GuiControl",
                "GuiDefaultProfile",
                Rect::new(0, 0, 398, ROWS.len() as i32 * ROW_HEIGHT + 4),
            ),
            "EnvRows",
        );
        for (i, row) in ROWS.iter().enumerate() {
            let y = i as i32 * ROW_HEIGHT + 4;
            let label = match row {
                Row::DayCycle => "Day Cycle",
                Row::Number(f) => f.label(),
                Row::Color(f) => f.label(),
                Row::VignetteMultiply => "Vignette Multiply",
                Row::Track(e) => track_label(*e),
            };
            rows.children
                .push(text("GuiTextProfile", Rect::new(6, y, 130, 20), label));
            match *row {
                Row::DayCycle => {
                    rows.children
                        .push(check(Rect::new(140, y, 200, 20), "", "EnvDayCycleAdvanced"))
                }
                Row::VignetteMultiply => {
                    rows.children
                        .push(check(Rect::new(140, y, 200, 20), "", "EnvVignetteMultiply"))
                }
                Row::Number(f) => {
                    rows.children.push(slider(
                        Rect::new(140, y, 180, 20),
                        &number_name(f, "A"),
                        f.range(),
                    ));
                    rows.children.push(named(
                        text("GuiTextProfile", Rect::new(326, y, 70, 20), ""),
                        &format!("{}_Value", number_name(f, "A")),
                    ));
                }
                Row::Color(f) => rows
                    .children
                    .push(color_button(Rect::new(140, y - 2, 80, 24), &color_name(f))),
                Row::Track(e) => {
                    let name = track_name(e);
                    rows.children.push(popup(Rect::new(140, y, 252, 20), &name));
                }
            }
        }
        advanced.children.push(rows);
        win.children.push(advanced);
        // Favourites: a slot to Load the rows from or Store them in.
        win.children.push(text(
            "GuiTextProfile",
            Rect::new(12, 372, 70, 20),
            "Favorites:",
        ));
        win.children.push(popup(Rect::new(84, 372, 110, 20), FAVS));
        win.children.push(push_button(
            Rect::new(198, 370, 56, 24),
            "Load",
            "EnvFavLoad",
        ));
        win.children.push(push_button(
            Rect::new(258, 370, 56, 24),
            "Store",
            "EnvFavSave",
        ));
        let mut status = named(
            text("GuiMLTextProfile", Rect::new(12, 400, 416, 20), ""),
            "EnvStatus",
        );
        status.class = "GuiMLTextCtrl".into();
        win.children.push(status);
        for (x, label, name) in [
            (12, "Reset", "EnvReset"),
            (228, "Close", "EnvClose"),
            (330, "Apply", "EnvApply"),
        ] {
            win.children
                .push(push_button(Rect::new(x, 428, 98, 28), label, name));
        }
        root.children.push(win);
        let mut view = View::new(&root);
        view.measure(&core.pack);
        if let Some(n) = view.id("EnvPresets") {
            view.state(n).items = EnvironmentModel::look_names()
                .into_iter()
                .enumerate()
                .map(|(i, name)| (name.to_string(), i as i64))
                .collect();
        }
        let revision = core.environment.revision;
        let mut screen = Self {
            view,
            advanced: false,
            seen: None,
            last_revision: revision,
            idle_ms: 0,
            sent_revision: revision,
            track_filled: [(Vec::new(), None), (Vec::new(), None)],
        };
        screen.fill_favorites(core);
        screen.refresh(core);
        screen
    }
    /// The slot list, each slot saying whether it holds a favourite; the
    /// picked slot stays picked.
    fn fill_favorites(&mut self, core: &Core) {
        if let Some(n) = self.view.id(FAVS) {
            let current = self.view.selected(n).unwrap_or(0);
            self.view.state(n).items = (0..FAV_SLOTS)
                .map(|slot| {
                    let label = if core.settings.environment_favorites.contains_key(&slot) {
                        format!("Slot {}", slot + 1)
                    } else {
                        format!("Slot {} (empty)", slot + 1)
                    };
                    (label, i64::from(slot))
                })
                .collect();
            self.view.select(n, Some(current));
        }
    }
    fn favorite_slot(&self) -> u8 {
        self.view
            .id(FAVS)
            .and_then(|n| self.view.selected(n))
            .and_then(|s| u8::try_from(s).ok())
            .filter(|s| *s < FAV_SLOTS)
            .unwrap_or(0)
    }
    /// Keep the rows in the picked slot (what they show, applied or not).
    fn save_favorite(&mut self, core: &mut Core) {
        let slot = self.favorite_slot();
        let favorite = core.environment.favorite();
        core.settings.environment_favorites.insert(slot, favorite);
        core.save_settings();
        self.fill_favorites(core);
        core.admin.status = format!("Saved in slot {}.", slot + 1);
    }
    /// Refill a track picker when the content's list or the pick
    /// changed, and point it at the pick: "Map default" for none, the
    /// track's entry for one the content does not list (another
    /// server's pick still shows itself).
    fn fill_track(&mut self, core: &Core, environment: TrackEnvironment) {
        let slot = track_slot(environment);
        let name = track_name(environment);
        let Some(n) = self.view.id(&name) else {
            return;
        };
        let pick = core.environment.track(environment);
        let offered = core.ambient_tracks.list(environment).to_vec();
        if self.track_filled[slot].0 != offered || self.track_filled[slot].1 != pick {
            let mut ids = offered;
            if let Some(p) = pick.clone()
                && !ids.contains(&p)
            {
                ids.push(p);
            }
            self.view.state(n).items = std::iter::once(("Map default".to_string(), 0i64))
                .chain(
                    ids.iter()
                        .enumerate()
                        .map(|(i, id)| (id.clone(), i as i64 + 1)),
                )
                .collect();
            self.track_filled[slot] = (ids, pick.clone());
        }
        let current = match &pick {
            None => Some(0),
            Some(p) => self.track_filled[slot]
                .0
                .iter()
                .position(|id| id == p)
                .map(|i| i as i64 + 1),
        };
        if let Some(current) = current {
            self.view.select(n, Some(current));
        }
    }
    /// Send the rows to the host, once per change.
    fn send(&mut self, core: &mut Core) {
        let settings = core.environment.settings();
        let action = AdminAction::SetEnvironment {
            settings: Box::new(settings),
        };
        if core.admin.busy() || !core.admin.allowed(&action) {
            return;
        }
        self.sent_revision = core.environment.revision;
        core.admin_request(action);
    }
    /// Fill the rows from the picked slot; they go to the host like any
    /// change.
    fn load_favorite(&mut self, core: &mut Core) {
        let slot = self.favorite_slot();
        let Some(favorite) = core.settings.environment_favorites.get(&slot).cloned() else {
            core.admin.status = format!("Slot {} is empty.", slot + 1);
            return;
        };
        if let Err(e) = favorite.validate() {
            core.admin.status = format!("Slot {} cannot be used: {e}", slot + 1);
            return;
        }
        core.environment.load_favorite(favorite);
        core.admin.status = format!("Loaded slot {}.", slot + 1);
    }
    fn refresh(&mut self, core: &Core) {
        self.seen = Some(core.environment.revision);
        let m = &core.environment;
        let v = &mut self.view;
        let busy = core.admin.busy();
        for (name, shown) in [
            ("EnvSimplePage", !self.advanced),
            ("EnvAdvancedPage", self.advanced),
        ] {
            if let Some(n) = v.id(name) {
                v.set_visible(n, shown);
            }
        }
        for (name, current) in [
            ("EnvTabSimple", !self.advanced),
            ("EnvTabAdvanced", self.advanced),
        ] {
            if let Some(n) = v.id(name) {
                v.set_active(n, !current);
            }
        }
        let cycle = m.day_cycle();
        for name in ["EnvDayCycleSimple", "EnvDayCycleAdvanced"] {
            if let Some(n) = v.id(name) {
                v.set_bool(n, cycle);
            }
        }
        if let Some(n) = v.id("EnvVignetteMultiply") {
            v.set_bool(n, m.vignette_multiply());
        }
        for f in NumberField::ALL {
            let value = m.number(f);
            // The time of day works with the cycle off too: it holds the sun.
            let active = match f {
                NumberField::DayLength => cycle,
                NumberField::WaterHeight => m.row_active(ChoiceKind::Water),
                _ => true,
            };
            for page in ["S", "A"] {
                let name = number_name(f, page);
                if let Some(n) = v.id(&name) {
                    v.set_num(n, value);
                    v.set_active(n, active);
                }
                if let Some(n) = v.id(&format!("{name}_Value")) {
                    // The map's own sun has no time of day.
                    let shown =
                        active && (f != NumberField::TimeOfDay || m.time_of_day().is_some());
                    v.set_text(n, if shown { f.format(value) } else { "-".into() });
                }
            }
        }
        for f in COLOR_FIELDS {
            let active = f.scenery().is_none_or(|kind| m.row_active(kind));
            if let Some(n) = v.id(&color_name(f)) {
                v.set_active(n, active);
            }
            if let Some(n) = v.id(&format!("{}_Swatch", color_name(f))) {
                let mut c = m.color(f);
                if !active {
                    c[3] = 0.0;
                }
                v.state(n).tint = Some(rgba(c));
            }
        }
        if let Some(n) = v.id("EnvPresets") {
            v.select(n, m.current_look().map(|i| i as i64));
        }
        for kind in CHOICE_KINDS {
            let name = choice_name(kind);
            let offered = m.choices.offered(kind);
            if let Some(n) = v.id(name) {
                v.set_active(n, offered);
            }
            if let Some(n) = v.id(&format!("{name}_Icon")) {
                v.set_icon(
                    n,
                    &if offered {
                        m.choice_icon(kind)
                    } else {
                        Default::default()
                    },
                );
            }
            if let Some(n) = v.id(&format!("{name}_Name")) {
                let label = if offered {
                    m.choice_label(kind)
                } else if kind != ChoiceKind::Sky && !m.choices.list(kind).is_empty() {
                    "Flat maps only".into()
                } else {
                    "None".into()
                };
                v.set_text(n, label);
            }
        }
        if let Some(n) = v.id("EnvApply") {
            v.set_active(
                n,
                !busy
                    && m.changed()
                    && core.admin.allowed(&AdminAction::SetEnvironment {
                        settings: Box::new(m.settings()),
                    }),
            );
        }
        for name in ["EnvReset", "EnvFavLoad", "EnvFavSave"] {
            if let Some(n) = v.id(name) {
                v.set_active(n, !busy);
            }
        }
        let status = if !core.admin.status.is_empty() {
            core.admin.status.clone()
        } else if m.changed() {
            "Not applied yet.".into()
        } else {
            String::new()
        };
        if let Some(n) = v.id("EnvStatus") {
            v.set_text(n, status.replace(['<', '>'], ""));
        }
        for environment in TrackEnvironment::ALL {
            self.fill_track(core, environment);
        }
    }
    fn close(core: &mut Core) {
        core.environment.end();
        core.pop(ScreenId::AdminColorPicker);
        core.pop(ScreenId::AdminEnvironmentChoice);
        core.pop(ScreenId::AdminEnvironment);
    }
}
impl Screen for Environment {
    fn id(&self) -> ScreenId {
        ScreenId::AdminEnvironment
    }
    fn view(&self) -> &View {
        &self.view
    }
    fn view_mut(&mut self) -> &mut View {
        &mut self.view
    }
    fn on_update(&mut self, core: &mut Core) {
        if core.admin.snapshot.is_some() && !core.admin.available(AdminFeature::Environment) {
            Self::close(core);
            return;
        }
        self.refresh(core);
    }
    fn tick(&mut self, dt_ms: u64, core: &mut Core) {
        let revision = core.environment.revision;
        if revision != self.last_revision {
            self.last_revision = revision;
            self.idle_ms = dt_ms;
        } else {
            self.idle_ms = self.idle_ms.saturating_add(dt_ms);
        }
        // Live: a change that has settled goes to the host by itself. One
        // in flight waits; the rows' latest state goes once it is answered.
        if self.idle_ms >= LIVE_DELAY_MS
            && revision != self.sent_revision
            && !core.admin.busy()
            && core.environment.changed()
        {
            self.send(core);
            self.refresh(core);
        }
        if self.seen != Some(revision) {
            self.refresh(core);
        }
    }
    fn on_key(&mut self, key: Key, _mods: Modifiers, core: &mut Core) -> bool {
        if key == Key::Escape {
            Self::close(core);
            return true;
        }
        false
    }
    fn on_event(&mut self, ev: &ViewEvent, core: &mut Core) {
        if ev.kind == EventKind::Close {
            Self::close(core);
            return;
        }
        if !self.view.node(ev.node).state.active {
            return;
        }
        let name = self
            .view
            .node(ev.node)
            .ctrl
            .name
            .clone()
            .unwrap_or_default();
        // A check box flips on `Changed`, before its `Click`; it is read
        // here, because the refresh below shows the model's value again.
        if ev.kind == EventKind::Changed {
            if matches!(name.as_str(), "EnvDayCycleSimple" | "EnvDayCycleAdvanced") {
                let on = self.view.bool_value(ev.node);
                core.environment.set_day_cycle(on);
            } else if name == "EnvVignetteMultiply" {
                let on = self.view.bool_value(ev.node);
                core.environment.set_vignette_multiply(on);
            } else if name == "EnvPresets" {
                if let Some(i) = self.view.selected(ev.node) {
                    core.environment.look(i as usize);
                }
            } else if let Some(e) = TrackEnvironment::ALL
                .into_iter()
                .find(|e| name == track_name(*e))
            {
                // Entry 0 is the map's own beds; each after it is one of
                // the picker's tracks.
                let ids = &self.track_filled[track_slot(e)].0;
                let id = match usize::try_from(self.view.selected(ev.node).unwrap_or(0)) {
                    Ok(0) => None,
                    Ok(i) => ids.get(i - 1).cloned(),
                    Err(_) => None,
                };
                core.environment.set_track(e, id);
            } else if let Some(f) = NumberField::ALL
                .into_iter()
                .find(|f| name == number_name(*f, "S") || name == number_name(*f, "A"))
            {
                let value = self.view.num(ev.node);
                core.environment.set_number(f, value);
            }
            self.refresh(core);
            return;
        }
        if !matches!(ev.kind, EventKind::Click | EventKind::Submit) {
            return;
        }
        match command_of(&self.view, ev.node).as_str() {
            "EnvTabSimple" => self.advanced = false,
            "EnvTabAdvanced" => self.advanced = true,
            "EnvReset" => {
                core.admin.status.clear();
                core.environment.reset();
            }
            "EnvFavSave" => self.save_favorite(core),
            "EnvFavLoad" => self.load_favorite(core),
            "EnvClose" => {
                Self::close(core);
                return;
            }
            "EnvApply" => self.send(core),
            command => {
                if let Some(f) = COLOR_FIELDS.into_iter().find(|f| command == color_name(*f)) {
                    core.environment.picking = Some(f);
                    core.push(ScreenId::AdminColorPicker);
                } else if let Some(kind) = CHOICE_KINDS
                    .into_iter()
                    .find(|k| command == choice_name(*k))
                {
                    core.environment.choosing = Some(kind);
                    core.push(ScreenId::AdminEnvironmentChoice);
                }
            }
        }
        self.refresh(core);
    }
}

/// v21's colour picker: RGB or HSV sliders, alpha for colours with a
/// strength, the old and new colour side by side.
pub struct ColorPicker {
    view: View,
    field: Option<ColorField>,
    before: [f32; 4],
    /// The selected row's original setting, for Cancel.
    saved: Option<Settings>,
    edited: bool,
    color: [f32; 4],
    hsv: bool,
}
const CHANNELS: [&str; 4] = ["EnvPick0", "EnvPick1", "EnvPick2", "EnvPick3"];
impl ColorPicker {
    pub fn new(core: &mut Core) -> Self {
        let field = core.environment.picking;
        let title = field.map_or("Color", ColorField::label);
        let (mut root, mut win) = dialog(title, 300, 310);
        win.children
            .push(push_button(Rect::new(15, 30, 60, 22), "RGB", "EnvPickRgb"));
        win.children
            .push(push_button(Rect::new(77, 30, 60, 22), "HSV", "EnvPickHsv"));
        for (i, name) in CHANNELS.iter().enumerate() {
            let y = 62 + i as i32 * 30;
            win.children.push(named(
                text("GuiTextProfile", Rect::new(15, y, 22, 20), ""),
                &format!("{name}_Label"),
            ));
            win.children
                .push(slider(Rect::new(40, y, 180, 20), name, (0.0, 1.0)));
            win.children.push(named(
                text("GuiTextProfile", Rect::new(226, y, 60, 20), ""),
                &format!("{name}_Value"),
            ));
        }
        for (x, name) in [(15, "EnvPickBefore"), (150, "EnvPickAfter")] {
            let r = Rect::new(x, 186, 135, 60);
            win.children.extend(checker(r));
            win.children.push(named(swatch(r, rgba([0.0; 4])), name));
        }
        win.children.push(push_button(
            Rect::new(15, 262, 98, 28),
            "Cancel",
            "EnvPickCancel",
        ));
        win.children.push(push_button(
            Rect::new(187, 262, 98, 28),
            "Done >>",
            "EnvPickDone",
        ));
        root.children.push(win);
        let mut view = View::new(&root);
        view.measure(&core.pack);
        let color = field.map_or([1.0; 4], |f| core.environment.color(f));
        let mut picker = Self {
            view,
            field,
            before: color,
            saved: core.environment.draft.clone(),
            edited: false,
            color,
            hsv: false,
        };
        picker.show();
        picker
    }
    fn show(&mut self) {
        let alpha = self.field.is_some_and(ColorField::has_alpha);
        let rgb3 = [self.color[0], self.color[1], self.color[2]];
        let values = if self.hsv {
            let [h, s, v] = hsv(rgb3);
            [h, s, v, self.color[3]]
        } else {
            self.color
        };
        let labels = if self.hsv {
            ["H", "S", "V", "A"]
        } else {
            ["R", "G", "B", "A"]
        };
        for (i, name) in CHANNELS.iter().enumerate() {
            let shown = i < 3 || alpha;
            let hue = self.hsv && i == 0;
            if let Some(n) = self.view.id(name) {
                self.view.set_visible(n, shown);
                let range = if hue { "0 360" } else { "0 1" };
                self.view.nodes[n]
                    .ctrl
                    .fields
                    .insert("range".into(), range.into());
                self.view.set_num(n, values[i]);
            }
            if let Some(n) = self.view.id(&format!("{name}_Label")) {
                self.view.set_visible(n, shown);
                self.view.set_text(n, labels[i]);
            }
            if let Some(n) = self.view.id(&format!("{name}_Value")) {
                self.view.set_visible(n, shown);
                let text = if hue {
                    format!("{:.0}°", values[i])
                } else {
                    format!("{:.0}", values[i] * 255.0)
                };
                self.view.set_text(n, text);
            }
        }
        for (name, c) in [("EnvPickBefore", self.before), ("EnvPickAfter", self.color)] {
            if let Some(n) = self.view.id(name) {
                let c = if alpha { c } else { [c[0], c[1], c[2], 1.0] };
                self.view.state(n).tint = Some(rgba(c));
            }
        }
        for (name, on) in [("EnvPickRgb", !self.hsv), ("EnvPickHsv", self.hsv)] {
            if let Some(n) = self.view.id(name) {
                self.view.set_active(n, !on);
            }
        }
    }
    /// The sliders' colour.
    fn read(&mut self) {
        let mut v = [0.0; 4];
        for (i, name) in CHANNELS.iter().enumerate() {
            if let Some(n) = self.view.id(name) {
                v[i] = self.view.num(n);
            }
        }
        let [a, b, c, alpha] = v;
        let rgb3 = if self.hsv {
            rgb([a, b.clamped(0.0, 1.0), c.clamped(0.0, 1.0)])
        } else {
            [a, b, c]
        };
        self.color = [rgb3[0], rgb3[1], rgb3[2], alpha].map(|x| x.clamped(0.0, 1.0));
        if !self.field.is_some_and(ColorField::has_alpha) {
            self.color[3] = 1.0;
        }
    }
}
impl ColorPicker {
    /// Close without keeping the colour: the rows (and, once they have
    /// settled, the host) go back to what they were.
    fn cancel(&mut self, core: &mut Core) {
        if self.edited
            && let Some(field) = self.field
        {
            core.environment.restore_color(field, self.saved.as_ref());
        }
        core.environment.picking = None;
        core.pop(ScreenId::AdminColorPicker);
    }
}
impl Screen for ColorPicker {
    fn id(&self) -> ScreenId {
        ScreenId::AdminColorPicker
    }
    fn view(&self) -> &View {
        &self.view
    }
    fn view_mut(&mut self) -> &mut View {
        &mut self.view
    }
    fn on_key(&mut self, key: Key, _mods: Modifiers, core: &mut Core) -> bool {
        if key == Key::Escape {
            self.cancel(core);
            return true;
        }
        false
    }
    fn on_event(&mut self, ev: &ViewEvent, core: &mut Core) {
        if ev.kind == EventKind::Close {
            self.cancel(core);
            return;
        }
        if !self.view.node(ev.node).state.active {
            return;
        }
        if ev.kind == EventKind::Changed {
            let before = self.color;
            self.read();
            self.show();
            // Live: the Environment window sends it once the sliders settle.
            if self.color != before
                && let Some(f) = self.field
            {
                self.edited = true;
                core.environment.set_color(f, self.color);
            }
            return;
        }
        if ev.kind != EventKind::Click {
            return;
        }
        match command_of(&self.view, ev.node).as_str() {
            "EnvPickRgb" => self.hsv = false,
            "EnvPickHsv" => self.hsv = true,
            "EnvPickCancel" => {
                self.cancel(core);
                return;
            }
            "EnvPickDone" => {
                core.environment.picking = None;
                core.pop(ScreenId::AdminColorPicker);
                return;
            }
            _ => {}
        }
        self.show();
    }
}

/// v21's sky, ground and water pickers: a grid of pictures, the map's own
/// first.
/// A pick goes into the rows at once (and live to the host) and closes it.
pub struct ChoicePicker {
    view: View,
    kind: ChoiceKind,
    /// What each cell picks; None the map's own.
    cells: Vec<Option<String>>,
}
const CHOICE_COLUMNS: usize = 4;
const CHOICE_CELL: (i32, i32) = (84, 112);
impl ChoicePicker {
    pub fn new(core: &mut Core) -> Self {
        let kind = core.environment.choosing.unwrap_or(ChoiceKind::Sky);
        let m = &core.environment;
        let own = match kind {
            ChoiceKind::Sky => m
                .choices
                .map_sky
                .as_ref()
                .and_then(|id| m.choices.skies.iter().find(|c| &c.id == id))
                .map(|c| c.icon.clone())
                .unwrap_or_default(),
            // A flat map's own plate draws nothing; its own water is
            // whatever the map had (Slate Sea's, Slate Storm's, or none).
            ChoiceKind::Ground | ChoiceKind::Water => Default::default(),
        };
        let mut cells = vec![(None, "Map's own".to_string(), own)];
        cells.extend(
            m.choices
                .list(kind)
                .iter()
                .map(|c| (Some(c.id.clone()), c.label.clone(), c.icon.clone())),
        );
        let rows = cells.len().div_ceil(CHOICE_COLUMNS) as i32;
        let (mut root, mut win) = dialog(kind.label(), 372, 340);
        let mut grid_scroll = scroll("EnvChoiceScroll", Rect::new(10, 30, 352, 260));
        let mut grid = named(
            ctrl(
                "GuiControl",
                "GuiDefaultProfile",
                Rect::new(0, 0, 336, rows * CHOICE_CELL.1 + 4),
            ),
            "EnvChoiceGrid",
        );
        for (i, (_, label, _)) in cells.iter().enumerate() {
            let x = (i % CHOICE_COLUMNS) as i32 * CHOICE_CELL.0 + 2;
            let y = (i / CHOICE_COLUMNS) as i32 * CHOICE_CELL.1 + 2;
            let name = format!("EnvChoice{i}");
            let mut cell = choice_button(Rect::new(x, y, 76, 76), &name, 80);
            if let Some(n) = cell.get_mut(1) {
                n.text = Some(label.replace(['<', '>'], ""));
                n.extent[0] = 80;
            }
            grid.children.extend(cell);
        }
        grid_scroll.children.push(grid);
        win.children.push(grid_scroll);
        win.children.push(push_button(
            Rect::new(264, 298, 98, 28),
            "Close",
            "EnvChoiceClose",
        ));
        root.children.push(win);
        let mut view = View::new(&root);
        view.measure(&core.pack);
        let picked = m.choice(kind);
        for (i, (id, _, icon)) in cells.iter().enumerate() {
            if let Some(n) = view.id(&format!("EnvChoice{i}_Icon")) {
                view.set_icon(n, icon);
            }
            // The one drawn now cannot be picked again.
            if let Some(n) = view.id(&format!("EnvChoice{i}")) {
                view.set_active(n, *id != picked);
            }
        }
        Self {
            view,
            kind,
            cells: cells.into_iter().map(|(id, _, _)| id).collect(),
        }
    }
    fn close(core: &mut Core) {
        core.environment.choosing = None;
        core.pop(ScreenId::AdminEnvironmentChoice);
    }
}
impl Screen for ChoicePicker {
    fn id(&self) -> ScreenId {
        ScreenId::AdminEnvironmentChoice
    }
    fn view(&self) -> &View {
        &self.view
    }
    fn view_mut(&mut self) -> &mut View {
        &mut self.view
    }
    fn on_key(&mut self, key: Key, _mods: Modifiers, core: &mut Core) -> bool {
        if key == Key::Escape {
            Self::close(core);
            return true;
        }
        false
    }
    fn on_event(&mut self, ev: &ViewEvent, core: &mut Core) {
        if ev.kind == EventKind::Close {
            Self::close(core);
            return;
        }
        if ev.kind != EventKind::Click || !self.view.node(ev.node).state.active {
            return;
        }
        let command = command_of(&self.view, ev.node);
        if command == "EnvChoiceClose" {
            Self::close(core);
            return;
        }
        if let Some(id) = command
            .strip_prefix("EnvChoice")
            .and_then(|i| i.parse::<usize>().ok())
            .and_then(|i| self.cells.get(i))
        {
            core.environment.set_choice(self.kind, id.clone());
            Self::close(core);
        }
    }
}
